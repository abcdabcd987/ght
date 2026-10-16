//! Replay captured public REST responses, without authentication or network.
//! cargo run --release --example stress_pr -- HEADER.json PAGES.json [--view]
use anyhow::{Context, Result, ensure};
use ght::{
    app::{App, Response},
    domain::PatchCoverage,
    drafts::DraftStore,
    github::{Api, GitHub},
    preferences::DiffLayout,
    ui,
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::Value;
use std::time::{Duration, Instant};

struct Snapshot {
    header: Value,
    pages: Vec<Value>,
    route: String,
}
impl Api for Snapshot {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "snapshot replay cannot write");
        if endpoint == self.route {
            return Ok(self.header.clone());
        }
        let page = endpoint
            .strip_prefix(&format!("{}/files?per_page=100&page=", self.route))
            .context("endpoint not captured")?
            .parse::<usize>()?;
        self.pages
            .get(page.checked_sub(1).context("zero page")?)
            .cloned()
            .context("page not captured")
    }
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    ensure!(args.len() >= 2, "expected HEADER.json PAGES.json [--view]");
    let header: Value = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let pages = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let number = header["number"].as_u64().context("missing PR number")?;
    let repo = header["base"]["repo"]["full_name"]
        .as_str()
        .context("missing repo")?
        .parse()?;
    let route = format!("repos/{repo}/pulls/{number}");
    let github = GitHub::with_api(
        repo,
        Snapshot {
            header,
            pages,
            route,
        },
    );
    let start = Instant::now();
    let pr = github.load_diff(github.read_header(number)?)?;
    let parsed_ms = start.elapsed().as_secs_f64() * 1000.;
    let source_lines = pr.files.iter().map(|f| f.lines.len()).sum::<usize>();
    let missing = pr.files.iter().filter(|f| f.patch.is_none()).count();
    let complete = pr
        .files
        .iter()
        .filter(|f| f.coverage == PatchCoverage::Complete)
        .count();
    let renames = pr
        .files
        .iter()
        .filter(|f| f.coverage == PatchCoverage::RenameMetadata)
        .count();
    let invalid = pr
        .files
        .iter()
        .filter(|f| matches!(f.coverage, PatchCoverage::Invalid { .. }))
        .count();
    println!(
        "files={} absent_patches={missing} rows={source_lines} warnings={} complete={complete} rename_metadata={renames} invalid={invalid} parse={parsed_ms:.2}ms",
        pr.files.len(),
        pr.warnings.len()
    );
    if let Some(summary) = pr.coverage_summary() {
        println!("{summary}");
    }
    let root = tempfile::tempdir()?;
    let mut app = App::new(
        pr.summary
            .url
            .split("/pull/")
            .next()
            .context("PR URL")?
            .trim_start_matches("https://github.com/")
            .parse()?,
        "offline-stress".into(),
        true,
        DraftStore::new(root.path().into())?,
    );
    app.prefs.all_files = true;
    app.prefs.tree = true;
    app.prefs.layout = DiffLayout::Split;
    let start = Instant::now();
    app.receive(0, Ok(Response::Loaded(pr)));
    println!(
        "receive={:.2}ms projected_rows={}",
        start.elapsed().as_secs_f64() * 1000.,
        app.rows.len()
    );
    app.jump_diff();
    if args.get(2).is_some_and(|arg| arg == "--view") {
        return view(&mut app);
    }
    let mut terminal = Terminal::new(TestBackend::new(160, 48))?;
    let first = Instant::now();
    terminal.draw(|frame| {
        ui::draw(frame, &mut app);
    })?;
    println!("first_draw={:.2}ms", first.elapsed().as_secs_f64() * 1000.);
    let mut draws = Vec::new();
    let mut polls = Vec::new();
    while app.syntax_status().is_some() {
        ensure!(
            start.elapsed() < Duration::from_secs(120),
            "coloring did not settle"
        );
        let tick = Instant::now();
        app.poll_syntax();
        polls.push(tick.elapsed().as_secs_f64() * 1000.);
        let tick = Instant::now();
        app.move_by(if draws.len() % 2 == 0 { 1 } else { -1 });
        terminal.draw(|frame| {
            ui::draw(frame, &mut app);
        })?;
        draws.push(tick.elapsed().as_secs_f64() * 1000.);
        std::thread::sleep(Duration::from_millis(50));
    }
    for row in &app.rows {
        for cell in row.left.iter().chain(row.right.iter()) {
            ensure!(
                cell.text == cell.rich.to_string(),
                "source changed by styling"
            );
        }
    }
    draws.sort_by(f64::total_cmp);
    polls.sort_by(f64::total_cmp);
    println!(
        "color_settled={:.2}s active_move_draw_p95={:.3}ms max_completion_poll={:.2}ms samples={} source_text_preserved=true",
        start.elapsed().as_secs_f64(),
        draws
            .get(draws.len() * 95 / 100)
            .copied()
            .unwrap_or_default(),
        polls.last().copied().unwrap_or_default(),
        draws.len()
    );
    Ok(())
}
fn view(app: &mut App) -> Result<()> {
    use crossterm::{
        event::{self, Event, KeyEventKind},
        execute,
        terminal::*,
    };
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = execute!(
                std::io::stdout(),
                crossterm::cursor::Show,
                event::DisableMouseCapture,
                LeaveAlternateScreen
            );
            let _ = disable_raw_mode();
        }
    }
    enable_raw_mode()?;
    let _restore = Restore;
    execute!(
        std::io::stdout(),
        EnterAlternateScreen,
        event::EnableMouseCapture
    )?;
    let mut terminal = Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout()))?;
    while !app.quit {
        app.poll_syntax();
        let mut geometry = ui::Geometry::default();
        terminal.draw(|frame| {
            geometry = ui::draw(frame, app);
        })?;
        if event::poll(Duration::from_millis(50))? {
            let effect = match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
                Event::Mouse(mouse) => ui::mouse(app, geometry, mouse),
                _ => None,
            };
            if effect.is_some() {
                app.status = "Offline captured snapshot; network disabled".into();
            }
        }
    }
    Ok(())
}
