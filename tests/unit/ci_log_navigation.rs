use super::*;
use std::collections::BTreeMap;

const GROUPED: &str = "\u{feff}2026-10-18T02:01:43.3560817Z ##[group]same\n\
2026-10-18T02:01:43.3588950Z one\n\
2026-10-18T02:01:43.3589890Z ##[group]same\n\
2026-10-18T02:01:43.3590600Z \x1b[31m\ttwo\x1b[0m\n\
2026-10-18T02:01:43.3591330Z ##[endgroup]\n\
2026-10-18T02:01:44Z ##[endgroup]\n\
2026-10-18T02:01:42Z backward\n\
not-a-timestamp text\n\
##[endgroup]\n\
##[group]incomplete\n\
tail\n";

#[test]
fn ci_log_groups_keep_raw_identity_and_elapsed_origin_before_folding() {
    let log = Log::parse(GROUPED.as_bytes());
    assert_eq!(
        &log.elapsed[..5],
        &[Some(0), Some(2813), Some(2907), Some(2978), Some(3051)]
    );
    assert_eq!(elapsed_label(log.elapsed[6].unwrap()), "[-1.356081]");
    assert_eq!(elapsed_label(log.elapsed[0].unwrap()), "[0.000000]");
    assert_eq!(log.lines[3], "    two");
    assert_eq!(log.lines[7], "not-a-timestamp text");
    assert_eq!(log.groups.len(), 3);
    assert_eq!(log.groups[0].id, GroupId::Line(0));
    assert_eq!(log.groups[1].id, GroupId::Line(2));
    assert_eq!(log.groups[1].depth, 1);
    assert!(!log.groups[2].complete);
    assert_eq!(log.visible(&BTreeMap::new(), false), [0, 6, 7, 8, 9]);
    let mut expanded = BTreeMap::new();
    expanded.insert(GroupId::Line(0), true);
    assert_eq!(log.visible(&expanded, false), [0, 1, 2, 6, 7, 8, 9]);
    expanded.insert(GroupId::Line(2), true);
    assert!(log.visible(&expanded, false).contains(&3));
    assert!(!log.visible(&expanded, true).contains(&4));
    assert_eq!(log.elapsed[3], Some(2978));
    let empty = Log::parse(b"::group::empty\n::endgroup::\n");
    assert_eq!(empty.visible(&BTreeMap::new(), false), [0]);
    assert!(empty.groups[0].complete);
    let offsets = Log::parse(b"2026-10-18T02:00:00.0000007Z first\n2026-10-17T19:00:00.0000017-07:00 second\n2026-10-18T02:00:00.0000006Z fractional regression\nbad prefix\n");
    assert_eq!(offsets.elapsed, [Some(0), Some(1), Some(0), None]);
    assert_eq!(offsets.lines[3], "bad prefix");
    let clipped = Log::parse(format!("##[group]open\n{}", "x\n".repeat(LOG_LINES)).as_bytes());
    assert!(clipped.truncated && !clipped.groups[0].complete);
    assert_eq!(clipped.groups[0].end, LOG_LINES);
    let deep = Log::parse(format!("{}body\n", "##[group]nested\n".repeat(10_000)).as_bytes());
    assert_eq!(deep.groups.len(), 256);
    assert_eq!(deep.visible(&BTreeMap::new(), false), [0]);
}

fn grouped_app() -> (tempfile::TempDir, App) {
    let (dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    app.ci_receive(
        request,
        Ok(Reply::Output(OutputPage {
            output: STEP,
            token: [2; 32],
            log: Log::parse(GROUPED.as_bytes()),
            start: 0,
            next: None,
            total: GROUPED.len() as u64,
            source: "fixture".into(),
        })),
    );
    frame(&mut app, 120, 36);
    app.ci.toggle_group(STEP.group());
    (dir, app)
}

#[test]
fn ci_completed_groups_fold_keyboard_mouse_and_timestamp_badges_share_projection() {
    let (_dir, mut app) = grouped_app();
    let draft = serde_json::to_value(&app.draft).unwrap();
    let (text, _) = frame(&mut app, 120, 36);
    assert!(text.contains("Run checks"));
    assert!(!text.contains("backward"));
    assert!(!app.ci.view.as_ref().unwrap().follow);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char(' '));
    let (text, _) = frame(&mut app, 120, 36);
    assert!(text.contains("[0.000000]") && text.contains("same"));
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Enter);
    let (_, geometry) = frame(&mut app, 120, 36);
    assert_eq!(
        app.ci.view.as_ref().unwrap().groups.get(&STEP.line(0)),
        Some(&true)
    );
    let view = app.ci.view.as_ref().unwrap();
    let row = view
        .group_rows
        .iter()
        .find(|(id, _)| *id == STEP.line(2))
        .unwrap()
        .1;
    crate::ui::mouse(
        &mut app,
        geometry,
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: geometry.ci_content.x + 3,
            row: geometry.ci_content.y + row as u16,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(
        app.ci.view.as_ref().unwrap().groups.get(&STEP.line(2)),
        Some(&true)
    );
    let state = app.ci.view.as_ref().unwrap().groups.clone();
    for theme in ["github-light", "github-dark-default"] {
        app.set_theme(theme).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        terminal
            .draw(|f| {
                crate::ui::draw(f, &mut app);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert!(buffer.content.iter().any(|c| c.symbol() == "[" && c.bg == crate::theme::rgb(app.theme().active_panel())));
        frame(&mut app, 55, 12);
        assert_eq!(app.ci.view.as_ref().unwrap().groups, state);
    }
    app.ci.next = app.ci.view.as_ref().unwrap().run.map(Read::Detail);
    settle(&mut app);
    assert_eq!(app.ci.view.as_ref().unwrap().groups, state);
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
    press(&mut app, KeyCode::Char('z'));
    frame(&mut app, 120, 36);
    assert_eq!(app.ci.view.as_ref().unwrap().group_rows.len(), 5);
    press(&mut app, KeyCode::Char('Z'));
    assert!(frame(&mut app, 120, 60).0.contains("[0.002978]"));
    press(&mut app, KeyCode::End);
    assert!(app.ci.view.as_ref().unwrap().follow);
}

#[derive(Clone, Copy)]
enum EntryFault {
    JobRun,
    JobHead,
    JobAttempt,
    FrozenSuite,
    FrozenKey,
}
struct EntryApi {
    fault: Option<EntryFault>,
}
impl Api for EntryApi {
    fn request(&self, path: &str, payload: Option<Value>) -> anyhow::Result<Value> {
        assert!(payload.is_none(), "Actions entry is read only");
        let mut run = run_value(100, 7, "success");
        match path {
            "repos/example/demo/actions/runs/100" => Ok(run),
            "repos/example/demo/actions/runs/100/attempts/1"
            | "repos/example/demo/actions/runs/100/attempts/2" => {
                run["run_attempt"] = json!(if path.ends_with("/1") { 1 } else { 2 });
                match self.fault {
                    Some(EntryFault::FrozenSuite) => run["check_suite_id"] = json!(999),
                    Some(EntryFault::FrozenKey) => run["id"] = json!(101),
                    _ => {}
                }
                Ok(run)
            }
            "repos/example/demo/actions/jobs/500" => Ok(json!({
                "id":500,"run_id":if matches!(self.fault,Some(EntryFault::JobRun)) {101} else {100},
                "run_attempt":if matches!(self.fault,Some(EntryFault::JobAttempt)) {3} else {1},
                "head_sha":if matches!(self.fault,Some(EntryFault::JobHead)) {"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"} else {HEAD},
            })),
            _ => anyhow::bail!("Unexpected read (no PR or Git allowed): {path}"),
        }
    }
}

#[test]
fn ci_direct_entry_freezes_job_attempt_without_loading_or_inventing_pr() {
    fn files(path: &std::path::Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
        let mut result = BTreeMap::new();
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                result.extend(files(&path));
            } else {
                result.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
        result
    }
    let target = crate::domain::ActionsTarget {
        run: 100,
        job: Some(500),
        attempt: None,
        pr_hint: Some(999),
    };
    let github = GitHub::with_api("example/demo".parse().unwrap(), EntryApi { fault: None });
    let (run, job) = github.ci_entry(target).unwrap();
    assert_eq!(
        run.key,
        RunKey {
            id: 100,
            attempt: 1
        }
    );
    assert_eq!(job.unwrap().run, run.key);
    for fault in [
        EntryFault::JobRun,
        EntryFault::JobHead,
        EntryFault::JobAttempt,
        EntryFault::FrozenSuite,
        EntryFault::FrozenKey,
    ] {
        assert!(
            GitHub::with_api(
                "example/demo".parse().unwrap(),
                EntryApi { fault: Some(fault) }
            )
            .ci_entry(target)
            .is_err()
        );
    }
    let (latest, no_job) = github
        .ci_entry(crate::domain::ActionsTarget {
            job: None,
            ..target
        })
        .unwrap();
    assert_eq!(latest.key.attempt, 2);
    assert!(no_job.is_none());
    let (older, _) = github
        .ci_entry(crate::domain::ActionsTarget {
            job: None,
            attempt: Some(1),
            ..target
        })
        .unwrap();
    assert_eq!(older.key.attempt, 1);
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().to_path_buf()).unwrap(),
    );
    let initial_files = files(dir.path()); // The profile lock belongs to App initialization.
    app.open_ci_entry(run, None);
    let mut worker = crate::ci_worker::Worker::new(app.repo.clone(), "github.com".into());
    for _ in 0..5 {
        worker.drive(&mut app);
    }
    assert!(app.pr.is_none() && app.draft.is_none() && !app.local.enabled);
    assert!(matches!(
        app.ci_context().unwrap().origin,
        Origin::Actions { run: 100 }
    ));
    let (text, _) = frame(&mut app, 120, 36);
    assert!(text.contains("Actions") && !text.contains("saved locally"));
    for key in ['c', 'r', 'R', 'T', 'U', 'V', 'A', 'y', 'w'] {
        press(&mut app, KeyCode::Char(key));
    }
    app.paste("not a draft");
    assert!(app.editor.is_none() && !app.conversation.active());
    assert!(app.pr.is_none() && app.draft.is_none());
    press(&mut app, KeyCode::Char('s'));
    assert!(app.web_summary.dialog.is_some());
    assert!(app.web_summary.pending.is_none());
    press(&mut app, KeyCode::Esc);
    assert!(
        !app.quit,
        "First Escape declines consent, rather than exiting CI"
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.quit);
    drop(worker);
    assert_eq!(
        files(dir.path()),
        initial_files,
        "Standalone CI changed persistent files"
    );
}

#[test]
fn ci_url_job_missing_from_bounded_feed_is_visible_until_cancelled_and_headers_follow_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().to_path_buf()).unwrap(),
    );
    let (mut run, _) = GitHub::with_api("example/demo".parse().unwrap(), EntryApi { fault: None })
        .ci_entry(crate::domain::ActionsTarget {
            run: 100,
            job: Some(500),
            attempt: None,
            pr_hint: None,
        })
        .unwrap();
    run.title = "INITIAL URL RUN".into();
    app.open_ci_entry(
        run,
        Some(JobKey {
            run: RunKey {
                id: 100,
                attempt: 1,
            },
            id: 500,
        }),
    );
    settle(&mut app);
    assert!(frame(&mut app, 120, 36).0.contains("Requested job 500"));
    assert!(app.ci.view.as_ref().unwrap().requested_job.is_some());
    app.ci_tree_activate(TreeTarget::Summary); // Explicit summary navigation cancels the URL target.
    assert!(app.ci.view.as_ref().unwrap().requested_job.is_none());
    assert!(app.ci.error.is_none());
    settle(&mut app);
    let summary = &mut app.ci_standalone.as_mut().unwrap().summary;
    summary.runs[1].title = "OTHER RUN TITLE".into();
    let target = TreeTarget::Run(summary.runs[1].key.id);
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app, 120, 36);
    for _ in 0..30 {
        if app.ci.tree.selected == target {
            break;
        }
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(app.ci.tree.selected, target);
    let text = frame(&mut app, 120, 36).0;
    assert!(text.contains("OTHER RUN TITLE") && !text.contains("INITIAL URL RUN"));
    assert!(app.pr.is_none() && app.draft.is_none());
    let run = app.ci_standalone.as_ref().unwrap().run.clone();
    let requested = JobKey {
        run: run.key,
        id: 939,
    };
    app.open_ci_entry(run, Some(requested));
    frame(&mut app, 120, 12);
    let request = app.ci_next().unwrap();
    let Reply::Detail(mut detail) = crate::demo::ci_reply(&request).unwrap() else {
        panic!("detail")
    };
    let template = detail.jobs[0].clone();
    detail.jobs = (0..40)
        .map(|i| {
            let mut job = template.clone();
            job.key.id = 900 + i;
            job.name = format!("deep {i}");
            job
        })
        .collect();
    app.ci_receive(request, Ok(Reply::Detail(detail)));
    assert_eq!(app.ci.view.as_ref().unwrap().job, Some(requested));
    assert!(app.ci.view.as_ref().unwrap().tree_scroll.contains(40));
    assert!(frame(&mut app, 120, 12).0.contains("deep 39"));
}

#[test]
fn ci_group_defaults_track_completion_but_explicit_overrides_and_job_isolation_survive() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let job = app.ci.detail.as_ref().unwrap().jobs[2].key;
    app.ci.select_job(Some(job)); // running job
    assert!(app.ci.view.as_ref().unwrap().groups_default_open);
    // A captured snapshot models the presentation boundary, not live API availability.
    app.ci.view.as_mut().unwrap().output_pages.insert(
        STEP,
        OutputBuffer::new(OutputPage {
            output: STEP,
            token: [2; 32],
            log: Log::parse(GROUPED.as_bytes()),
            start: 0,
            next: None,
            total: GROUPED.len() as u64,
            source: "captured step fixture".into(),
        }),
    );
    app.ci.revision += 1;
    assert!(frame(&mut app, 120, 36).0.contains("Run checks"));
    app.ci.toggle_group(STEP.line(0));
    assert_eq!(
        app.ci.view.as_ref().unwrap().groups.get(&STEP.line(0)),
        Some(&false)
    );
    app.ci.next = Some(Read::Detail(job.run));
    let request = app.ci_next().unwrap();
    let mut detail = app.ci.detail.clone().unwrap();
    detail.jobs[2].status = Status::Passed;
    app.ci_receive(request, Ok(Reply::Detail(detail)));
    let (text, _) = frame(&mut app, 120, 36);
    assert!(text.contains("Run checks"));
    assert_eq!(
        app.ci.view.as_ref().unwrap().groups.get(&STEP.line(0)),
        Some(&false)
    );
    let other = app.ci.detail.as_ref().unwrap().jobs[1].key;
    app.ci.select_job(Some(other));
    assert!(app.ci.view.as_ref().unwrap().groups.is_empty());
    assert!(app.ci.log.is_none());
}

#[test]
fn ci_paused_raw_top_survives_error_chrome_and_summary_end_still_scrolls() {
    let (_dir, mut app) = grouped_app();
    press(&mut app, KeyCode::Char('Z'));
    frame(&mut app, 120, 12);
    let row = app
        .ci
        .view
        .as_ref()
        .unwrap()
        .group_rows
        .iter()
        .find(|(id, _)| *id == STEP.line(0))
        .unwrap()
        .1;
    app.ci.view.as_mut().unwrap().scroll.top = row;
    let (before, _) = frame(&mut app, 120, 12);
    assert!(before.contains("[0.000000]"));
    let job = app.ci.view.as_ref().unwrap().job.unwrap();
    app.ci.error = Some((Read::Detail(job.run), "status request failed".into()));
    app.ci.revision += 1;
    frame(&mut app, 120, 12);
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, row + 2);
    app.ci.error = None;
    app.ci.revision += 1;
    frame(&mut app, 120, 12);
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, row);
    app.ci.select_job(None);
    app.ci.detail.as_mut().unwrap().warnings = (0..60).map(|i| format!("notice {i}")).collect();
    app.ci.revision += 1;
    frame(&mut app, 120, 12);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Home);
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, 0);
    press(&mut app, KeyCode::End);
    assert!(frame(&mut app, 120, 12).0.contains("notice 59"));
    let job = app.ci.detail.as_ref().unwrap().jobs[1].key;
    app.ci.select_job(Some(job));
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    app.ci_receive(
        request,
        Ok(Reply::Output(OutputPage {output:STEP,token:[2;32],log:Log::parse(
            b"##[group]outer\n##[group]inner\nNESTED FINAL OUTPUT\n##[endgroup]\n##[endgroup]\n",
        ),start:0,next:None,total:90,source:"fixture".into()})),
    );
    frame(&mut app, 120, 12);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::End);
    assert!(frame(&mut app, 120, 12).0.contains("NESTED FINAL OUTPUT"));
}
