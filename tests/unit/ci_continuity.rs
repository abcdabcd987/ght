use super::*;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

fn segment(output: OutputId, n: u64) -> OutputPage {
    let bytes = format!(
        "##[start-action display=Group{n};id=G{n}]\n{}##[end-action id=G{n}]\n",
        format!("body{n} {}\n", "x".repeat(55)).repeat(4000)
    );
    OutputPage {
        output,
        token: [5; 32],
        log: Log::parse(bytes.as_bytes()),
        start: n * 262144,
        next: Some((n + 1) * 262144),
        total: 10 * 262144,
        source: "functional segments".into(),
    }
}
#[test]
fn folded_full_segments_advance_without_idle_churn_and_expand_evicted_body_by_exact_header() {
    for output in [
        OutputId::Job,
        OutputId::Step {
            number: 4,
            position: 3,
        },
    ] {
        let (_dir, mut app) = fixture();
        app.open_ci(None).unwrap();
        settle(&mut app);
        press(&mut app, KeyCode::Char('j'));
        settle(&mut app);
        press(&mut app, KeyCode::Tab);
        open_output(&mut app, output);
        let first = app.ci_next().unwrap();
        app.ci_receive(first, Ok(Reply::Output(segment(output, 0))));
        frame(&mut app, 150, 50);
        for n in 1..=4 {
            let request = app.ci_next().unwrap();
            assert!(matches!(request.read,Read::Output(r) if r.start==n*262144));
            app.ci_receive(request, Ok(Reply::Output(segment(output, n))));
            for _ in 0..5 {
                frame(&mut app, 150, 50);
                assert!(app.ci_next().is_none(), "one-ahead is not a drain loop");
            }
            press(&mut app, KeyCode::Down);
            assert!(
                app.ci_next().is_none(),
                "promotion requires a redraw before another read"
            );
            frame(&mut app, 150, 50);
        }
        let view = app.ci.view.as_ref().unwrap();
        assert!(view.output_pages[&output].first().start > 0);
        let id = output.line(0);
        let row = view.group_rows.iter().find(|(g, _)| *g == id).unwrap().1;
        let (_, g) = frame(&mut app, 150, 50);
        let top = app.ci.view.as_ref().unwrap().scroll.top;
        crate::ui::mouse(
            &mut app,
            g,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: g.ci_content.x + 3,
                row: g.ci_content.y + (row - top) as u16,
                modifiers: KeyModifiers::NONE,
            },
        );
        let (waiting, _) = frame(&mut app, 150, 50);
        assert!(waiting.contains("loading earlier body"), "{waiting}");
        let request = app.ci_next().unwrap();
        assert!(
            matches!(request.read,Read::Output(r) if r.start==0 && r.output==output && r.end==Some(262144))
        );
        let retained = app.ci.view.as_ref().unwrap().output_pages[&output]
            .first()
            .start;
        press(&mut app, KeyCode::End);
        frame(&mut app, 150, 50);
        let tail_top = app.ci.view.as_ref().unwrap().scroll.top;
        app.ci_receive(request, Ok(Reply::Output(segment(output, 0))));
        frame(&mut app, 150, 50);
        assert_eq!(
            app.ci.view.as_ref().unwrap().output_pages[&output]
                .first()
                .start,
            retained
        );
        assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, tail_top);
        app.ci.toggle_group(id); // Close the cancelled expansion.
        app.ci.toggle_group(id); // A new explicit expansion is fresh interest.
        let request = app.ci_next().unwrap();
        app.ci_receive(request, Ok(Reply::Output(segment(output, 0))));
        let (text, _) = frame(&mut app, 150, 50);
        assert!(
            text.contains("body0"),
            "opening the real header reloads its body"
        );
        assert!(
            !text.contains("body4"),
            "the old marker never owns later groups"
        );
        assert!(app.editor.is_none() && !app.conversation.active());
    }
}

#[test]
fn progressive_summary_retains_readable_checks_and_yields_to_foreground_detail() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let old = app.ci_summary().unwrap().clone();
    assert!(!old.checks.is_empty());
    app.ci.next = Some(Read::Summary);
    let summary = app.ci_next().unwrap();
    app.ci_receive(
        summary.clone(),
        Ok(Reply::SummaryProgress(Summary {
            loaded: false,
            runs: old.runs.clone(),
            checks: vec![],
            warnings: vec![],
        })),
    );
    assert_eq!(app.ci_summary().unwrap().checks, old.checks);
    let run = old.runs[1].key;
    app.ci_tree_activate(TreeTarget::Run(run.id));
    let detail = app
        .ci_next()
        .expect("foreground run must not wait for remaining summary sources");
    assert_eq!(detail.read, Read::Detail(run));
    app.ci_receive(summary, Ok(Reply::Summary(Summary::default())));
    assert_eq!(app.ci.pending, Some(detail));
    assert_eq!(app.ci_summary().unwrap().checks, old.checks);
}
#[test]
fn progressive_new_attempt_replaces_the_run_row_but_keeps_old_attempt_addressable() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let old = app.ci.view.as_ref().unwrap().run.unwrap();
    let mut summary = app.ci_summary().unwrap().clone();
    summary.loaded = false;
    summary
        .runs
        .iter_mut()
        .find(|r| r.key.id == old.id)
        .unwrap()
        .key
        .attempt += 1;
    app.ci.next = Some(Read::Summary);
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::SummaryProgress(summary)));
    frame(&mut app, 120, 36);
    assert_eq!(
        app.ci
            .tree
            .rows
            .iter()
            .filter(|r| r.target == Some(TreeTarget::Run(old.id)))
            .count(),
        1
    );
    assert!(
        app.ci
            .tree
            .rows
            .iter()
            .any(|r| r.target == Some(TreeTarget::Attempt(old)))
    );
    app.ci_tree_activate(TreeTarget::Run(old.id));
    assert_eq!(
        app.ci.view.as_ref().unwrap().run,
        Some(RunKey {
            id: old.id,
            attempt: old.attempt + 1
        })
    );
    app.ci_tree_activate(TreeTarget::Attempt(old));
    assert_eq!(app.ci.view.as_ref().unwrap().run, Some(old));
}

#[test]
fn failed_progressive_metadata_retry_is_not_replaced_by_selected_check_report() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let detail = app.ci.detail.clone().unwrap();
    let job = detail.jobs[0].key;
    app.ci.next = Some(Read::Detail(job.run));
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), Ok(Reply::DetailProgress(detail.clone())));
    app.ci.select_job(Some(job));
    app.ci_receive(request, Err("later jobs page failed".into()));
    press(&mut app, KeyCode::Char('r'));
    let retry = app.ci_next().unwrap();
    assert_eq!(retry.read, Read::Detail(job.run));
    assert_eq!(app.ci.view.as_ref().unwrap().job, Some(job));
    app.ci_receive(retry, Ok(Reply::Detail(detail)));
    assert!(app.ci.error.is_none());
}

#[test]
fn successful_ci_reads_clear_only_their_own_terminal_error() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let detail = app.ci.detail.clone().unwrap();
    app.ci.error = Some((Read::Summary, "summary failed".into()));
    app.ci.next = Some(Read::Detail(detail.run.key));
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), Ok(Reply::DetailProgress(detail.clone())));
    assert_eq!(app.ci.error.as_ref().unwrap().0, Read::Summary);
    app.ci_receive(request, Ok(Reply::Detail(detail.clone())));
    assert_eq!(app.ci.error.as_ref().unwrap().0, Read::Summary);

    let summary = app.ci_summary().unwrap().clone();
    app.ci.next = Some(Read::Summary);
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), Ok(Reply::SummaryProgress(summary.clone())));
    assert!(app.ci.error.is_some(), "progress is not a completed retry");
    app.ci_receive(request, Ok(Reply::Summary(summary.clone())));
    assert!(app.ci.error.is_none());

    app.ci.error = Some((Read::Detail(detail.run.key), "jobs failed".into()));
    replace_summary(&mut app, summary);
    assert_eq!(
        app.ci.error.as_ref().unwrap().0,
        Read::Detail(detail.run.key)
    );
    app.ci.next = Some(Read::Detail(detail.run.key));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Detail(detail)));
    assert!(app.ci.error.is_none());
}

#[test]
fn automatic_job_resolution_preserves_an_unrelated_summary_error() {
    for by_check in [false, true] {
        let (_dir, mut app) = fixture();
        app.open_ci(None).unwrap();
        settle(&mut app);
        let mut detail = app.ci.detail.take().unwrap();
        let target = detail.jobs[0].key;
        detail.jobs[0].check_id = Some(771);
        let view = app.ci.view.as_mut().unwrap();
        view.job = None;
        if by_check {
            view.check = Some(CheckId::Check(771));
        } else {
            view.requested_job = Some(target);
        }
        app.ci.error = Some((Read::Summary, "summary failed".into()));
        app.ci.next = Some(Read::Detail(detail.run.key));
        let request = app.ci_next().unwrap();
        app.ci_receive(request.clone(), Ok(Reply::DetailProgress(detail.clone())));
        assert_eq!(app.ci.view.as_ref().unwrap().job, Some(target));
        assert_eq!(app.ci.error, Some((Read::Summary, "summary failed".into())));
        app.ci_receive(request, Ok(Reply::Detail(detail)));
        assert_eq!(app.ci.error, Some((Read::Summary, "summary failed".into())));
    }
}

#[test]
fn automatic_initial_run_selection_does_not_clear_background_detail_error() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let summary = app.ci_summary().unwrap().clone();
    let run = summary.runs[0].key;
    // Restored initial-loading view after a background detail read failed.
    let view = app.ci.view.as_mut().unwrap();
    view.run = None;
    view.job = None;
    view.check = None;
    view.select_first_run = true;
    app.ci.error = Some((Read::Detail(run), "background jobs failed".into()));
    app.ci.next = Some(Read::Summary);
    let request = app.ci_next().unwrap();
    app.ci_receive(request.clone(), Ok(Reply::SummaryProgress(summary.clone())));
    assert_eq!(app.ci.view.as_ref().unwrap().run, Some(run));
    assert_eq!(
        app.ci.error,
        Some((Read::Detail(run), "background jobs failed".into()))
    );
    app.ci_receive(request, Ok(Reply::Summary(summary)));
    assert_eq!(
        app.ci.error,
        Some((Read::Detail(run), "background jobs failed".into()))
    );
}

#[test]
fn tree_paging_hits_stale_geometry_and_removed_top_keep_exact_owners() {
    for width in [55, 120] {
        let (_dir, mut app) = fixture();
        app.open_ci(None).unwrap();
        settle(&mut app);
        let mut detail = app.ci.detail.clone().unwrap();
        let template = detail.jobs[0].clone();
        detail.jobs = (0..40)
            .map(|i| {
                let mut job = template.clone();
                job.key.id = 900 + i;
                job.name = format!("job {i}");
                job.status = if i == 0 {
                    Status::Failed
                } else {
                    Status::Passed
                };
                job
            })
            .collect();
        let selected = detail.jobs[0].key;
        app.ci.detail = Some(detail.clone());
        app.ci.select_job(Some(selected));
        frame(&mut app, width, 12);
        let before = app.ci.view.as_ref().unwrap().scroll;
        press(&mut app, KeyCode::End);
        assert!(app.ci.view.as_ref().unwrap().tree_scroll.top > 0);
        assert_eq!(app.ci.view.as_ref().unwrap().scroll, before);
        assert!(
            !app.ci.view.as_ref().unwrap().follow,
            "tree End never turns on log following"
        );
        press(&mut app, KeyCode::Home);
        assert_eq!(app.ci.view.as_ref().unwrap().tree_scroll.top, 0);
        let target = TreeTarget::Job(detail.jobs[10].key);
        let row = app
            .ci
            .tree
            .rows
            .iter()
            .position(|r| r.target == Some(target))
            .unwrap();
        app.ci.view.as_mut().unwrap().tree_scroll.top = row;
        let (_, g) = frame(&mut app, width, 12);
        let old_job = app.ci.view.as_ref().unwrap().job;
        app.ci.revision += 1; // A late projection invalidates its prior hit coordinates.
        crate::ui::mouse(
            &mut app,
            g,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: g.ci_tree.x + 5,
                row: g.ci_tree.y,
                modifiers: KeyModifiers::NONE,
            },
        );
        assert_eq!(app.ci.view.as_ref().unwrap().job, old_job);
        let (_, g) = frame(&mut app, width, 12);
        crate::ui::mouse(
            &mut app,
            g,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: g.ci_tree.x + 5,
                row: g.ci_tree.y,
                modifiers: KeyModifiers::NONE,
            },
        );
        assert_eq!(app.ci.tree.selected, target);
        app.ci.select_job(Some(selected));
        frame(&mut app, width, 12);
        app.ci.view.as_mut().unwrap().tree_scroll.top = row;
        frame(&mut app, width, 12);
        detail.jobs.remove(10);
        app.ci.next = Some(Read::Detail(selected.run));
        let request = app.ci_next().unwrap();
        app.ci_receive(request, Ok(Reply::Detail(detail)));
        frame(&mut app, width, 12);
        let top = app.ci.view.as_ref().unwrap().tree_scroll.top;
        assert_eq!(
            app.ci.tree.rows[top].target,
            Some(TreeTarget::Run(selected.run.id)),
            "a removed offscreen-top child falls back to its own run"
        );
        assert_eq!(app.ci.tree.selected, TreeTarget::Job(selected));
    }
}
#[test]
fn qualified_partial_jobs_keep_request_and_requested_target_until_terminal_reply() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let detail = app.ci.detail.clone().unwrap();
    let requested = detail.jobs[3].key;
    app.ci.detail = None;
    app.ci.view.as_mut().unwrap().requested_job = Some(requested);
    app.ci.next = Some(Read::Detail(requested.run));
    let request = app.ci_next().unwrap();
    let mut partial = detail.clone();
    partial.jobs.truncate(1);
    partial.warnings = vec!["Loading jobs; final attempt verification pending.".into()];
    app.ci_receive(request.clone(), Ok(Reply::DetailProgress(partial)));
    let (text, _) = frame(&mut app, 120, 36);
    assert!(text.contains("PARTIAL"));
    assert_eq!(app.ci.pending, Some(request.clone()));
    assert_eq!(app.ci.view.as_ref().unwrap().requested_job, Some(requested));
    assert!(app.ci_next().is_none());
    app.ci_receive(request, Ok(Reply::Detail(detail)));
    assert_eq!(app.ci.view.as_ref().unwrap().job, Some(requested));
    assert!(app.ci.view.as_ref().unwrap().requested_job.is_none());
    assert!(app.ci.pending.is_none());
}
#[test]
fn job_navigation_and_ci_reentry_restore_cached_reading_not_old_callbacks() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    settle(&mut app);
    let job = app.ci.view.as_ref().unwrap().job.unwrap();
    open_output(&mut app, OutputId::Job);
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Output(segment(OutputId::Job, 0))));
    frame(&mut app, 120, 25);
    let view = app.ci.view.as_mut().unwrap();
    view.horizontal = 4;
    view.groups.insert(GroupId::Line(0), true);
    app.ci.revision += 1;
    frame(&mut app, 120, 25);
    app.ci.scroll(30);
    frame(&mut app, 120, 25);
    let reading = (
        app.ci.view.as_ref().unwrap().scroll,
        app.ci.view.as_ref().unwrap().horizontal,
        app.ci.view.as_ref().unwrap().groups.clone(),
    );
    let other = app.ci.detail.as_ref().unwrap().jobs[1].key;
    app.ci.select_job(Some(other));
    app.ci.select_job(Some(job));
    let restored = app.ci.view.as_ref().unwrap();
    assert_eq!(
        (
            restored.scroll,
            restored.horizontal,
            restored.groups.clone()
        ),
        reading
    );
    assert!(restored.output_pages.contains_key(&OutputId::Job));
    press(&mut app, KeyCode::Esc);
    app.open_ci(None).unwrap();
    assert_eq!(app.ci.view.as_ref().unwrap().scroll, reading.0);
}
