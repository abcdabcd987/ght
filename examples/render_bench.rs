//! Small-fixture viewport measurement, not a repository/million-line benchmark.
use ght::{
    app::{App, Response},
    demo,
    drafts::DraftStore,
    ui,
};
use ratatui::{Terminal, backend::TestBackend};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(
        "example/demo".parse()?,
        "demo".into(),
        true,
        DraftStore::new(dir.path().into())?,
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app.jump_diff();
    let mut terminal = Terminal::new(TestBackend::new(120, 36))?;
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
        "120x36 TestBackend, demo 2 files/22 diff rows, 1000 move+draw frames: p50={:.1}us p95={:.1}us p99={:.1}us",
        micros[500], micros[950], micros[990]
    );
    Ok(())
}
