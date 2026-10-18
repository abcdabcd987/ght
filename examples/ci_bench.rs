//! Bounded synthetic log viewport measurement, not a remote streaming benchmark.
use ght::{
    app::{App, Response},
    ci::*,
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
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    app.open_ci(None)?;
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    let job = app.ci.detail.as_ref().unwrap().jobs[0].key;
    app.ci.select_job(Some(job));
    let mut terminal = Terminal::new(TestBackend::new(120, 36))?;
    terminal.draw(|f| {
        ui::draw(f, &mut app);
    })?;
    let number = app.ci.detail.as_ref().unwrap().jobs[0].steps[0].number;
    app.ci.toggle_group(GroupId::Step(number));
    let request = app.ci_next().unwrap();
    let grouped = std::env::args().any(|a| a == "--grouped");
    let input = if grouped {
        "2026-10-17T18:20:00Z ##[group]X\n2026-10-17T18:20:01Z 世界\n2026-10-17T18:20:02Z ##[endgroup]\n".repeat(10_000)
    } else {
        "2026-10-17T18:20:00Z x\n".repeat(30_000)
    };
    let log = Log::parse(input.as_bytes());
    assert!(input.len() <= 1024 * 1024);
    let mut groups: std::collections::BTreeMap<_, _> = log
        .groups
        .iter()
        .map(|g| {
            (
                match g.id {
                    GroupId::Line(i) => GroupId::StepLine(number, i),
                    id => id,
                },
                true,
            )
        })
        .collect();
    groups.insert(GroupId::Step(number), true);
    app.ci_receive(
        request,
        Ok(Reply::Output(OutputPage {
            log,
            start: 0,
            next: None,
            total: input.len() as u64,
            source: "synthetic step window".into(),
        })),
    );
    app.ci.view.as_mut().unwrap().groups = groups;
    app.ci.follow_tail();
    let first = Instant::now();
    terminal.draw(|f| {
        ui::draw(f, &mut app);
    })?;
    println!(
        "30,000-line synthetic CI log (grouped={grouped}), first 120x36 projection+draw: {:.2}ms",
        first.elapsed().as_secs_f64() * 1000.
    );
    let mut samples = Vec::new();
    for i in 0..1000 {
        let start = Instant::now();
        app.ci.scroll(if i % 2 == 0 { -1 } else { 1 });
        terminal.draw(|f| {
            ui::draw(f, &mut app);
        })?;
        samples.push(start.elapsed().as_secs_f64() * 1e6);
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "1000 cached viewport scroll+draw frames: p50={:.1}us p95={:.1}us p99={:.1}us",
        samples[500], samples[950], samples[990]
    );
    Ok(())
}
