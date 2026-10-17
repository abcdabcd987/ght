//! Captured API + real public Git, using the production owned lane and driver.
//! No GitHub writes: App is in demo mode. Only the Git remote is contacted.
//! local_stress HEADER PAGES MERGE_BASE PROFILE [--view] [--search TEXT]
use anyhow::{Context, Result, ensure};
use ght::{
    app::{App, Response},
    domain::{PatchCoverage, Repo},
    drafts::DraftStore,
    github::{Api, GitHub},
    local::{Comparison, GitStore, Snapshot, atomic_json},
    local_worker::{Action, Worker, drive},
    ui,
};
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

struct Captured {
    header: Value,
    pages: Vec<Value>,
    route: String,
}
impl Api for Captured {
    fn request(&self, route: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "captured API cannot write");
        if route == self.route {
            return Ok(self.header.clone());
        }
        let page: usize = route
            .strip_prefix(&format!("{}/files?per_page=100&page=", self.route))
            .context("uncaptured route")?
            .parse()?;
        self.pages
            .get(page.checked_sub(1).context("zero page")?)
            .cloned()
            .context("uncaptured page")
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    ensure!(
        args.len() >= 4,
        "expected HEADER PAGES MERGE_BASE PROFILE [--view] [--search TEXT]"
    );
    let header: Value = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let pages = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let number = header["number"].as_u64().context("PR number")?;
    let repo: Repo = header["base"]["repo"]["full_name"]
        .as_str()
        .context("repository")?
        .parse()?;
    let api = GitHub::with_api(
        repo.clone(),
        Captured {
            route: format!("repos/{repo}/pulls/{number}"),
            header,
            pages,
        },
    );
    let pr = api.load_diff(api.read_header(number)?)?;
    let profile = PathBuf::from(&args[3]);
    let store = GitStore::new(&profile, &repo, "github.com")?;
    let comparison = Comparison {
        snapshot: Snapshot::from_pr(&pr)?,
        merge_base: args[2].clone().try_into()?,
    };
    atomic_json(&store.comparison_path(&comparison.snapshot), &comparison)?;
    let mut app = App::new(
        repo.clone(),
        "captured-public".into(),
        true,
        DraftStore::new(profile.clone())?,
    );
    app.local.enabled = true;
    app.prefs.all_files = true;
    app.prefs.layout = ght::preferences::DiffLayout::Split;
    app.receive(0, Ok(Response::Loaded(pr)));
    let mut worker = Worker::new(profile, repo, "github.com".into())?;
    if args.iter().any(|a| a == "--view") {
        return view(&mut app, &mut worker);
    }
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 48))?;
    let started = Instant::now();
    let mut previous = String::new();
    let mut frame_count = 0;
    let mut frame_total = 0.;
    let mut frame_max = 0f64;
    let mut drive_max = 0f64;
    loop {
        let now = Instant::now();
        drive(&mut app, &mut worker);
        drive_max = drive_max.max(now.elapsed().as_secs_f64() * 1000.);
        app.poll_syntax();
        let now = Instant::now();
        terminal.draw(|f| {
            ui::draw(f, &mut app);
        })?;
        let ms = now.elapsed().as_secs_f64() * 1000.;
        frame_total += ms;
        frame_count += 1;
        frame_max = frame_max.max(ms);
        if app.local.status != previous {
            println!(
                "{:.2}s {}",
                started.elapsed().as_secs_f64(),
                app.local.status
            );
            previous.clone_from(&app.local.status);
        }
        if app.local.failed || app.local.qualified {
            break;
        }
        ensure!(
            started.elapsed() < Duration::from_secs(600),
            "qualification timed out"
        );
        std::thread::sleep(Duration::from_millis(16));
    }
    ensure!(app.local.qualified, "Git failed: {:?}", app.local.details);
    let pr = app.pr.as_ref().unwrap();
    println!(
        "recovered={} unavailable={} rows={} elapsed={:.2}s frame_mean={:.3}ms frame_max={frame_max:.3}ms drive_max={drive_max:.3}ms cache_bytes={}",
        pr.files
            .iter()
            .filter(|f| f.coverage == PatchCoverage::Local)
            .count(),
        pr.unavailable_files(),
        app.rows.len(),
        started.elapsed().as_secs_f64(),
        frame_total / frame_count as f64,
        ght::process::disk_bytes(store.path())?
    );
    for detail in &app.local.details {
        println!("detail: {detail}");
    }
    if let Some(query) = args
        .iter()
        .position(|a| a == "--search")
        .and_then(|i| args.get(i + 1))
    {
        app.local
            .request(Action::Search(query.clone()), "Preparing repository search");
        let start = Instant::now();
        loop {
            drive(&mut app, &mut worker);
            match &app.local.pane {
                Some(ght::reading::Pane::Search(s)) => {
                    println!(
                        "search={} hits={} limited={} elapsed={:.2}s",
                        query,
                        s.result.hits.len(),
                        s.result.limited,
                        start.elapsed().as_secs_f64()
                    );
                    break;
                }
                Some(ght::reading::Pane::Error(e)) => anyhow::bail!("{e}"),
                _ => {}
            }
            ensure!(
                start.elapsed() < Duration::from_secs(600),
                "search timed out"
            );
            std::thread::sleep(Duration::from_millis(16));
        }
    }
    Ok(())
}
fn view(app: &mut App, worker: &mut Worker) -> Result<()> {
    use crossterm::{
        event::{self, DisableMouseCapture, EnableMouseCapture, Event},
        execute,
        terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
    };
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = disable_raw_mode();
            let _ = execute!(
                std::io::stdout(),
                DisableMouseCapture,
                LeaveAlternateScreen,
                crossterm::cursor::Show
            );
        }
    }
    enable_raw_mode()?;
    let _restore = Restore;
    execute!(std::io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout()))?;
    while !app.quit {
        drive(app, worker);
        app.poll_syntax();
        let mut geometry = None;
        terminal.draw(|f| {
            geometry = Some(ui::draw(f, app));
        })?;
        if event::poll(Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(k) if k.kind == event::KeyEventKind::Press => {
                    if app.key(k).is_some() {
                        app.status = "Captured API: live API writes and refresh disabled".into();
                    }
                }
                Event::Mouse(m) => {
                    if let Some(g) = geometry {
                        ui::mouse(app, g, m);
                    }
                }
                Event::Paste(s) => app.paste(&s),
                _ => {}
            }
        }
    }
    Ok(())
}
