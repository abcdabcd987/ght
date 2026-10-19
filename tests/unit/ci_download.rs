use super::*;
use crate::transfer::{Phase, Progress};
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

struct CapturedApi {
    files: FilesApi,
    job: Value,
    offline: std::cell::Cell<bool>,
}
impl CapturedApi {
    fn new(native: bool) -> Self {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(include_bytes!(
            "../fixtures/ci-owned-step-oracle.zip"
        )))
        .unwrap();
        let mut whole = Vec::new();
        zip.by_name("whole.txt")
            .unwrap()
            .read_to_end(&mut whole)
            .unwrap();
        let steps: Vec<Value> =
            serde_json::from_reader(zip.by_name("steps.json").unwrap()).unwrap();
        let mut files = step_contract::small_api();
        files.raw.as_file().set_len(0).unwrap();
        files.raw.reopen().unwrap().write_all(&whole).unwrap();
        files.archive_with("0_job.txt");
        let mut job = files.metadata.job();
        job["steps"] = Value::Array(steps.iter().map(|s| json!({
            "number":s["number"],"name":s["name"],"started_at":s["started"],"completed_at":s["completed"],
            "status":"completed","conclusion":"success"
        })).collect());
        if native {
            job["steps"][6]["started_at"] = json!("2050-01-01T00:00:00Z");
            job["steps"][6]["completed_at"] = json!("2050-01-01T00:00:00Z");
            files.archive.as_file().set_len(0).unwrap();
            let mut writer = zip::ZipWriter::new(files.archive.reopen().unwrap());
            writer
                .start_file("0_job.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&whole).unwrap();
            writer
                .start_file("job/7_build.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"NATIVE ONLY\n").unwrap();
            writer.finish().unwrap();
        }
        files.metadata.jobs = Some(vec![job.clone()]);
        Self {
            files,
            job,
            offline: Default::default(),
        }
    }
}
impl Api for &CapturedApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(!self.offline.get(), "offline");
        if endpoint.ends_with("/actions/jobs/501") {
            return Ok(self.job.clone());
        }
        (&self.files.metadata).request(endpoint, payload)
    }
    fn download(&self, endpoint: &str, file: std::fs::File, limit: usize) -> Result<()> {
        ensure!(!self.offline.get(), "offline");
        (&self.files).download(endpoint, file, limit)
    }
    fn range(&self, endpoint: &str, start: u64, length: usize) -> Result<ByteRange> {
        ensure!(!self.offline.get(), "offline");
        (&self.files).range(endpoint, start, length)
    }
}
#[test]
fn real_archive_fallback_renders_only_selected_reconstructed_step_and_reuses_it_offline() {
    for width in [55, 180] {
        let api = CapturedApi::new(false);
        let (_dir, mut app, mut store) = step_contract::exact_app(&api);
        let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
        for number in [8, 6] {
            frame(&mut app, width, 36);
            let row = app
                .ci
                .view
                .as_ref()
                .unwrap()
                .group_rows
                .iter()
                .find(|(g, _)| *g == GroupId::Step(number))
                .unwrap()
                .1;
            app.ci.view.as_mut().unwrap().scroll.top = row.saturating_sub(1);
            step_contract::click_step(&mut app, number, width);
            let request = app.ci_next().unwrap();
            let Read::Output(wanted) = request.read else {
                panic!("step read")
            };
            let page = remote
                .ci_output(wanted, HEAD, &mut store, &AtomicBool::new(false))
                .unwrap();
            assert_eq!(page.output, wanted.output);
            assert_eq!(page.source, OutputSource::Reconstructed);
            let text = page.log.lines.join("\n");
            if number == 8 {
                assert!(text.contains("CI-PTY PASS") && text.contains("REVIEW-GROUP-PTY PASS"));
                assert!(!text.contains("grep") && !text.contains("Finished `release`"));
            } else {
                assert!(text.contains("cargo test") && !text.contains("PTY PASS:"));
            }
            app.ci_receive(request, Ok(Reply::Output(page)));
            let (visible, _) = frame(&mut app, width, 36);
            assert!(visible.contains("Reconstructed"), "{visible}");
            let view = app.ci.view.as_ref().unwrap();
            assert_eq!(view.selected_group, Some(GroupId::Step(number)));
            assert!(!view.output_pages.contains_key(&OutputId::Job));
            assert!(!view.group_rows.iter().any(|(g, _)| *g == GroupId::Output));
            api.offline.set(true);
        }
    }
}

#[test]
fn all_eleven_actual_steps_remain_open_readable_and_colored_without_folding_previous_outputs() {
    for width in [55, 180] {
        let api = CapturedApi::new(false);
        let (_dir, mut app, mut store) = step_contract::exact_app(&api);
        let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(include_bytes!(
            "../fixtures/ci-owned-step-oracle.zip"
        )))
        .unwrap();
        let oracle: Vec<Value> =
            serde_json::from_reader(zip.by_name("steps.json").unwrap()).unwrap();
        let mut opened = Vec::new();
        let mut colored = 0;
        for capture in &oracle {
            let number = capture["number"].as_u64().unwrap();
            frame(&mut app, width, 36);
            let row = app
                .ci
                .view
                .as_ref()
                .unwrap()
                .group_rows
                .iter()
                .find(|(g, _)| *g == GroupId::Step(number))
                .unwrap()
                .1;
            let top = app.ci.view.as_ref().unwrap().scroll.top;
            app.ci.scroll(row.saturating_sub(1) as isize - top as isize);
            step_contract::click_step(&mut app, number, width);
            let request = app.ci_next().unwrap();
            let Read::Output(wanted) = request.read else {
                panic!("step request")
            };
            let page = remote
                .ci_output(wanted, HEAD, &mut store, &AtomicBool::new(false))
                .unwrap();
            let expected = Log::parse(capture["body"].as_str().unwrap().as_bytes());
            assert_eq!(page.log.lines, expected.lines, "step {number}");
            assert_eq!(
                page.log.styles, expected.styles,
                "actual ANSI for step {number}"
            );
            colored += page.log.styles.iter().filter(|s| !s.is_empty()).count();
            assert!(page.next.is_none());
            opened.push((wanted.output, page.log.clone()));
            app.ci_receive(request, Ok(Reply::Output(page)));
            frame(&mut app, width, 36);
            let view = app.ci.view.as_ref().unwrap();
            assert!(view.output_errors.is_empty());
            assert!(view.output_cold.is_empty(), "small steps fit together");
            assert_eq!(view.output_pages.len(), opened.len());
            for (output, expected) in &opened {
                assert_eq!(view.groups.get(&output.group()), Some(&true));
                assert_eq!(&view.output_pages[output].composed.0, expected);
            }
            api.offline.set(true); // The other ten use the warm qualified source.
        }
        assert_eq!(opened.len(), 11);
        assert!(
            colored > 50,
            "actual captured Cargo SGR, not keyword recoloring"
        );
        for _ in 0..5 {
            frame(&mut app, width, 36);
            assert!(app.ci_next().is_none(), "idle expansion must settle");
        }
    }
}

#[test]
fn fifth_small_output_is_admitted_while_all_four_prior_outputs_are_visible() {
    let api = CapturedApi::new(false);
    let (_dir, mut app, _store) = step_contract::exact_app(&api);
    for number in 1..=5 {
        step_contract::click_step(&mut app, number, 180);
        let request = app.ci_next().unwrap();
        let Read::Output(p) = request.read else {
            panic!()
        };
        if number == 5 {
            let v = app.ci.view.as_ref().unwrap();
            assert_eq!(v.output_pages.len(), 4);
            assert!(
                v.output_ranges
                    .values()
                    .all(|(a, b)| v.scroll.top <= *b && v.scroll.top + v.scroll.height >= *a)
            );
        }
        app.ci_receive(
            request,
            Ok(Reply::Output(OutputPage {
                output: p.output,
                token: [3; 32],
                log: Log::parse(format!("step {number}\n").as_bytes()),
                start: 0,
                next: None,
                total: 7,
                source: "tiny".into(),
            })),
        );
        frame(&mut app, 180, 36);
        let v = app.ci.view.as_ref().unwrap();
        assert_eq!(v.output_pages.len(), number as usize);
        assert!(v.output_errors.is_empty());
        assert!((1..=number).all(|n| v.groups[&GroupId::Step(n)]));
    }
}

#[test]
fn actual_cargo_ansi_colors_paint_light_and_dark_without_chrome_or_reset_bleed() {
    use ratatui::style::{Color, Modifier};
    for theme in ["github-light", "github-dark-default"] {
        let api = CapturedApi::new(false);
        let (_dir, mut app, mut store) = step_contract::exact_app(&api);
        app.theme_index = crate::theme::resolve(&app.themes, theme).unwrap();
        step_contract::click_step(&mut app, 5, 180);
        let request = app.ci_next().unwrap();
        let Read::Output(p) = request.read else {
            panic!()
        };
        let page = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(p, HEAD, &mut store, &AtomicBool::new(false))
            .unwrap();
        let index = page
            .log
            .lines
            .iter()
            .position(|l| l.contains("Finished"))
            .unwrap();
        assert!(
            page.log.styles[index]
                .iter()
                .any(|r| r.style.fg == Some(crate::ansi::Color::Indexed(10)))
        );
        app.ci_receive(request, Ok(Reply::Output(page)));
        frame(&mut app, 180, 36);
        let row = app
            .ci_cache
            .log_rows
            .iter()
            .find(|(g, _)| *g == p.output.line(index))
            .unwrap()
            .1;
        app.ci.view.as_mut().unwrap().scroll.top = row;
        let mut terminal = Terminal::new(TestBackend::new(180, 36)).unwrap();
        let mut geometry = Default::default();
        terminal
            .draw(|f| geometry = crate::ui::draw(f, &mut app))
            .unwrap();
        let (y, offset) = (geometry.ci_content.y..geometry.ci_content.bottom())
            .find_map(|y| {
                let line = (geometry.ci_content.x..geometry.ci_content.right())
                    .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                    .collect::<String>();
                line.find("Finished")
                    .map(|i| (y, line[..i].chars().count()))
            })
            .expect("actual Finished output remains visible even when end clamps scroll");
        let cell = &terminal.backend().buffer()[(geometry.ci_content.x + offset as u16, y)];
        let wanted = if theme == "github-light" {
            Color::Rgb(26, 127, 55)
        } else {
            Color::Rgb(86, 211, 100)
        };
        assert_eq!(cell.fg, wanted);
        assert!(cell.modifier.contains(Modifier::BOLD));
        let after = &terminal.backend().buffer()[(geometry.ci_content.x + offset as u16 + 9, y)];
        assert_eq!(after.fg, crate::theme::rgb(app.themes[app.theme_index].fg));
        assert!(!after.modifier.contains(Modifier::BOLD));
        let stamp = &terminal.backend().buffer()[(geometry.ci_content.x + 2, y)];
        assert_ne!(
            stamp.fg, wanted,
            "source color does not recolor timestamp chrome"
        );
    }
}

#[test]
fn parked_mid_log_restores_its_typed_top_without_retargeting_an_independent_cursor() {
    let api = CapturedApi::new(false);
    let (_dir, mut app, store) = step_contract::exact_app(&api);
    let job = app.ci.view.as_ref().unwrap().job.unwrap();
    let other = JobKey {
        id: job.id + 123,
        ..job
    };
    let mut second = app.ci.detail.as_ref().unwrap().jobs[0].clone();
    second.key = other;
    app.ci.detail.as_mut().unwrap().jobs.push(second);
    let output = OutputId::Step {
        number: 5,
        position: 4,
    };
    let cursor = OutputId::Step {
        number: 6,
        position: 5,
    };
    for o in [output, cursor] {
        frame(&mut app, 180, 36);
        let row = app
            .ci
            .view
            .as_ref()
            .unwrap()
            .group_rows
            .iter()
            .find(|(g, _)| *g == o.group())
            .unwrap()
            .1;
        app.ci.view.as_mut().unwrap().scroll.top = row.saturating_sub(1);
        step_contract::click_step(
            &mut app,
            match o {
                OutputId::Step { number, .. } => number,
                _ => unreachable!(),
            },
            180,
        );
        let request = app.ci_next().unwrap();
        let body = if o == output {
            (0..100)
                .map(|i| format!("middle line {i} {}\n", "x".repeat(180)))
                .collect::<String>()
        } else {
            "cursor body\n".into()
        };
        app.ci_receive(
            request,
            Ok(Reply::Output(OutputPage {
                output: o,
                token: [4; 32],
                log: Log::parse(body.as_bytes()),
                start: 0,
                next: None,
                total: body.len() as u64,
                source: "parked fixture".into(),
            })),
        );
    }
    frame(&mut app, 180, 36);
    let top = app
        .ci_cache
        .log_rows
        .iter()
        .find(|(g, _)| *g == output.line(40))
        .unwrap()
        .1;
    app.ci.view.as_mut().unwrap().scroll.top = top;
    app.ci.view.as_mut().unwrap().horizontal = 12;
    frame(&mut app, 180, 36);
    let bookmark = app.ci.view.as_ref().unwrap().top_landmark.unwrap();
    let folds = app.ci.view.as_ref().unwrap().groups.clone();
    assert_eq!(bookmark.0, output.line(40));
    assert_eq!(
        app.ci.view.as_ref().unwrap().selected_group,
        Some(cursor.group())
    );
    app.ci.residency.budget =
        app.ci.view.as_ref().unwrap().output_pages[&output].resident_bytes() / 2;
    app.ci.select_job(Some(other));
    frame(&mut app, 180, 36);
    app.ci.maintain_reading_cache(); // Starts spill of parked output's large body.
    assert!(
        app.ci.readings[&(Some(job.run), Some(job))]
            .output_cold
            .contains_key(&output)
    );
    drop(store); // No network/spool fallback can recover this bookmark.
    api.offline.set(true);
    app.ci.select_job(Some(job));
    frame(&mut app, 180, 36); // Cold frame occurs BEFORE restore completion is admitted.
    assert!(
        !app.ci
            .view
            .as_ref()
            .unwrap()
            .output_pages
            .contains_key(&output)
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app
        .ci
        .view
        .as_ref()
        .unwrap()
        .output_pages
        .contains_key(&output)
    {
        assert!(Instant::now() < deadline, "local restore did not complete");
        frame(&mut app, 180, 36);
        assert!(
            app.ci_next().is_none(),
            "restoration must not request network"
        );
        std::thread::yield_now();
    }
    frame(&mut app, 180, 36);
    let view = app.ci.view.as_ref().unwrap();
    assert_eq!(view.top_landmark, Some(bookmark));
    assert_eq!(view.horizontal, 12);
    assert_eq!(view.selected_group, Some(cursor.group()));
    assert_eq!(view.groups, folds);
    assert!(view.output_errors.is_empty());
}
#[test]
fn missing_reconstructed_span_never_suppresses_an_exact_archive_member() {
    let api = CapturedApi::new(true);
    let (_dir, _app, mut store) = step_contract::exact_app(&api);
    let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
    let first = remote
        .ci_output(
            output(
                OutputId::Step {
                    number: 4,
                    position: 3,
                },
                0,
            ),
            HEAD,
            &mut store,
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(first.source, OutputSource::Reconstructed);
    let native = remote
        .ci_output(
            output(
                OutputId::Step {
                    number: 7,
                    position: 6,
                },
                0,
            ),
            HEAD,
            &mut store,
            &AtomicBool::new(false),
        )
        .unwrap();
    assert!(matches!(native.source, OutputSource::Native(_)));
    assert!(native.log.lines.iter().any(|s| s.contains("NATIVE ONLY")));
}
fn partial_page(output: OutputId, start: u64, next: Option<u64>) -> OutputPage {
    OutputPage {
        output,
        start,
        next,
        total: 4096,
        token: [7; 32],
        source: "fixture".into(),
        log: Log::parse(format!("retained {}\n", "x".repeat(220)).as_bytes()),
    }
}
#[test]
fn progress_targets_forward_or_nonadjacent_backward_boundary_without_hscroll_or_buffer_changes() {
    for earlier in [false, true] {
        let api = step_contract::small_api();
        let (_dir, mut app, _store) = step_contract::exact_app(&api);
        step_contract::click_step(&mut app, 4, 120);
        let first = app.ci_next().unwrap();
        let Read::Output(p) = first.read else {
            panic!()
        };
        app.ci_receive(
            first,
            Ok(Reply::Output(partial_page(p.output, 0, Some(256)))),
        );
        {
            let b = app
                .ci
                .view
                .as_mut()
                .unwrap()
                .output_pages
                .get_mut(&p.output)
                .unwrap();
            for i in 1..=5 {
                assert!(b.receive(partial_page(p.output, i * 256, Some((i + 1) * 256))));
                assert!(b.promote(false, &Default::default(), false));
            }
            assert!(b.first().start > 256);
            if earlier {
                assert_eq!(b.seek_group(p.output.line(0)), Some(0));
            }
        }
        app.ci.revision += 1;
        let start = if earlier { 0 } else { 6 * 256 };
        app.ci.next = Some(Read::Output(OutputRequest {
            start,
            expected: Some([7; 32]),
            end: earlier.then_some(256),
            ..p
        }));
        let request = app.ci_next().unwrap();
        frame(&mut app, 120, 12);
        let row = app
            .ci_cache
            .log_rows
            .iter()
            .find(|(id, _)| *id == GroupId::Boundary(p.output, earlier))
            .unwrap()
            .1;
        app.ci.scroll(row as isize);
        app.ci.view.as_mut().unwrap().scroll.top = row;
        app.ci.view.as_mut().unwrap().horizontal = 100;
        frame(&mut app, 120, 12);
        let v = app.ci.view.as_ref().unwrap();
        let snapshot = (
            v.scroll.top,
            v.horizontal,
            v.groups.clone(),
            v.selected_group,
        );
        let lines = v.output_pages[&p.output].composed.clone();
        app.ci_receive(
            request.clone(),
            Ok(Reply::OutputProgress(Progress {
                phase: Phase::Downloading,
                received: 2097152,
                total: None,
            })),
        );
        let (text, _) = frame(&mut app, 120, 12);
        assert!(text.contains("2.0 MiB received"), "{text}");
        assert!(!text.contains("100%"), "{text}");
        let v = app.ci.view.as_ref().unwrap();
        assert_eq!(
            (
                v.scroll.top,
                v.horizontal,
                v.groups.clone(),
                v.selected_group
            ),
            snapshot
        );
        assert_eq!(v.output_pages[&p.output].composed, lines);
        assert_eq!(app.ci.pending.as_ref(), Some(&request));
        app.ci_receive(request, Err("later segment failed".into()));
        assert_eq!(
            app.ci.view.as_ref().unwrap().output_pages[&p.output].composed,
            lines
        );
    }
}
#[test]
fn progress_is_nonterminal_request_owned_paint_only_and_visible_at_narrow_bottom_edge() {
    for width in [55, 120] {
        let api = step_contract::small_api();
        let (_dir, mut app, _store) = step_contract::exact_app(&api);
        step_contract::click_step(&mut app, 1, width);
        let first = app.ci_next().unwrap();
        let Read::Output(p) = first.read else {
            panic!()
        };
        app.ci_receive(first, Ok(Reply::Output(partial_page(p.output, 0, None))));
        frame(&mut app, width, 12);
        let row = app
            .ci
            .view
            .as_ref()
            .unwrap()
            .group_rows
            .iter()
            .find(|(g, _)| *g == GroupId::Step(4))
            .unwrap()
            .1;
        {
            let v = app.ci.view.as_mut().unwrap();
            v.scroll.top = row.saturating_sub(v.scroll.height - 1);
        }
        let (_, g) = frame(&mut app, width, 12);
        let top = app.ci.view.as_ref().unwrap().scroll.top;
        assert_eq!(row, top + g.ci_content.height as usize - 1);
        crate::ui::mouse(
            &mut app,
            g,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: g.ci_content.x + 1,
                row: g.ci_content.y + (row - top) as u16,
                modifiers: KeyModifiers::NONE,
            },
        );
        let request = app.ci_next().unwrap();
        frame(&mut app, width, 12);
        assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, top);
        app.ci.view.as_mut().unwrap().horizontal = 100;
        let (_, _) = frame(&mut app, width, 12);
        let view = app.ci.view.as_ref().unwrap();
        let snapshot = (
            view.scroll.top,
            view.horizontal,
            view.selected_group,
            view.groups.clone(),
            view.follow,
        );
        let revision = app.ci.revision;
        let sample = Progress {
            phase: Phase::Downloading,
            received: 2 * 1024 * 1024,
            total: Some(8 * 1024 * 1024),
        };
        for mutation in 0..11 {
            let mut wrong = request.clone();
            match mutation {
                0 => wrong.serial += 1,
                1 => wrong.context.generation += 1,
                2 => wrong.context.head = "different".into(),
                _ => {
                    if let Read::Output(ref mut p) = wrong.read {
                        match mutation {
                            3 => p.job.id += 1,
                            4 => p.job.run.attempt += 1,
                            5 => p.start += 1,
                            6 => p.expected = Some([9; 32]),
                            7 => p.end = Some(1),
                            8 => {
                                p.output = OutputId::Step {
                                    number: 4,
                                    position: 999,
                                }
                            }
                            9 => p.job.run.id += 1,
                            _ => {
                                p.output = OutputId::Step {
                                    number: 999,
                                    position: 1,
                                }
                            }
                        }
                    }
                }
            }
            app.ci_receive(wrong, Ok(Reply::OutputProgress(sample)));
            assert!(app.ci.progress.is_none());
            assert_eq!(app.ci.pending.as_ref(), Some(&request));
        }
        app.ci_receive(request.clone(), Ok(Reply::OutputProgress(sample)));
        assert_eq!(app.ci.revision, revision);
        let (shown, _) = frame(&mut app, width, 12);
        assert!(
            shown.contains("2.0/8.0 MiB") || shown.contains("2.0 MiB / 8.0 MiB"),
            "{shown}"
        );
        let v = app.ci.view.as_ref().unwrap();
        assert_eq!(
            (
                v.scroll.top,
                v.horizontal,
                v.selected_group,
                v.groups.clone(),
                v.follow
            ),
            snapshot
        );
        assert_eq!(
            v.output_pages[&p.output].first().log.lines[0],
            format!("retained {}", "x".repeat(220))
        );
        app.ci_receive(request.clone(), Err("failed read".into()));
        assert!(app.ci.pending.is_none() && app.ci.progress.is_none());
        app.ci_receive(request, Ok(Reply::OutputProgress(sample)));
        assert!(app.ci.progress.is_none());
    }
}
