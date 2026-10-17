//! Offline event-thread vs syntax-worker timing on deterministic Rust patches.
use ght::{
    app::{App, Response},
    demo,
    domain::{ChangedFile, parse_patch},
    drafts::DraftStore,
    ui,
};
use ratatui::{Terminal, backend::TestBackend};
use std::time::{Duration, Instant};
fn frames(app: &mut App, terminal: &mut Terminal<TestBackend>) -> anyhow::Result<f64> {
    let start = Instant::now();
    for i in 0..100 {
        app.move_by(if i % 2 == 0 { 1 } else { -1 });
        terminal.draw(|frame| {
            ui::draw(frame, app);
        })?;
    }
    Ok(start.elapsed().as_secs_f64() * 10_000.)
}
fn main() -> anyhow::Result<()> {
    for count in [5000, 10000] {
        let mut patch = format!("@@ -0,0 +1,{count} @@\n");
        for n in 0..count {
            patch.push_str(&format!(
                "+let value_{n} = Some(\"hello 世界\"); // source preservation and cost\n"
            ));
        }
        let mut pr = demo::pull_request();
        pr.files = vec![ChangedFile {
            path: "src/example.rs".into(),
            previous_path: None,
            coverage: ght::domain::PatchCoverage::Complete,
            review_lines: None,
            status: "added".into(),
            additions: count,
            deletions: 0,
            lines: parse_patch(&patch)?,
            patch: Some(patch.clone()),
        }];
        let dir = tempfile::tempdir()?;
        let mut app = App::new(
            "example/demo".parse()?,
            "demo".into(),
            true,
            DraftStore::new(dir.path().into())?,
        );
        let start = Instant::now();
        app.receive(0, Ok(Response::Loaded(pr)));
        let receive_ms = start.elapsed().as_secs_f64() * 1000.;
        app.jump_diff();
        let mut terminal = Terminal::new(TestBackend::new(120, 36))?;
        let first = Instant::now();
        terminal.draw(|frame| {
            ui::draw(frame, &mut app);
        })?;
        let first_ms = first.elapsed().as_secs_f64() * 1000.;
        let active_us = frames(&mut app, &mut terminal)?;
        let mut max_poll_ms = 0f64;
        while app.syntax_status().is_some() {
            anyhow::ensure!(
                start.elapsed() < Duration::from_secs(20),
                "syntax did not finish: {:?}",
                app.syntax_status()
            );
            let tick = Instant::now();
            app.poll_syntax();
            max_poll_ms = max_poll_ms.max(tick.elapsed().as_secs_f64() * 1000.);
            std::thread::sleep(Duration::from_millis(1));
        }
        let ready_ms = start.elapsed().as_secs_f64() * 1000.;
        for row in &app.rows {
            for cell in row.left.iter().chain(row.right.iter()) {
                assert_eq!(cell.text, cell.rich.to_string());
            }
        }
        let colored_us = frames(&mut app, &mut terminal)?;
        println!(
            "{count} lines/{} bytes: receive={receive_ms:.2}ms first_draw={first_ms:.3}ms active_move_draw_mean={active_us:.1}us colored_move_draw_mean={colored_us:.1}us max_completion_poll={max_poll_ms:.2}ms syntax_ready={ready_ms:.1}ms",
            patch.len()
        );
    }
    Ok(())
}
