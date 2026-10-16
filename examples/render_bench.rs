//! Small-fixture viewport measurement, not a repository/million-line benchmark.
use ght::{
    app::{App, Response},
    demo,
    drafts::DraftStore,
    preferences::DiffLayout,
    ui,
};
use ratatui::{Terminal, backend::TestBackend};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let cold = Instant::now();
    let mut app = App::new(
        "example/demo".parse()?,
        "demo".into(),
        true,
        DraftStore::new(dir.path().into())?,
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    println!(
        "Demo App construction + immediate plain-source projection: {:.2}ms",
        cold.elapsed().as_secs_f64() * 1000.
    );
    let mut terminal = Terminal::new(TestBackend::new(120, 36))?;
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        app.prefs.layout = layout;
        app.prefs.all_files = true;
        app.rebuild_rows();
        let coloring = Instant::now();
        while app.syntax_status().is_some() {
            anyhow::ensure!(
                coloring.elapsed().as_secs() < 10,
                "syntax worker did not finish: {:?}",
                app.syntax_status()
            );
            app.poll_syntax();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        app.jump_diff();
        terminal.draw(|f| {
            ui::draw(f, &mut app);
        })?;
        let mut micros = Vec::new();
        for i in 0..1000 {
            let start = Instant::now();
            app.move_by(if i % 2 == 0 { 1 } else { -1 });
            terminal.draw(|f| {
                ui::draw(f, &mut app);
            })?;
            micros.push(start.elapsed().as_secs_f64() * 1e6);
        }
        micros.sort_by(f64::total_cmp);
        println!(
            "120x36 TestBackend, {layout:?} continuous demo 2 files/22 source rows, 1000 move+draw frames: p50={:.1}us p95={:.1}us p99={:.1}us",
            micros[500], micros[950], micros[990]
        );
    }
    Ok(())
}
