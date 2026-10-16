use anyhow::{Context, Result, ensure};
use clap::Parser;
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ght::{app::*, domain::Repo, drafts::DraftStore, github::GitHub, ui};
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
    time::Duration,
};

#[derive(Parser)]
#[command(
    version,
    about = "Read and review GitHub pull requests in your terminal"
)]
struct Args {
    /// GitHub.com OWNER/REPO (not needed for --demo).
    repository: Option<Repo>,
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
    #[arg(long, requires = "pr", conflicts_with = "check")]
    archive_draft: bool,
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
    let args = Args::parse();
    let host = if args.demo {
        "github.com".into()
    } else {
        validated_host(std::env::var("GH_HOST").ok().as_deref())?
    };
    ensure!(args.pr != Some(0), "PR number must be positive");
    let repo = if args.demo {
        "example/demo".parse()?
    } else {
        args.repository.context("supply OWNER/REPO or --demo")?
    };
    let account = if args.demo {
        "demo".into()
    } else {
        eprintln!("Checking your GitHub CLI account on {host}…");
        GitHub::new(repo.clone(), host.clone(), Arc::new(AtomicBool::new(false)))
            .account()
            .with_context(|| format!("authenticate with `gh auth login --hostname {host}`"))?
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
    let store = DraftStore::new(root)?;
    if args.archive_draft {
        println!(
            "Draft and journal preserved at {}",
            store.archive(&repo, args.pr.unwrap())?.display()
        );
        println!(
            "Next launch starts a fresh draft. An archived uncertain send may already exist on GitHub."
        );
        return Ok(());
    }
    let mut app = App::new(repo.clone(), account, args.demo, store);
    let first = if args.demo {
        Effect::Load(42)
    } else {
        args.pr.map(Effect::Load).unwrap_or(Effect::List)
    };
    if args.check {
        let result = perform(&app, &first, &host, Arc::new(AtomicBool::new(false)))?;
        match result {
            Response::List(prs) => {
                println!("Read {} open PRs (first 100) from {}", prs.len(), repo)
            }
            Response::Loaded(pr) => println!(
                "Read {} #{}: {} files, {} discussion entries, {} diff rows, {} coverage warnings",
                repo,
                pr.summary.number,
                pr.files.len(),
                pr.discussion.len(),
                pr.files.iter().map(|f| f.lines.len()).sum::<usize>(),
                pr.warnings.len()
            ),
            Response::Submitted(_) => unreachable!("check never writes"),
        }
        return Ok(());
    }
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "interactive mode needs a terminal; use --check for a read-only smoke test"
    );
    let _guard = TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let (tx, rx) = mpsc::channel();
    let mut pending = Some(first);
    let mut job: Option<Job> = None;
    let outcome = (|| -> Result<()> {
        loop {
            if let Some(effect) = pending.take() {
                if let Some(previous) = job.take() {
                    previous.stop();
                }
                let generation = app.begin(&effect);
                if app.demo {
                    let response = app.demo_response(&effect).map_err(|e| format!("{e:#}"));
                    app.receive(generation, response);
                } else {
                    let cancel = Arc::new(AtomicBool::new(false));
                    let github = GitHub::new(repo.clone(), host.clone(), cancel.clone());
                    let account = app.account.clone();
                    let tx = tx.clone();
                    let handle = thread::spawn(move || {
                        let result = match effect {
                            Effect::List => github.list_pull_requests().map(Response::List),
                            Effect::Load(n) => github.load_pull_request(n).map(Response::Loaded),
                            Effect::Submit(request) => github
                                .submit_review(&request, &account)
                                .map(Response::Submitted),
                        }
                        .map_err(|e| format!("{e:#}"));
                        let _ = tx.send((generation, result));
                    });
                    job = Some(Job {
                        cancel,
                        handle: Some(handle),
                    });
                }
            }
            while let Ok((generation, response)) = rx.try_recv() {
                app.receive(generation, response);
            }
            let mut geometry = ui::Geometry::default();
            terminal.draw(|frame| {
                geometry = ui::draw(frame, &mut app);
            })?;
            if app.quit {
                break;
            }
            if event::poll(Duration::from_millis(50))? {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => pending = app.key(key),
                    Event::Paste(text) => app.paste(&text),
                    Event::Mouse(mouse) => pending = ui::mouse(&mut app, geometry, mouse),
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    if let Some(job) = job {
        job.stop();
    }
    terminal.show_cursor()?;
    outcome
}

fn perform(app: &App, effect: &Effect, host: &str, cancel: Arc<AtomicBool>) -> Result<Response> {
    if app.demo {
        return app.demo_response(effect);
    }
    let github = GitHub::new(app.repo.clone(), host.into(), cancel);
    match effect {
        Effect::List => github.list_pull_requests().map(Response::List),
        Effect::Load(n) => github.load_pull_request(*n).map(Response::Loaded),
        Effect::Submit(_) => anyhow::bail!("headless check cannot publish"),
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

#[cfg(test)]
#[path = "../tests/unit/cli.rs"]
mod tests;
