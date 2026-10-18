use super::*;
use crate::github::ci_logs::{ByteRange, PAGE_BYTES, Store};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::sync::atomic::AtomicBool;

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
    assert!(
        remote
            .ci_output(
                output(OutputId::Job, one.next.unwrap()),
                HEAD,
                &mut store,
                &cancel
            )
            .is_err()
    );
    api.changed.set(false);
    let two = remote
        .ci_output(
            output(OutputId::Job, one.next.unwrap()),
            HEAD,
            &mut store,
            &cancel,
        )
        .unwrap();
    assert!(two.start > 0 && two.log.lines[0].contains("sample"));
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
            .is_err()
    );
}
#[test]
fn ci_missing_archive_step_can_be_retried_without_wrong_whole_job_attribution() {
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
    assert!(
        GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(target, HEAD, &mut store, &cancel)
            .is_err()
    );
    api.archive_with("job/4_tests.txt");
    assert!(
        GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(target, HEAD, &mut store, &cancel)
            .is_ok()
    );
}
#[test]
fn ci_step_headers_load_lazily_and_collapsing_rejects_late_delivery() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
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
    assert!(frame(&mut app, 120, 36).0.contains("Loading output"));
    press(&mut app, KeyCode::Char(' '));
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    assert!(app.ci.view.as_ref().unwrap().output_pages.is_empty());
    press(&mut app, KeyCode::Char(' '));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Err("Denied".into()));
    let text = frame(&mut app, 120, 36).0;
    assert!(text.contains("Unavailable: Denied") && !text.contains("Loading output"));
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
}
#[test]
fn ci_width_picker_attempts_and_small_geometry_preserve_identity() {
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
    let picker_text = (g.ci_picker.y..g.ci_picker.bottom())
        .flat_map(|y| (g.ci_picker.x..g.ci_picker.right()).map(move |x| (x, y)))
        .map(|p| terminal.backend().buffer()[p].symbol())
        .collect::<String>();
    assert!(g.ci_picker.height >= 1 && picker_text.contains("139"));
    let before_top = app
        .ci
        .view
        .as_ref()
        .unwrap()
        .run_picker
        .as_ref()
        .unwrap()
        .scroll
        .top;
    let top_id = app.ci_summary().unwrap().runs[before_top].key.id;
    let mut reordered = app.ci_summary().unwrap().clone();
    for i in 0..5 {
        reordered.runs.swap(i, 35 + i);
    }
    replace_summary(&mut app, reordered);
    frame(&mut app, 55, 12);
    let picker = app.ci.view.as_ref().unwrap().run_picker.as_ref().unwrap();
    assert_eq!(picker.selected, Some(139));
    assert_eq!(
        app.ci_summary().unwrap().runs[picker.scroll.top].key.id,
        top_id
    );
    let old = app.ci.view.as_ref().unwrap().run;
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.ci.view.as_ref().unwrap().run, old);
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app, 55, 12);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter);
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
fn ci_loading_run_picker_stays_open_until_explicit_commit() {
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
    assert!(view.run_picker.is_some() && view.run.is_none());
    assert!(view.run_picker.as_ref().unwrap().selected.is_some());
    press(&mut app, KeyCode::Enter);
    assert!(app.ci.view.as_ref().unwrap().run.is_some());
    assert!(app.ci.view.as_ref().unwrap().run_picker.is_none());
}
#[test]
fn ci_page_history_commits_only_after_success_and_repeated_pending_keys_are_inert() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, OutputId::Job);
    let first = app.ci_next().unwrap();
    let page = |start, next| OutputPage {
        log: Log::parse(b"first\nsecond\n"),
        start,
        next,
        total: 300,
        source: "fixture".into(),
    };
    app.ci_receive(first, Ok(Reply::Output(page(0, Some(100)))));
    press(&mut app, KeyCode::Char('.'));
    let next = app.ci_next().unwrap();
    press(&mut app, KeyCode::Char('.'));
    assert!(app.ci.next.is_none());
    app.ci_receive(next, Ok(Reply::Output(page(100, Some(200)))));
    press(&mut app, KeyCode::Char(','));
    let prev = app.ci_next().unwrap();
    app.ci_receive(prev, Err("temporary failure".into()));
    assert_eq!(
        app.ci.view.as_ref().unwrap().page_history[&OutputId::Job],
        vec![0]
    );
    press(&mut app, KeyCode::Char(','));
    let prev = app.ci_next().unwrap();
    app.ci_receive(prev, Ok(Reply::Output(page(0, Some(100)))));
    assert!(app.ci.view.as_ref().unwrap().page_history[&OutputId::Job].is_empty());
}

#[test]
fn ci_late_window_keeps_independently_scrolled_step_while_explicit_advance_reveals_start() {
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
        log: Log::parse("line\n".repeat(100).as_bytes()),
        start,
        next: Some(start + 1000),
        total: 10000,
        source: "fixture".into(),
    };
    app.ci_receive(request, Ok(Reply::Output(page(0))));
    frame(&mut app, 120, 12);
    press(&mut app, KeyCode::Char('.'));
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
    press(&mut app, KeyCode::Char('.'));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Output(page(2000))));
    frame(&mut app, 120, 12);
    let view = app.ci.view.as_ref().unwrap();
    assert_eq!(
        view.scroll.top,
        view.group_rows
            .iter()
            .find(|(id, _)| *id == GroupId::Step(1))
            .unwrap()
            .1
    );
    assert!(view.scroll.top < top);
}
