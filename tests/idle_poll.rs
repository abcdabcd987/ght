use ght::{
    app::{ACTIVE_POLL_INTERVAL, App, IDLE_POLL_INTERVAL, Response, WorkerActivity},
    ci::{Detail, Job, JobKey, OutputId, Read, Run, RunKey, Status, Step, Summary},
    ci_worker, demo,
    domain::Repo,
    drafts::DraftStore,
    local_worker::Action,
    stack_worker, ui, web_summary,
};
use ratatui::{Terminal, backend::TestBackend};
use std::time::{Duration, Instant};

fn detail_for_run(run: Run, job_status: Status, steps: Vec<Step>) -> Detail {
    let run_key = run.key;
    Detail {
        run,
        jobs: vec![Job {
            key: JobKey {
                run: run_key,
                id: 1,
            },
            name: "Rust tests".into(),
            status: job_status,
            check_id: None,
            steps,
            runner: String::new(),
            started: "2026-10-17T18:20:00Z".into(),
            completed: "2026-10-17T18:22:00Z".into(),
            archive_name: None,
        }],
        warnings: Vec::new(),
    }
}

fn idle_pr() -> ght::domain::PullRequest {
    let mut pr = demo::pull_request();
    pr.ci = Some(Summary {
        loaded: true,
        runs: vec![Run {
            key: RunKey { id: 99, attempt: 1 },
            workflow: 7,
            name: "CI".into(),
            title: "Completed check".into(),
            number: 19,
            head: pr.summary.head_sha.clone(),
            suite: 99,
            status: Status::Passed,
            event: "pull_request".into(),
            url: String::new(),
            started: "2026-10-17T18:20:00Z".into(),
            updated: "2026-10-17T18:22:00Z".into(),
        }],
        checks: Vec::new(),
        warnings: Vec::new(),
    });
    pr
}

fn fixture_app() -> (tempfile::TempDir, Repo, App) {
    let dir = tempfile::tempdir().unwrap();
    let repo: Repo = "example/demo".parse().unwrap();
    let app = App::new(
        repo.clone(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    (dir, repo, app)
}

fn drain_syntax(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.syntax_poll_interval() < Duration::from_millis(50) {
        assert!(Instant::now() < deadline, "syntax worker did not settle");
        app.poll_syntax();
        std::thread::sleep(Duration::from_millis(5));
    }
    app.poll_syntax();
}

#[test]
fn idle_app_with_completed_ci_sleeps_and_workers_report_no_changes() {
    let (_dir, repo, mut app) = fixture_app();
    let pr = idle_pr();
    app.receive(0, Ok(Response::Loaded(pr.clone())));
    let mut ci = ci_worker::Worker::new(repo.clone(), "github.com".into());
    let mut stack = stack_worker::Worker::new("github.com".into());
    let mut web = web_summary::Worker::new(
        repo,
        "github.com".into(),
        web_summary::Environment::absent(),
    );

    // Initial drive settles context, stack, web environment, and CI summary/detail.
    assert!(stack.drive(&mut app));
    assert!(ci.drive(&mut app));
    // Demo ci_reply replaces PR CI summary with demo's running run; restore completed CI summary
    // to represent a finished real PR.
    app.pr.as_mut().unwrap().ci = pr.ci;
    let completed_run = app.pr.as_ref().unwrap().ci.as_ref().unwrap().runs[0].clone();
    app.ci.detail = Some(detail_for_run(completed_run, Status::Passed, Vec::new()));
    app.ci.pending = None;
    app.ci.next = None;
    app.ci.summary_at = Instant::now();
    app.ci.detail_at = Instant::now();
    let _ = web.drive(&mut app);
    drain_syntax(&mut app);

    // Subsequent idle drives must report no changes and no active work.
    assert!(!app.poll_syntax());
    assert!(!stack.drive(&mut app));
    assert!(!ci.drive(&mut app));
    assert!(!web.drive(&mut app));
    assert!(!stack.is_active());
    assert!(!ci.is_active());
    assert!(!web.is_active());
    assert_eq!(app.ci_next_poll_delay(), None);
    assert_eq!(
        app.poll_timeout(WorkerActivity::default()),
        IDLE_POLL_INTERVAL
    );
}

#[test]
fn active_workers_pending_syntax_and_interactive_wait_use_responsive_cadence() {
    let (_dir, _repo, mut app) = fixture_app();
    let pr = idle_pr();
    let completed_run = pr.ci.as_ref().unwrap().runs[0].clone();
    app.receive(0, Ok(Response::Loaded(pr)));
    app.ci.context = app.ci_context();
    app.ci.summary_at = Instant::now();
    app.ci.detail_at = Instant::now();

    // Without prefetched detail, background CI detail prefetch wakes immediately.
    assert_eq!(app.ci_next_poll_delay(), Some(Duration::ZERO));
    app.ci.detail = Some(detail_for_run(completed_run, Status::Passed, Vec::new()));

    // While background syntax highlighting is in flight, poll at 16ms.
    if app.syntax_poll_interval() < Duration::from_millis(50) {
        assert_eq!(
            app.poll_timeout(WorkerActivity::default()),
            Duration::from_millis(16)
        );
    }
    drain_syntax(&mut app);
    assert_eq!(
        app.poll_timeout(WorkerActivity::default()),
        IDLE_POLL_INTERVAL
    );

    // Every background worker lane drops the timeout to ACTIVE_POLL_INTERVAL.
    for activity in [
        WorkerActivity {
            api_job: true,
            ..Default::default()
        },
        WorkerActivity {
            local_worker: true,
            ..Default::default()
        },
        WorkerActivity {
            ci_worker: true,
            ..Default::default()
        },
        WorkerActivity {
            stack_worker: true,
            ..Default::default()
        },
        WorkerActivity {
            picture_worker: true,
            ..Default::default()
        },
        WorkerActivity {
            web_worker: true,
            ..Default::default()
        },
    ] {
        assert_eq!(app.poll_timeout(activity), ACTIVE_POLL_INTERVAL);
    }

    // Interactive local pane wait uses the short 8ms window, then returns to idle once closed.
    app.local.request(Action::Since, "Loading local file");
    assert_eq!(
        app.poll_timeout(WorkerActivity::default()),
        Duration::from_millis(8)
    );
    app.local.close();
    assert_eq!(
        app.poll_timeout(WorkerActivity::default()),
        IDLE_POLL_INTERVAL
    );
}

#[test]
fn ci_poll_delay_tracks_active_runs_open_view_and_error_backoff() {
    let (_dir, _repo, mut app) = fixture_app();
    let mut pr = idle_pr();
    pr.ci.as_mut().unwrap().runs[0].status = Status::Running;
    let running_run = pr.ci.as_ref().unwrap().runs[0].clone();
    app.receive(0, Ok(Response::Loaded(pr)));
    drain_syntax(&mut app);
    app.ci.context = app.ci_context();
    app.ci.detail = Some(detail_for_run(
        running_run,
        Status::Passed,
        vec![Step {
            number: 2,
            name: "Run cargo test".into(),
            status: Status::Passed,
            started: "2026-10-17T18:20:01Z".into(),
            completed: "2026-10-17T18:20:05Z".into(),
        }],
    ));
    app.ci.summary_at = Instant::now();
    app.ci.detail_at = Instant::now();

    // Active CI run on PR diff page polls summary on ~15s cadence, not 50ms.
    let summary_delay = app.ci_next_poll_delay().unwrap();
    assert!(
        summary_delay > Duration::from_secs(5) && summary_delay <= Duration::from_secs(15),
        "unexpected active-summary delay: {summary_delay:?}"
    );
    let timeout = app.poll_timeout(WorkerActivity::default());
    assert!(
        timeout <= summary_delay && timeout > Duration::from_secs(5),
        "unexpected poll_timeout for active CI summary: {timeout:?} vs {summary_delay:?}"
    );

    // Expired summary timer wakes immediately.
    app.ci.summary_at = Instant::now() - Duration::from_secs(20);
    assert_eq!(app.ci_next_poll_delay(), Some(Duration::ZERO));
    app.ci.summary_at = Instant::now();

    // Open CI view on an active run polls detail on ~5s cadence.
    app.open_ci(None).unwrap();
    app.ci.next = None;
    app.ci.detail_at = Instant::now();
    let detail_delay = app.ci_next_poll_delay().unwrap();
    assert!(
        detail_delay > Duration::ZERO && detail_delay <= Duration::from_secs(5),
        "unexpected active-detail delay: {detail_delay:?}"
    );

    // Expanding a step with an unloaded log wakes immediately to fetch its output.
    let step_output = OutputId::Step {
        number: 2,
        position: 0,
    };
    let job_key = app.ci.detail.as_ref().unwrap().jobs[0].key;
    app.ci.view.as_mut().unwrap().job = Some(job_key);
    app.ci
        .view
        .as_mut()
        .unwrap()
        .groups
        .insert(step_output.group(), true);
    assert_eq!(app.ci_next_poll_delay(), Some(Duration::ZERO));
    app.ci
        .view
        .as_mut()
        .unwrap()
        .groups
        .insert(step_output.group(), false);

    // CI error backs off to 30s.
    app.ci.error = Some((Read::Summary, "rate limited".into()));
    app.ci.summary_at = Instant::now();
    app.ci.detail_at = Instant::now();
    let error_delay = app.ci_next_poll_delay().unwrap();
    assert!(
        error_delay > Duration::from_secs(15) && error_delay <= Duration::from_secs(30),
        "unexpected error-backoff delay: {error_delay:?}"
    );

    // Pending CI request hands cadence control to active worker polling.
    app.ci.pending = Some(ght::ci::Request {
        context: app.ci_context().unwrap(),
        serial: 1,
        read: Read::Summary,
    });
    assert_eq!(app.ci_next_poll_delay(), None);
}

#[test]
fn first_frame_review_title_reflects_revealed_cursor_without_extra_redraw() {
    let (_dir, _repo, mut app) = fixture_app();
    app.receive(0, Ok(Response::Loaded(idle_pr())));
    app.key(crossterm::event::KeyEvent::from(
        crossterm::event::KeyCode::Char('d'),
    ));
    assert_eq!(app.content_view.height, 0);
    assert!(app.current_anchor().is_some());

    let mut terminal = Terminal::new(TestBackend::new(140, 40)).unwrap();
    terminal
        .draw(|frame| {
            ui::draw(frame, &mut app);
        })
        .unwrap();
    assert!(app.content_view.contains(app.cursor));
    let buf = terminal.backend().buffer();
    let top_row: String = (0..buf.area.width).map(|x| buf[(x, 1)].symbol()).collect();
    assert!(
        !top_row.contains("offscreen"),
        "first-frame diff title should not show stale offscreen hint: {top_row}"
    );
}
