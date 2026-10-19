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
    let cold = Instant::now();
    app.open_ci(None)?;
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    let job = app.ci.detail.as_ref().unwrap().jobs[0].key;
    app.ci.select_job(Some(job));
    let mut terminal = Terminal::new(TestBackend::new(120, 36))?;
    terminal.draw(|f| {
        ui::draw(f, &mut app);
    })?;
    println!(
        "Offline CI entry from cached PR summary, demo metadata+first frame: {:.2}ms",
        cold.elapsed().as_secs_f64() * 1000.
    );
    let number = app.ci.detail.as_ref().unwrap().jobs[0].steps[0].number;
    app.ci.toggle_group(GroupId::Step(number));
    let request = app.ci_next().unwrap();
    let grouped = std::env::args().any(|a| a == "--grouped");
    let input = if grouped {
        "2026-10-17T18:20:00Z ##[group]X\n2026-10-17T18:20:01Z 世界\n2026-10-17T18:20:02Z ##[endgroup]\n".repeat(2_666)
    } else {
        "2026-10-17T18:20:00Z x\n".repeat(8_000)
    };
    let log = Log::parse(input.as_bytes());
    let lines = log.lines.len();
    assert!(input.len() <= 256 * 1024);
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
            output: OutputId::Step {
                number,
                position: 0,
            },
            token: [1; 32],
            log,
            start: 0,
            next: None,
            total: input.len() as u64,
            source: "synthetic step window".into(),
        })),
    );
    app.ci.view.as_mut().unwrap().groups = groups;
    let outputs = if std::env::args().any(|a| a == "--eleven-steps") {
        11
    } else {
        1
    };
    if outputs > 1 {
        let first = OutputId::Step {
            number,
            position: 0,
        };
        let page = app.ci.view.as_ref().unwrap().output_pages[&first]
            .first()
            .clone();
        let step = app.ci.detail.as_ref().unwrap().jobs[0].steps[0].clone();
        app.ci.detail.as_mut().unwrap().jobs[0].steps.truncate(1);
        for position in 1..outputs {
            let number = number + position as u64;
            app.ci.detail.as_mut().unwrap().jobs[0].steps.push(Step {
                number,
                name: format!("Synthetic step {number}"),
                ..step.clone()
            });
            let output = OutputId::Step { number, position };
            let view = app.ci.view.as_mut().unwrap();
            view.groups.insert(output.group(), true);
            for group in &page.log.groups {
                view.groups.insert(output.line(group.start), true);
            }
            view.output_pages.insert(
                output,
                OutputBuffer::new(OutputPage {
                    output,
                    ..page.clone()
                }),
            );
        }
        app.ci.revision += 1;
    }
    app.ci.follow_tail();
    let first = Instant::now();
    terminal.draw(|f| {
        ui::draw(f, &mut app);
    })?;
    println!(
        "{outputs} × {lines}-line synthetic CI logs (grouped={grouped}), first 120x36 projection+draw: {:.2}ms",
        first.elapsed().as_secs_f64() * 1000.
    );
    let mut samples = Vec::new();
    for i in 0..1000 {
        let start = Instant::now();
        app.ci.scroll(if i % 2 == 0 { -1 } else { 1 });
        app.ci.maintain_reading_cache();
        terminal.draw(|f| {
            ui::draw(f, &mut app);
        })?;
        samples.push(start.elapsed().as_secs_f64() * 1e6);
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "1000 cached scroll+cache-maintenance+draw frames: p50={:.1}us p95={:.1}us p99={:.1}us",
        samples[500], samples[950], samples[990]
    );
    let mut reopen = Vec::new();
    for _ in 0..100 {
        app.key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Esc,
            crossterm::event::KeyModifiers::NONE,
        ));
        let start = Instant::now();
        app.open_ci(None)?;
        terminal.draw(|f| {
            ui::draw(f, &mut app);
        })?;
        reopen.push(start.elapsed().as_secs_f64() * 1e6);
    }
    reopen.sort_by(f64::total_cmp);
    println!(
        "100 warm cached CI reopen+frame samples: p50={:.1}us p95={:.1}us",
        reopen[50], reopen[95]
    );
    Ok(())
}
