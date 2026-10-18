use super::*;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

pub(super) fn small_api() -> FilesApi {
    let mut api = FilesApi {
        metadata: CiApi::default(),
        archive: tempfile::NamedTempFile::new().unwrap(),
        raw: tempfile::NamedTempFile::new().unwrap(),
        changed: Default::default(),
    };
    api.raw
        .reopen()
        .unwrap()
        .write_all(b"exact recovered step bytes\n")
        .unwrap();
    api.archive_with("0_job.txt");
    api
}

pub(super) fn exact_app(api: impl Api) -> (tempfile::TempDir, App, Store) {
    let remote = GitHub::with_api("example/demo".parse().unwrap(), api);
    let detail = remote.ci_detail(output(STEP, 0).job.run, HEAD).unwrap();
    let (dir, mut app) = fixture();
    app.ci = State::default();
    app.open_ci_entry(detail.run.clone(), Some(detail.jobs[0].key));
    for _ in 0..8 {
        let Some(request) = app.ci_next() else { break };
        let reply = match request.read {
            Read::Detail(run) => Reply::Detail(remote.ci_detail(run, HEAD).unwrap()),
            Read::Summary => Reply::Summary(remote.ci_summary(HEAD)),
            Read::Report(key) => Reply::Report(remote.ci_report(key, HEAD).unwrap()),
            other => panic!("metadata must not fetch console output: {other:?}"),
        };
        app.ci_receive(request, Ok(reply));
    }
    assert!(app.ci_next().is_none());
    let mut store = Store::default();
    store.prepare(&app.ci_context().unwrap(), detail.run.key);
    store.remember_detail(detail);
    (dir, app, store)
}

pub(super) fn click_step(app: &mut App, number: u64, width: u16) {
    let (_, geometry) = frame(app, width, 36);
    let view = app.ci.view.as_ref().unwrap();
    let row = view
        .group_rows
        .iter()
        .find(|(g, _)| *g == GroupId::Step(number))
        .unwrap()
        .1;
    assert!(view.scroll.contains(row));
    let screen_row = geometry.ci_content.y + (row - view.scroll.top) as u16;
    crate::ui::mouse(
        app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: geometry.ci_content.x + 1,
            row: screen_row,
            modifiers: KeyModifiers::NONE,
        },
    );
}

#[test]
fn missing_step_clicks_stay_local_and_clickable_retry_refreshes_only_the_selected_step() {
    for width in [55, 180] {
        let mut api = small_api();
        let (_dir, mut app, mut store) = exact_app(&api);
        let mut last = None;
        for number in [1, 4] {
            click_step(&mut app, number, width);
            let before = app.ci.view.as_ref().unwrap().scroll.top;
            let request = app.ci_next().unwrap();
            let Read::Output(wanted) = request.read else {
                panic!("step read")
            };
            assert_eq!(wanted.output.group(), GroupId::Step(number));
            let error = GitHub::with_api("example/demo".parse().unwrap(), &api)
                .ci_output(wanted, HEAD, &mut store, &AtomicBool::new(false))
                .unwrap_err();
            assert!(error.to_string().contains("No unique output for this step"));
            app.ci_receive(request, Err(error.to_string()));
            let (text, _) = frame(&mut app, width, 36);
            let view = app.ci.view.as_ref().unwrap();
            assert!(text.contains("Unavailable"), "{text}");
            assert!(!text.contains("all steps") && !text.contains("Job log"));
            assert_eq!(view.selected_group, Some(wanted.output.group()));
            assert_eq!(view.groups.get(&wanted.output.group()), Some(&true));
            assert_eq!(view.scroll.top, before);
            assert!(view.output_pages.is_empty() && !view.tree_focus);
            assert!(!view.group_rows.iter().any(|(g, _)| *g == GroupId::Output));
            for _ in 0..3 {
                frame(&mut app, width, 36);
                assert!(
                    app.ci_next().is_none(),
                    "unavailable steps do not auto-retry"
                );
            }
            last = Some(wanted);
        }
        let later = last.unwrap();
        assert_eq!(app.ci.view.as_ref().unwrap().output_failed.len(), 2);
        press(&mut app, KeyCode::Char(' '));
        assert!(!app.ci.view.as_ref().unwrap().groups[&later.output.group()]);
        assert_eq!(app.ci.view.as_ref().unwrap().output_failed.len(), 2);
        api.archive_with("job/4_tests.txt");
        let (_, geometry) = frame(&mut app, width, 36);
        let hit = geometry
            .shortcuts
            .iter()
            .flatten()
            .find(|h| h.key.code == KeyCode::Char('r'))
            .expect("selected step retry control")
            .area;
        crate::ui::mouse(
            &mut app,
            geometry,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: hit.x,
                row: hit.y,
                modifiers: KeyModifiers::NONE,
            },
        );
        let retry = app.ci_next().unwrap();
        let Read::Output(fresh) = retry.read else {
            panic!("exact output retry")
        };
        assert_eq!(fresh.output, later.output);
        assert!(fresh.refresh && fresh.start == 0 && fresh.expected.is_none());
        assert!(app.ci.view.as_ref().unwrap().groups[&later.output.group()]);
        assert!(app.ci.view.as_ref().unwrap().groups[&GroupId::Step(1)]);
        let page = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(fresh, HEAD, &mut store, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(page.output, later.output);
        app.ci_receive(retry, Ok(Reply::Output(page)));
        let (text, _) = frame(&mut app, width, 36);
        assert!(text.contains("exact"), "{text}");
        let view = app.ci.view.as_ref().unwrap();
        assert_eq!(
            view.output_pages[&later.output].first().log.lines,
            ["exact recovered step bytes"]
        );
        assert_eq!(view.selected_group, Some(GroupId::Step(4)));
        assert_eq!(
            view.output_failed.len(),
            1,
            "earlier failed step retains its own error"
        );
        assert!(!view.output_pages.contains_key(&OutputId::Job));
    }
}

#[test]
fn broader_reply_is_retryable_without_retargeting_and_unavailable_end_never_follows_another_step() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    settle(&mut app);
    let other = OutputId::Step {
        number: 1,
        position: 0,
    };
    open_output(&mut app, other);
    settle(&mut app);
    click_step(&mut app, 4, 180);
    let original = app.ci_next().unwrap();
    let mut broad = demo::ci_reply(&original).unwrap();
    let Reply::Output(page) = &mut broad else {
        panic!("output")
    };
    page.output = OutputId::Job;
    app.ci_receive(original, Ok(broad));
    let (text, _) = frame(&mut app, 180, 36);
    assert!(text.contains("Mismatched log response"));
    let view = app.ci.view.as_ref().unwrap();
    assert_eq!(view.selected_group, Some(STEP.group()));
    assert_eq!(view.output_failed.get(&STEP), Some(&0));
    assert!(view.output_pages.contains_key(&other));
    assert!(!view.output_pages.contains_key(&OutputId::Job));
    let groups = view.groups.clone();
    press(&mut app, KeyCode::End);
    assert_eq!(app.ci.view.as_ref().unwrap().follow_output, None);
    assert_eq!(
        app.ci.view.as_ref().unwrap().selected_group,
        Some(STEP.group())
    );
    assert_eq!(app.ci.view.as_ref().unwrap().groups, groups);
    press(&mut app, KeyCode::Char('r'));
    let retry = app.ci_next().unwrap();
    assert!(matches!(retry.read, Read::Output(r) if r.output == STEP && r.refresh));
    app.ci.toggle_group(STEP.group());
    app.ci_receive(retry.clone(), demo::ci_reply(&retry));
    assert!(!app.ci.view.as_ref().unwrap().groups[&STEP.group()]);
    assert!(
        !app.ci
            .view
            .as_ref()
            .unwrap()
            .output_pages
            .contains_key(&STEP)
    );
    for key in ['z', 'Z'] {
        press(&mut app, KeyCode::Char(key));
        frame(&mut app, 180, 36);
        assert!(
            app.ci_next().is_none(),
            "fold actions never retry unavailable steps"
        );
    }
}

#[test]
fn invalid_refresh_tuples_cannot_discard_a_warm_exact_source() {
    let mut api = small_api();
    api.archive_with("job/4_tests.txt");
    let mut store = Store::default();
    let wanted = output(
        OutputId::Step {
            number: 4,
            position: 1,
        },
        0,
    );
    let cancel = AtomicBool::new(false);
    let page = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_output(wanted, HEAD, &mut store, &cancel)
        .unwrap();
    api.archive.as_file().set_len(0).unwrap();
    api.metadata.denied = true;
    for invalid in [
        OutputRequest {
            start: 1,
            refresh: true,
            ..wanted
        },
        OutputRequest {
            expected: Some(page.token),
            refresh: true,
            ..wanted
        },
        OutputRequest {
            end: Some(20),
            refresh: true,
            ..wanted
        },
    ] {
        let error = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(invalid, HEAD, &mut store, &cancel)
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Source refresh requires an initial read")
        );
        let retained = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(wanted, HEAD, &mut store, &cancel)
            .unwrap();
        assert_eq!(retained.token, page.token);
        assert_eq!(retained.log, page.log);
    }
}
