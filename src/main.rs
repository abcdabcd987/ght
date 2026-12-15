use anyhow::{Context, Result, ensure};
use clap::Parser;
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyEventKind, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ght::local_worker::drive as drive_local;
use ght::{
    app::*,
    domain::{Repo, Target},
    drafts::DraftStore,
    github::{Api, GitHub, PrHeader},
    preferences::DiffLayout,
    theme, ui,
};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Parser)]
#[command(
    version,
    about = "Read and review GitHub pull requests in your terminal"
)]
struct Args {
    #[arg(long, hide = true)]
    internal_web_summary_worker: bool,
    /// OWNER/REPO, a GitHub PR URL, or an Actions run/job URL.
    repository: Option<Target>,
    #[arg(long)]
    pr: Option<u64>,
    /// Offline sample PR; real local drafts, no network or publication.
    #[arg(long)]
    demo: bool,
    /// Root for private state; account-specific subdirectories are appended.
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Read-only fetch/parse smoke check without opening a terminal.
    #[arg(long)]
    check: bool,
    /// Archive (never discard) the current --pr draft. Inspect GitHub first if a send is uncertain.
    #[arg(long, conflicts_with = "check")]
    archive_draft: bool,
    /// Archive reply drafts and conversation journal after inspecting GitHub.
    #[arg(long, conflicts_with_all = ["check", "archive_draft"])]
    archive_conversation: bool,
    /// Print all 65 bundled Hunk theme IDs; no authentication required.
    #[arg(long)]
    list_themes: bool,
    /// Select and remember a bundled true-color theme.
    #[arg(long)]
    theme: Option<String>,
    #[arg(long, value_enum)]
    layout: Option<DiffLayout>,
    /// Print elapsed description/diff/discussion times after terminal exit.
    #[arg(long)]
    timings: bool,
    /// Keep API-only reading; do not fetch Git objects.
    #[arg(long)]
    no_local_git: bool,
    /// With --check, also prepare Git and attempt missing-patch recovery.
    #[arg(long, requires = "check", conflicts_with = "no_local_git")]
    check_local: bool,
    /// Write an offline PR snapshot for ght web to a new private file.
    #[arg(long, conflicts_with_all = ["check", "archive_draft", "archive_conversation", "import_web_review"])]
    web_snapshot: Option<PathBuf>,
    /// Validate and save a web review as a new native draft. Never sends.
    #[arg(long, conflicts_with_all = ["check", "archive_draft", "archive_conversation"])]
    import_web_review: Option<PathBuf>,
}

/// RAII cleanup also runs during panic unwinding (the default Rust strategy).
struct TerminalGuard;
impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        let guard = Self;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        Ok(guard)
    }
}
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            crossterm::cursor::Show,
            DisableBracketedPaste,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}
struct Job {
    generation: u64,
    cancel: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}
impl Job {
    fn stop(self) {
        drop(self);
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn main() -> Result<()> {
    // SAFETY: first operation in main; no application/library worker exists yet.
    let web_environment = unsafe { ght::web_summary::take_environment() };
    let args = Args::parse();
    if args.internal_web_summary_worker {
        return ght::web_summary::run_child();
    }
    if args.list_themes {
        for theme in theme::catalog() {
            println!("{}\t{}", theme.id, theme.appearance);
        }
        return Ok(());
    }
    if let Some(id) = &args.theme {
        theme::resolve(&theme::catalog(), id)?;
    }
    let (repo, pr_number) = resolve_target(&args)?;
    let actions = args.repository.as_ref().and_then(|t| t.actions);
    let started = Instant::now();
    let mut timings = Vec::new();
    let host = if args.demo {
        "github.com".into()
    } else {
        validated_host(std::env::var("GH_HOST").ok().as_deref())?
    };
    validate_url_transport(&args, &host)?;
    if args.web_snapshot.is_some() || args.import_web_review.is_some() {
        ensure!(
            pr_number.is_some() && actions.is_none(),
            "web transfer requires a PR"
        );
        ensure!(
            matches!(
                host.as_str(),
                "github.com" | "git-agent-proxy.perplexity.ai"
            ),
            "web transfer supports GitHub.com only"
        );
    }
    let mut ci_seed = None;
    let (account, mut seed) = if args.demo {
        ("demo".into(), None)
    } else {
        let github = GitHub::new(repo.clone(), host.clone(), Arc::new(AtomicBool::new(false)));
        eprintln!("Reading GitHub on {host}…");
        if let Some(target) = actions {
            let account = github.account()?;
            ci_seed = Some(github.ci_entry(target)?);
            (account, None)
        } else if let Some(number) =
            pr_number.filter(|_| !args.archive_draft && !args.archive_conversation)
        {
            let (account, header) = github.bootstrap(number)?;
            timings.push(format!(
                "description + account: {:.1} ms",
                started.elapsed().as_secs_f64() * 1000.
            ));
            (account, Some(header))
        } else {
            (
                github.account().with_context(|| {
                    format!("authenticate with `gh auth login --hostname {host}`")
                })?,
                None,
            )
        }
    };
    if args.check
        && let Some((run, job)) = &ci_seed
    {
        let github = GitHub::new(repo.clone(), host.clone(), Arc::new(AtomicBool::new(false)));
        let detail = github.ci_detail(run.key, &run.head)?;
        println!(
            "Read Actions {} run {} attempt {}: {} jobs",
            repo,
            run.key.id,
            run.key.attempt,
            detail.jobs.len()
        );
        if let Some(key) = job {
            let selected = detail
                .jobs
                .iter()
                .find(|j| j.key == *key)
                .context("Requested job absent from bounded attempt jobs")?;
            println!("Selected job {}: {} steps", key.id, selected.steps.len());
            if selected.status.may_have_log() {
                let page = github.ci_first_window(*key, &run.head)?;
                println!(
                    "Log window: {} lines, {} groups, truncated={}, more_windows={}",
                    page.log.lines.len(),
                    page.log.groups.len(),
                    page.log.truncated,
                    page.next.is_some()
                );
                if let Some((position, step)) = selected
                    .steps
                    .iter()
                    .enumerate()
                    .find(|(_, s)| s.status.may_have_log())
                {
                    match github.ci_step_window(*key, step.number, position, &run.head) {
                        Ok(page) => println!(
                            "Step {} window: {} lines · {}",
                            step.number,
                            page.log.lines.len(),
                            page.source
                        ),
                        Err(error) => println!(
                            "Step {} output unavailable: {error:#} · whole-job window remains available",
                            step.number
                        ),
                    }
                }
            }
        }
        return Ok(());
    }
    let transfer = if args.web_snapshot.is_some() || args.import_web_review.is_some() {
        let pr = if args.demo {
            ght::demo::pull_request_at(&repo, pr_number.unwrap_or(42))
        } else {
            let github = GitHub::new(repo.clone(), host.clone(), Arc::new(AtomicBool::new(false)));
            github.load_pull_request(pr_number.context("missing PR")?)?
        };
        if let Some(path) = &args.web_snapshot {
            let images = if args.demo {
                ght::description::Images::demo()
            } else {
                GitHub::new(repo.clone(), host.clone(), Arc::new(AtomicBool::new(false)))
                    .description_images(&pr.summary)
            };
            ght::web_transfer::snapshot_with_images(&repo, &pr, path, &images)?;
            println!(
                "Wrote {} files. Snapshot contains repository content; open only in a trusted local build.",
                pr.files.len()
            );
            return Ok(());
        }
        Some(pr)
    } else {
        None
    };
    let root = match args.state_dir {
        Some(path) => path,
        None => directories::ProjectDirs::from("", "", "ght")
            .context("cannot locate data directory; use --state-dir")?
            .data_local_dir()
            .to_path_buf(),
    }
    .join(&host)
    .join(&account);
    let store = if args.archive_draft || args.archive_conversation {
        DraftStore::maintenance(root)?
    } else {
        DraftStore::new(root)?
    };
    if let (Some(path), Some(pr)) = (&args.import_web_review, transfer) {
        let decision = ght::web_transfer::import(&store, &repo, &pr, path)?;
        println!(
            "Saved a new native draft. Nothing sent. Inspect it in ght and reselect the decision ({decision:?}) before sending."
        );
        return Ok(());
    }
    if args.archive_draft {
        println!(
            "Draft and journal preserved at {}",
            store
                .archive(
                    &repo,
                    pr_number.context("archive requires a PR URL or --pr")?
                )?
                .display()
        );
        println!(
            "Next launch starts a fresh draft. An archived uncertain send may already exist on GitHub."
        );
        return Ok(());
    }
    if args.archive_conversation {
        println!(
            "Reply drafts and journal preserved at {}",
            store
                .archive_conversation(
                    &repo,
                    pr_number.context("--archive-conversation requires --pr")?
                )?
                .display()
        );
        return Ok(());
    }
    let profile = store.root().to_path_buf();
    let mut app = App::new(repo.clone(), account, args.demo, store);
    if !args.check {
        app.pictures = ght::pictures::Layout::detect();
    }
    app.navigation.current = Some(Target {
        repo: repo.clone(),
        pr: pr_number,
        actions,
    });
    app.navigation.local_git_enabled = !args.demo && !args.no_local_git;
    app.navigation.url_transport = matches!(
        host.as_str(),
        "github.com" | "git-agent-proxy.perplexity.ai"
    );
    app.local.enabled = !args.demo && !args.no_local_git && actions.is_none();
    if let Some(id) = &args.theme {
        app.set_theme(id)?;
    }
    if let Some(layout) = args.layout {
        app.prefs.layout = layout;
        app.save_preferences()?;
    }
    if let Some(header) = &seed {
        app.receive(0, Ok(Response::Header(header.pr.clone())));
    }
    if let Some((run, job)) = ci_seed {
        app.open_ci_entry(run, job);
    }
    let first = if actions.is_some() {
        None
    } else if args.demo {
        Some(Effect::Load(pr_number.unwrap_or(42)))
    } else {
        Some(pr_number.map(Effect::Load).unwrap_or(Effect::List))
    };
    if args.check {
        let result = if let Some(header) = seed.take() {
            let github = GitHub::new(repo.clone(), host.clone(), Arc::new(AtomicBool::new(false)));
            let mut pr = github.load_diff(header)?;
            timings.push(format!(
                "validated diff: {:.1} ms",
                started.elapsed().as_secs_f64() * 1000.
            ));
            let update = github.load_discussion(
                pr.summary.number,
                pr.summary.head_sha.clone(),
                pr.base_sha.clone(),
            );
            pr.discussion = update.entries;
            pr.discussion_state = if update.warnings.is_empty() {
                ght::domain::DiscussionState::Complete
            } else {
                ght::domain::DiscussionState::Partial
            };
            pr.warnings.extend(update.warnings);
            timings.push(format!(
                "discussion complete: {:.1} ms",
                started.elapsed().as_secs_f64() * 1000.
            ));
            Response::Loaded(pr)
        } else {
            perform(
                &app,
                first.as_ref().context("missing read target")?,
                &host,
                Arc::new(AtomicBool::new(false)),
            )?
        };
        match result {
            Response::List(prs) => {
                println!("Read {} open PRs (first 100) from {}", prs.len(), repo)
            }
            Response::Loaded(mut pr) => {
                if args.check_local && !args.demo {
                    app.receive(app.generation, Ok(Response::Loaded(pr)));
                    let mut worker = ght::local_worker::Worker::new(
                        profile.clone(),
                        repo.clone(),
                        host.clone(),
                    )?;
                    loop {
                        drive_local(&mut app, &mut worker);
                        if app.local.qualified {
                            break;
                        }
                        ensure!(!app.local.failed, "{}", app.local.status);
                        thread::sleep(Duration::from_millis(50));
                    }
                    println!("{}", app.local.status);
                    pr = app.pr.take().unwrap();
                }
                println!(
                    "Read {} #{}: {} files, {} discussion entries, {} diff rows, {} unavailable patches, {} PR notices",
                    repo,
                    pr.summary.number,
                    pr.files.len(),
                    pr.discussion.len(),
                    pr.files.iter().map(|f| f.lines.len()).sum::<usize>(),
                    pr.unavailable_files(),
                    pr.warnings.len()
                );
            }
            _ => unreachable!("check never writes or returns intermediate events"),
        }
        if args.timings {
            for timing in timings {
                eprintln!("{timing}");
            }
        }
        return Ok(());
    }
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "interactive mode needs a terminal; use --check for a read-only smoke test"
    );
    app.web_summary.sources = ght::web_summary::detected_sources();
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let (tx, rx) = mpsc::channel();
    let mut pending = first;
    let mut job: Option<Job> = None;
    let mut ci_worker = ght::ci_worker::Worker::new(repo.clone(), host.clone());
    let mut stack_worker = ght::stack_worker::Worker::new(host.clone());
    let mut pictures = ght::pictures::Gallery::new(host.clone());
    let mut web_worker = ght::web_summary::Worker::new(repo.clone(), host.clone(), web_environment);
    let mut local_worker = if app.local.enabled {
        match ght::local_worker::Worker::new(profile.clone(), repo.clone(), host.clone()) {
            Ok(worker) => Some(worker),
            Err(e) => {
                app.local.status = format!("Git unavailable: {e}");
                None
            }
        }
    } else {
        None
    };
    let mut navigation_epoch = app.navigation.epoch;
    let mut geometry = ui::Geometry::default();
    let mut dirty = true;
    let outcome = (|| -> Result<()> {
        loop {
            if job.as_ref().is_some_and(|j| j.generation != app.generation) {
                job.take().unwrap().stop();
            }
            if job
                .as_ref()
                .is_some_and(|j| j.handle.as_ref().is_some_and(|h| h.is_finished()))
            {
                job.take().unwrap().stop();
            }
            // Browser launch is independent of API jobs and publication.
            if let Some(url) = app.navigation.browser.take() {
                app.status = match open::that_detached(url) {
                    Ok(()) => "Browser open requested".into(),
                    Err(e) => format!("Could not open browser: {e}"),
                };
                dirty = true;
            }
            // Independent terminal output: never cancel API work or advance its generation.
            if let Some(text) = app.selection.clipboard.take() {
                let result = ght::selection::write_clipboard(terminal.backend_mut(), &text);
                app.selection.clipboard_result(result);
                dirty = true;
            }
            if let Some(effect) = pending.take() {
                dirty = true;
                if let Some(previous) = job.take() {
                    previous.stop();
                }
                let generation = app.begin(&effect);
                if app.demo {
                    let response = app.demo_response(&effect).map_err(|e| format!("{e:#}"));
                    app.receive(generation, response);
                } else {
                    let cancel = Arc::new(AtomicBool::new(false));
                    let request_repo = match &effect {
                        Effect::Navigate(target) => target.repo.clone(),
                        _ => app.repo.clone(),
                    };
                    let github = GitHub::new(request_repo, host.clone(), cancel.clone());
                    let web_host = if host == "git-agent-proxy.perplexity.ai" {
                        "github.com".to_owned()
                    } else {
                        host.clone()
                    };
                    let account = app.account.clone();
                    let tx = tx.clone();
                    let seed = seed.take();
                    let handle = thread::spawn(move || {
                        if let Effect::Navigate(target) = effect {
                            read_destination(&github, target, &web_host, |result| {
                                let _ = tx.send((generation, result));
                            });
                            return;
                        }
                        if let Effect::Load(n) = effect {
                            read_pr(&github, n, seed, |result| {
                                let _ = tx.send((generation, result));
                            });
                            return;
                        }
                        let result = match effect {
                            Effect::Navigate(_) => unreachable!(),
                            Effect::List => github.list_pull_requests().map(Response::List),
                            Effect::Load(_) => unreachable!(),
                            Effect::Submit(request) => github
                                .submit_review(&request, &account)
                                .map(Response::Submitted),
                            Effect::Conversation(operation) => {
                                github.submit_conversation(&operation).map(|receipt| {
                                    Response::ConversationSubmitted { operation, receipt }
                                })
                            }
                        }
                        .map_err(|e| format!("{e:#}"));
                        let _ = tx.send((generation, result));
                    });
                    job = Some(Job {
                        generation,
                        cancel,
                        handle: Some(handle),
                    });
                }
            }
            while let Ok((generation, response)) = rx.try_recv() {
                if args.timings && generation == app.generation {
                    let phase = match &response {
                        Ok(Response::Header(_)) => "description",
                        Ok(Response::Loaded(_)) => "validated diff",
                        Ok(Response::Discussion(_)) => "discussion complete",
                        _ => "request completed",
                    };
                    timings.push(format!(
                        "{phase}: {:.1} ms since launch",
                        started.elapsed().as_secs_f64() * 1000.
                    ));
                }
                app.receive(generation, response);
                dirty = true;
            }
            if navigation_epoch != app.navigation.epoch {
                navigation_epoch = app.navigation.epoch;
                dirty = true;
                ci_worker = ght::ci_worker::Worker::new(app.repo.clone(), host.clone());
                web_worker.rebind(app.repo.clone());
                drop(local_worker.take());
                if app.local.enabled {
                    match ght::local_worker::Worker::new(
                        profile.clone(),
                        app.repo.clone(),
                        host.clone(),
                    ) {
                        Ok(worker) => local_worker = Some(worker),
                        Err(e) => {
                            app.local.enabled = false;
                            app.local.status = format!("Git unavailable: {e}");
                        }
                    }
                }
            }
            if app.poll_syntax() {
                dirty = true;
            }
            if stack_worker.drive(&mut app) {
                dirty = true;
            }
            if ci_worker.drive(&mut app) {
                dirty = true;
            }
            if web_worker.drive(&mut app) {
                dirty = true;
            }
            if let Some(worker) = &mut local_worker
                && drive_local(&mut app, worker)
            {
                dirty = true;
            }
            let mut recheck_workers = false;
            if dirty {
                let before = post_draw_token(&app);
                let status_before = app.status.clone();
                terminal.draw(|frame| {
                    geometry = ui::draw(frame, &mut app);
                    pictures.draw(frame, &app, geometry);
                })?;
                dirty = app.status != status_before;
                if post_draw_token(&app) != before {
                    recheck_workers = true;
                }
            }
            if app.quit {
                break;
            }
            dirty |= pictures.drive(&app, geometry, &mut io::stdout())?;
            let timeout = if dirty || recheck_workers {
                Duration::ZERO
            } else {
                app.poll_timeout(WorkerActivity {
                    api_job: job.is_some(),
                    local_worker: local_worker.as_ref().is_some_and(|w| w.is_active()),
                    ci_worker: ci_worker.is_active(),
                    stack_worker: stack_worker.is_active(),
                    picture_worker: pictures.is_active(),
                    web_worker: web_worker.is_active(),
                })
            };
            if event::poll(timeout)? {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => {
                        pending = app.key(key);
                        dirty = true;
                    }
                    Event::Paste(text) => {
                        app.paste(&text);
                        dirty = true;
                    }
                    Event::Mouse(mouse) => {
                        let prev_pointer = app.pointer;
                        let prev_frozen = app.selection.active();
                        pending = ght::selection::mouse(&mut app, geometry, mouse);
                        if mouse.kind != MouseEventKind::Moved
                            || (!prev_frozen && app.pointer != prev_pointer)
                            || pending.is_some()
                        {
                            dirty = true;
                        }
                    }
                    Event::Resize(_, _) => {
                        dirty = true;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    if let Some(job) = job {
        job.stop();
    }
    drop(local_worker);
    drop(ci_worker);
    drop(web_worker);
    drop(stack_worker);
    pictures.clear(&mut io::stdout())?;
    terminal.show_cursor()?;
    drop(_guard);
    if args.timings {
        for timing in timings {
            eprintln!("{timing}");
        }
    }
    outcome
}

fn resolve_target(args: &Args) -> Result<(Repo, Option<u64>)> {
    ensure!(args.pr != Some(0), "PR number must be positive");
    if let Some(target) = args.repository.as_ref().filter(|t| t.actions.is_some()) {
        ensure!(
            !args.demo
                && args.pr.is_none()
                && !args.archive_draft
                && !args.archive_conversation
                && !args.check_local,
            "Actions URLs cannot be combined with --demo, --pr, archive or --check-local options"
        );
        return Ok((target.repo.clone(), None));
    }
    if args.demo {
        return Ok(("example/demo".parse()?, Some(args.pr.unwrap_or(42))));
    }
    let target = args
        .repository
        .as_ref()
        .context("supply OWNER/REPO, a PR URL, or --demo")?;
    ensure!(
        target.pr.is_none() || args.pr.is_none() || target.pr == args.pr,
        "URL PR number conflicts with --pr"
    );
    let number = target.pr.or(args.pr);
    ensure!(
        !(args.archive_draft || args.archive_conversation) || number.is_some(),
        "archive requires a PR URL or --pr"
    );
    Ok((target.repo.clone(), number))
}
fn validate_url_transport(args: &Args, host: &str) -> Result<()> {
    // This managed proxy is a GitHub.com transport, not another GitHub instance.
    // Do not silently reinterpret a github.com URL as an Enterprise repository.
    ensure!(
        args.demo
            || args
                .repository
                .as_ref()
                .is_none_or(|t| t.pr.is_none() && t.actions.is_none())
            || matches!(host, "github.com" | "git-agent-proxy.perplexity.ai"),
        "GitHub.com URLs cannot be redirected by this GH_HOST; unset GH_HOST (Enterprise URLs are unsupported)"
    );
    Ok(())
}
/// The production staged read path, also exercised with a blocking functional API.
fn read_pr<T: Api>(
    github: &GitHub<T>,
    number: u64,
    seed: Option<PrHeader>,
    mut deliver: impl FnMut(Result<Response, String>),
) {
    let result = (|| -> Result<()> {
        let header = match seed {
            Some(header) => header,
            None => github.read_header(number)?,
        };
        deliver(Ok(Response::Header(header.pr.clone())));
        let pr = github.load_diff(header)?;
        let head = pr.summary.head_sha.clone();
        let base = pr.base_sha.clone();
        deliver(Ok(Response::Loaded(pr)));
        deliver(Ok(Response::Discussion(
            github.load_discussion(number, head, base),
        )));
        Ok(())
    })();
    if let Err(e) = result {
        deliver(Err(format!("{e:#}")));
    }
}

fn perform(app: &App, effect: &Effect, host: &str, cancel: Arc<AtomicBool>) -> Result<Response> {
    if app.demo {
        return app.demo_response(effect);
    }
    let github = GitHub::new(app.repo.clone(), host.into(), cancel);
    match effect {
        Effect::Navigate(_) => anyhow::bail!("headless check does not navigate"),
        Effect::List => github.list_pull_requests().map(Response::List),
        Effect::Load(n) => github.load_pull_request(*n).map(Response::Loaded),
        Effect::Submit(_) | Effect::Conversation(_) => {
            anyhow::bail!("headless check cannot publish")
        }
    }
}

/// Resolve configuration once in assembly; the adapter and storage share it.
fn validated_host(value: Option<&str>) -> Result<String> {
    let host = value.unwrap_or("github.com").to_ascii_lowercase();
    ensure!(
        host.len() <= 253
            && host.split('.').all(|label| !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')),
        "GH_HOST must be a hostname, not a URL, path, or host:port"
    );
    Ok(host)
}

#[derive(PartialEq, Eq)]
struct CiViewToken {
    geometry_revision: u64,
    scroll_top: usize,
    scroll_height: usize,
    visible_lines_hash: u64,
    cache_demand: Option<ght::ci::OutputId>,
    requested_reveal: Option<ght::ci::OutputId>,
}

#[derive(PartialEq, Eq)]
struct PostDrawToken {
    input_suspended: bool,
    content_height: usize,
    local_doc_height: Option<usize>,
    ci_view: Option<CiViewToken>,
}

fn post_draw_token(app: &App) -> PostDrawToken {
    use std::hash::{Hash, Hasher};
    let local_doc_height = match &app.local.pane {
        Some(ght::reading::Pane::Document(doc)) => Some(doc.view.height),
        _ => None,
    };
    let ci_view = app.ci.view.as_ref().map(|v| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        v.visible_lines.hash(&mut hasher);
        CiViewToken {
            geometry_revision: v.geometry_revision,
            scroll_top: v.scroll.top,
            scroll_height: v.scroll.height,
            visible_lines_hash: hasher.finish(),
            cache_demand: v.cache_demand,
            requested_reveal: v.requested_reveal,
        }
    });
    PostDrawToken {
        input_suspended: app.input_suspended,
        content_height: app.content_view.height,
        local_doc_height,
        ci_view,
    }
}

#[cfg(test)]
#[path = "../tests/unit/cli.rs"]
mod tests;

mod destination;
use destination::read_destination;
