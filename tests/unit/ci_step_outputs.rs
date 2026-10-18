use super::*;
use crate::github::ci_logs::{ByteRange, PAGE_BYTES, Store};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::sync::atomic::AtomicBool;

#[path = "ci_download.rs"]
mod downloads;
#[path = "ci_source_cache.rs"]
mod source_cache;
#[path = "ci_step_contract.rs"]
mod step_contract;

struct FilesApi {
    metadata: CiApi,
    archive: tempfile::NamedTempFile,
    raw: tempfile::NamedTempFile,
    changed: std::cell::Cell<bool>,
}
impl FilesApi {
    fn new() -> Self {
        let raw = tempfile::NamedTempFile::new().unwrap();
        let mut write = raw.reopen().unwrap();
        let line = "2026-10-18T00:00:00.0000000Z sample ü\toutput\n";
        let block = line.repeat(8192);
        for _ in 0..220 {
            write.write_all(block.as_bytes()).unwrap();
        }
        assert!(write.metadata().unwrap().len() > 64 * 1024 * 1024);
        let mut value = Self {
            metadata: CiApi::default(),
            archive: tempfile::NamedTempFile::new().unwrap(),
            raw,
            changed: Default::default(),
        };
        value.archive_with("job/4_tests.txt");
        value
    }
    fn archive_with(&mut self, name: &str) {
        self.archive = tempfile::NamedTempFile::new().unwrap();
        let mut writer = zip::ZipWriter::new(self.archive.reopen().unwrap());
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::copy(&mut self.raw.reopen().unwrap(), &mut writer).unwrap();
        writer.finish().unwrap();
    }
}
impl Api for &FilesApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        (&self.metadata).request(endpoint, payload)
    }
    fn download(&self, endpoint: &str, mut file: std::fs::File, limit: usize) -> Result<()> {
        ensure!(
            endpoint == "repos/example/demo/actions/runs/100/attempts/2/logs",
            "Selective endpoint unavailable (404)"
        );
        ensure!(self.archive.as_file().metadata()?.len() <= limit as u64);
        std::io::copy(&mut self.archive.reopen()?, &mut file)?;
        Ok(())
    }
    fn range(&self, endpoint: &str, start: u64, length: usize) -> Result<ByteRange> {
        ensure!(endpoint == "repos/example/demo/actions/jobs/501/logs");
        let mut file = self.raw.reopen()?;
        let total = file.metadata()?.len();
        if start >= total {
            return Err(crate::github::ci_logs::RangeUnsatisfiable.into());
        }
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.take(length as u64).read_to_end(&mut bytes)?;
        Ok(ByteRange {
            bytes,
            start,
            total,
            etag: if self.changed.get() {
                "\"changed\""
            } else {
                "\"fixture\""
            }
            .into(),
        })
    }
}
fn output(output: OutputId, start: u64) -> OutputRequest {
    OutputRequest {
        job: JobKey {
            run: RunKey {
                id: 100,
                attempt: 2,
            },
            id: 501,
        },
        output,
        start,
        expected: None,
        end: None,
        refresh: false,
    }
}
#[test]
fn cold_replay_reaches_aligned_cursor_and_reproves_empty_eof_through_control_suffix() {
    for terminal in [false, true] {
        let api = FilesApi {
            metadata: CiApi::default(),
            archive: tempfile::NamedTempFile::new().unwrap(),
            raw: tempfile::NamedTempFile::new().unwrap(),
            changed: Default::default(),
        };
        let start = 3 * 1024 * 1024;
        let mut write = api.raw.reopen().unwrap();
        write
            .write_all("visible\n".repeat(start / 8).as_bytes())
            .unwrap();
        if terminal {
            write.write_all(b"\x1b]52;c;").unwrap();
            write.write_all(&vec![b'x'; PAGE_BYTES]).unwrap();
            write.write_all(b"\x07").unwrap();
        } else {
            write.write_all(b"AFTER ALIGNED CURSOR\n").unwrap();
        }
        let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
        let cancel = AtomicBool::new(false);
        let first = remote
            .ci_output(
                output(OutputId::Job, 0),
                HEAD,
                &mut Store::default(),
                &cancel,
            )
            .unwrap();
        let request = OutputRequest {
            start: start as u64,
            expected: Some(first.token),
            end: terminal.then_some(start as u64),
            ..output(OutputId::Job, 0)
        };
        for _ in 0..2 {
            let restored = remote
                .ci_output(request, HEAD, &mut Store::default(), &cancel)
                .unwrap();
            assert_eq!(restored.start, start as u64);
            assert_eq!(restored.token, first.token);
            assert!(restored.next.is_none());
            if terminal {
                assert!(restored.log.lines.is_empty());
            } else {
                assert_eq!(restored.log.lines, ["AFTER ALIGNED CURSOR"]);
            }
        }
    }
}
#[test]
fn ci_real_archive_large_member_and_plaintext_windows_are_bounded_and_versioned() {
    let mut api = FilesApi::new();
    let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
    let cancel = AtomicBool::new(false);
    let mut store = Store::default();
    let step = OutputId::Step {
        number: 4,
        position: 1,
    };
    let first = remote
        .ci_output(output(step, 0), HEAD, &mut store, &cancel)
        .unwrap();
    assert!(first.total > 64 * 1024 * 1024 && first.next.is_some());
    assert!(first.log.lines.len() <= LOG_LINES && first.log.elapsed[0] == Some(0));
    assert!(first.log.lines[0].contains("ü    output"));
    let second = remote
        .ci_output(output(step, first.next.unwrap()), HEAD, &mut store, &cancel)
        .unwrap();
    assert_eq!(second.log.elapsed[0], Some(0));
    assert!(second.start > 0);
    assert!(
        remote
            .ci_output(
                output(
                    OutputId::Step {
                        number: 4,
                        position: 0
                    },
                    0
                ),
                HEAD,
                &mut store,
                &cancel
            )
            .is_err()
    );
    let one = remote
        .ci_output(output(OutputId::Job, 0), HEAD, &mut store, &cancel)
        .unwrap();
    assert!(one.total <= PAGE_BYTES as u64 + PAGE_BYTES as u64);
    api.changed.set(true);
    let restarted = remote
        .ci_output(
            OutputRequest {
                expected: Some(one.token),
                ..output(OutputId::Job, one.next.unwrap())
            },
            HEAD,
            &mut store,
            &cancel,
        )
        .unwrap();
    assert_eq!(restarted.start, 0);
    assert_ne!(restarted.token, one.token);
    let two = remote
        .ci_output(
            OutputRequest {
                expected: Some(restarted.token),
                ..output(OutputId::Job, restarted.next.unwrap())
            },
            HEAD,
            &mut store,
            &cancel,
        )
        .unwrap();
    assert!(two.start > 0 && two.log.lines[0].contains("sample"));
    assert_eq!(two.token, restarted.token);
    api.changed.set(false);
    let old_again = remote
        .ci_output(
            OutputRequest {
                expected: Some(two.token),
                ..output(OutputId::Job, two.next.unwrap())
            },
            HEAD,
            &mut store,
            &cancel,
        )
        .unwrap();
    assert_eq!(old_again.start, 0);
    assert_eq!(old_again.token, one.token);
    api.raw
        .reopen()
        .unwrap()
        .set_len((PAGE_BYTES / 2) as u64)
        .unwrap();
    let shorter = remote
        .ci_output(
            OutputRequest {
                expected: Some(old_again.token),
                ..output(OutputId::Job, old_again.next.unwrap())
            },
            HEAD,
            &mut store,
            &cancel,
        )
        .unwrap();
    assert_eq!(shorter.start, 0);
    assert!(shorter.next.is_none());
    assert_ne!(shorter.token, old_again.token);
    let mut a = api.metadata.job();
    a["name"] = json!("a:b");
    let mut b = a.clone();
    b["id"] = json!(502);
    b["name"] = json!("a_b");
    api.metadata.jobs = Some(vec![a, b]);
    let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
    assert!(
        remote
            .ci_output(output(step, 0), HEAD, &mut Store::default(), &cancel)
            .is_err(),
        "ambiguous archive metadata cannot authorize any broader output"
    );
}
#[test]
fn ci_missing_archive_step_remains_unavailable_until_explicit_source_refresh() {
    let mut api = FilesApi::new();
    api.archive_with("job/system.txt");
    let cancel = AtomicBool::new(false);
    let mut store = Store::default();
    let target = output(
        OutputId::Step {
            number: 4,
            position: 1,
        },
        0,
    );
    let page = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_output(target, HEAD, &mut store, &cancel)
        .unwrap_err();
    assert!(page.to_string().contains("No unique output for this step"));
    api.archive_with("job/4_tests.txt");
    let stable = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_output(target, HEAD, &mut store, &cancel)
        .unwrap_err();
    assert!(
        stable
            .to_string()
            .contains("No unique output for this step")
    );
    let recovered = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_output(
            OutputRequest {
                refresh: true,
                ..target
            },
            HEAD,
            &mut store,
            &cancel,
        )
        .unwrap();
    assert_eq!(recovered.output, target.output);
    assert!(recovered.log.lines[0].contains("sample"));
}
#[test]
fn ci_step_headers_load_lazily_and_collapsing_rejects_late_delivery() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    settle(&mut app); // Only the small exact check report, not console output.
    assert!(app.ci_next().is_none());
    let (text, g) = frame(&mut app, 120, 36);
    assert!(text.contains("Set up job") && text.contains("Checkout") && text.contains("click"));
    let draft = serde_json::to_value(&app.draft).unwrap();
    let row = app
        .ci
        .view
        .as_ref()
        .unwrap()
        .group_rows
        .iter()
        .find(|(id, _)| *id == GroupId::Step(1))
        .unwrap()
        .1;
    crate::ui::mouse(
        &mut app,
        g,
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: g.ci_content.x + 1,
            row: g.ci_content.y + row as u16,
            modifiers: KeyModifiers::NONE,
        },
    );
    let request = app.ci_next().unwrap();
    assert!(matches!(request.read, Read::Output(_)));
    assert!(frame(&mut app, 120, 36).0.contains("Locating log output"));
    press(&mut app, KeyCode::Char(' '));
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    assert!(app.ci.view.as_ref().unwrap().output_pages.is_empty());
    press(&mut app, KeyCode::Char(' '));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Err("Denied".into()));
    let text = frame(&mut app, 120, 36).0;
    assert!(text.contains("Unavailable: Denied") && !text.contains("Locating log output"));
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
}
#[test]
fn ci_width_tree_attempts_and_small_geometry_preserve_identity() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let run = app.ci.view.as_ref().unwrap().run;
    let width = app.prefs.sidebar_width;
    press(&mut app, KeyCode::Char(']'));
    assert_eq!(app.prefs.sidebar_width, width + 4);
    assert_eq!(app.ci.view.as_ref().unwrap().run, run);
    let mut summary = app.ci_summary().unwrap().clone();
    let template = summary.runs[0].clone();
    summary.runs = (0..40)
        .map(|i| {
            let mut r = template.clone();
            r.key.id = 100 + i;
            r.number = 100 + i;
            r.name = "A very long identical workflow name that must not hide identity".into();
            r
        })
        .collect();
    replace_summary(&mut app, summary);
    app.ci.select_run(RunKey {
        id: 139,
        attempt: 2,
    });
    press(&mut app, KeyCode::Char('w'));
    app.local.enabled = true;
    let mut terminal = Terminal::new(TestBackend::new(55, 12)).unwrap();
    let mut g = crate::ui::Geometry::default();
    terminal.draw(|f| g = crate::ui::draw(f, &mut app)).unwrap();
    let picker_text = (g.ci_tree.y..g.ci_tree.bottom())
        .flat_map(|y| (g.ci_tree.x..g.ci_tree.right()).map(move |x| (x, y)))
        .map(|p| terminal.backend().buffer()[p].symbol())
        .collect::<String>();
    assert!(g.ci_tree.height >= 1 && picker_text.contains("139"));
    assert!(
        g.ci_content.width > 0,
        "the tree never replaces the reading pane"
    );
    let before_top = app.ci.view.as_ref().unwrap().tree_scroll.top;
    let top_id = app.ci.tree.rows[before_top].target;
    let mut reordered = app.ci_summary().unwrap().clone();
    for i in 0..5 {
        reordered.runs.swap(i, 35 + i);
    }
    replace_summary(&mut app, reordered);
    frame(&mut app, 55, 12);
    assert_eq!(app.ci.tree.selected, TreeTarget::Run(139));
    assert_eq!(
        app.ci.tree.rows[app.ci.view.as_ref().unwrap().tree_scroll.top].target,
        top_id
    );
    let old = app.ci.view.as_ref().unwrap().run;
    press(&mut app, KeyCode::Esc);
    assert!(app.ci.view.is_none());
    app.open_ci(None).unwrap();
    assert_eq!(app.ci.view.as_ref().unwrap().run, old);
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app, 55, 12);
    app.ci_tree_activate(TreeTarget::Run(138));
    assert_eq!(app.ci.view.as_ref().unwrap().run.unwrap().id, 138);
}

#[test]
fn ci_loading_placeholders_follow_actual_acquisition_and_diff_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    let mut pr = demo::pull_request();
    pr.discussion.clear();
    pr.discussion_state = DiscussionState::Loading;
    app.receive(0, Ok(Response::Header(pr)));
    assert!(app.diff_pending && app.busy);
    let labels = app
        .sidebar_entries
        .iter()
        .map(|e| e.label())
        .collect::<Vec<_>>();
    assert!(
        labels
            .iter()
            .any(|s| s.contains("CI") && s.contains("loading"))
    );
    assert!(
        labels
            .iter()
            .any(|s| s.contains("Activity") && s.contains("loading"))
    );
    app.receive(0, Err("Diff denied".into()));
    assert!(app.diff_pending && !app.busy);
    assert_eq!(
        app.pr.as_ref().unwrap().discussion_state,
        DiscussionState::Partial
    );
    assert!(
        !app.sidebar_entries
            .iter()
            .any(|e| e.label().contains("Activity · loading"))
    );
}
#[test]
fn ci_loading_tree_stays_beside_content_and_selects_qualified_first_run() {
    let (_dir, mut app) = fixture();
    app.pr.as_mut().unwrap().ci = None;
    app.open_ci(None).unwrap();
    assert!(app.ci.view.as_ref().unwrap().run.is_none());
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app, 55, 12);
    let request = app.ci_next().unwrap();
    assert_eq!(request.read, Read::Summary);
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    frame(&mut app, 55, 12);
    let view = app.ci.view.as_ref().unwrap();
    assert!(view.tree_focus && view.run.is_some());
    assert_eq!(app.ci.tree.selected, TreeTarget::Run(100));
    assert!(
        app.ci
            .tree
            .rows
            .iter()
            .any(|r| r.target == Some(TreeTarget::Run(99)))
    );
}
#[test]
fn ci_continuous_output_prefetch_is_bounded_and_backscroll_failure_retains_history() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Tab);
    open_output(&mut app, STEP);
    let first = app.ci_next().unwrap();
    let page = |start, next| OutputPage {
        output: STEP,
        token: [7; 32],
        log: Log::parse(
            (0..60)
                .map(|i| format!("segment {start} unique line {i}\n"))
                .collect::<String>()
                .as_bytes(),
        ),
        start,
        next,
        total: 5000,
        source: "fixture".into(),
    };
    app.ci_receive(first, Ok(Reply::Output(page(0, Some(1000)))));
    frame(&mut app, 120, 12);
    for start in [1000, 2000, 3000, 4000] {
        let next = app.ci_next().expect("one adjacent prefetch");
        assert!(matches!(next.read,Read::Output(o) if o.start==start));
        assert!(app.ci_next().is_none(), "single in-flight read");
        app.ci_receive(
            next,
            Ok(Reply::Output(page(
                start,
                (start < 4000).then_some(start + 1000),
            ))),
        );
        let view = app.ci.view.as_ref().unwrap();
        assert!(view.output_pages[&STEP].prefetched.is_some());
        assert!(view.output_pages[&STEP].pages.len() <= 3);
        let (_, tail) = view.output_ranges[&STEP];
        let top = view.scroll.top;
        app.ci
            .scroll(tail.saturating_sub(2) as isize - top as isize);
        assert!(app.ci_next().is_none(), "promotion waits for a draw");
        frame(&mut app, 120, 12);
    }
    let view = app.ci.view.as_ref().unwrap();
    assert_eq!(view.output_pages[&STEP].before, vec![0, 1000]);
    let (head, _) = view.output_ranges[&STEP];
    let top = view.scroll.top;
    app.ci.scroll(head as isize - top as isize);
    let prev = app.ci_next().unwrap();
    assert!(matches!(prev.read,Read::Output(o) if o.start==1000));
    app.ci_receive(prev, Err("temporary failure".into()));
    assert_eq!(
        app.ci.view.as_ref().unwrap().output_pages[&STEP].before,
        vec![0, 1000]
    );
    press(&mut app, KeyCode::Char('r'));
    let retry = app.ci_next().unwrap();
    assert!(matches!(retry.read,Read::Output(o) if o.start==1000));
    app.ci_receive(retry, Ok(Reply::Output(page(1000, Some(2000)))));
    assert!(app.ci_next().is_none());
    frame(&mut app, 120, 12);
    let buffer = &app.ci.view.as_ref().unwrap().output_pages[&STEP];
    assert_eq!(buffer.first().start, 1000);
    assert_eq!(buffer.before, vec![0]);
    let (head, _) = app.ci.view.as_ref().unwrap().output_ranges[&STEP];
    let top = app.ci.view.as_ref().unwrap().scroll.top;
    app.ci.scroll(head as isize - top as isize);
    let earlier = app.ci_next().unwrap();
    assert!(matches!(earlier.read, Read::Output(o) if o.start == 0));
    app.ci_receive(earlier, Err("historical zero-offset read failed".into()));
    press(&mut app, KeyCode::Char('r'));
    let retry = app.ci_next().unwrap();
    assert!(matches!(retry.read, Read::Output(o)
        if o.start == 0 && o.expected == Some([7;32]) && o.end == Some(1000) && !o.refresh));
}

#[test]
fn ci_late_prefetch_does_not_replace_or_reveal_independently_scrolled_content() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    let step = OutputId::Step {
        number: 1,
        position: 0,
    };
    open_output(&mut app, step);
    let request = app.ci_next().unwrap();
    let page = |start| OutputPage {
        output: step,
        token: [3; 32],
        log: Log::parse("line\n".repeat(100).as_bytes()),
        start,
        next: Some(start + 1000),
        total: 10000,
        source: "fixture".into(),
    };
    app.ci_receive(request, Ok(Reply::Output(page(0))));
    frame(&mut app, 120, 12);
    let request = app.ci_next().unwrap();
    let b = app
        .ci
        .view
        .as_ref()
        .unwrap()
        .group_rows
        .iter()
        .find(|(id, _)| *id == GroupId::Step(2))
        .unwrap()
        .1;
    let top = app.ci.view.as_ref().unwrap().scroll.top;
    app.ci.scroll(b as isize - top as isize);
    frame(&mut app, 120, 12);
    app.ci_receive(request, Ok(Reply::Output(page(1000))));
    assert!(app.ci.view.as_ref().unwrap().reveal_output.is_none());
    frame(&mut app, 120, 12);
    let top = app.ci.view.as_ref().unwrap().scroll.top;
    let b = app
        .ci
        .view
        .as_ref()
        .unwrap()
        .group_rows
        .iter()
        .find(|(id, _)| *id == GroupId::Step(2))
        .unwrap()
        .1;
    assert_eq!(top, b);
    // A prefetched segment is not automatically appended merely because it
    // arrived; selection and the independently scrolled position are untouched.
    assert_eq!(
        app.ci.view.as_ref().unwrap().output_pages[&step]
            .pages
            .len(),
        1
    );
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, top);
}
