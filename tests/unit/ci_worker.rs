use super::*;
use crate::{app::Response, demo, drafts::DraftStore};
use std::time::{Duration, Instant};

#[test]
fn changing_job_to_no_read_cancels_without_blocking_and_rejects_queued_completion() {
    for summary in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let repo: Repo = "example/demo".parse().unwrap();
        let mut app = App::new(
            repo.clone(),
            "demo".into(),
            true,
            DraftStore::new(dir.path().join("state")).unwrap(),
        );
        app.receive(0, Ok(Response::Loaded(demo::pull_request())));
        let mut worker = Worker::new(repo, "github.com".into());
        worker.drive(&mut app);
        app.open_ci(None).unwrap();
        worker.drive(&mut app);
        let completed = app.ci.detail.as_ref().unwrap().jobs[0].key;
        let running = app.ci.detail.as_ref().unwrap().jobs[2].key;
        app.ci.select_job(Some(completed));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
        terminal
            .draw(|f| {
                crate::ui::draw(f, &mut app);
            })
            .unwrap();
        app.ci.toggle_group(GroupId::Step(4));
        let old = app.ci_next().unwrap();
        assert!(
            matches!(old.read, Read::Output(r) if r.output == OutputId::Step { number: 4, position: 3 })
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let joined = Arc::new(AtomicBool::new(false));
        let (ready, started) = mpsc::sync_channel(0);
        let (release, released) = mpsc::sync_channel(0);
        let cancelled = cancel.clone();
        let ended = joined.clone();
        let delivery = worker.tx.clone();
        let active_request = old.clone();
        let handle = thread::spawn(move || {
            ready.send(()).unwrap();
            while !cancelled.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(1));
            }
            released.recv().unwrap();
            // Model a completion already crossing the cancellation boundary:
            // the App must still reject its frozen obsolete request.
            delivery
                .send((old, Ok(Reply::Log(Log::parse(b"obsolete")))))
                .unwrap();
            ended.store(true, Ordering::Relaxed);
            crate::github::ci_logs::Store::default()
        });
        started.recv_timeout(Duration::from_secs(1)).unwrap();
        worker.active = Some(Active {
            request: active_request,
            progress: Default::default(),
            last_progress: None,
            cancel: cancel.clone(),
            handle,
        });
        app.ci
            .select_job(if summary { None } else { Some(running) });
        let before = Instant::now();
        worker.drive(&mut app);
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(cancel.load(Ordering::Relaxed) && !joined.load(Ordering::Relaxed));
        assert!(worker.active.is_some());
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !worker.active.as_ref().unwrap().handle.is_finished() {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        worker.drive(&mut app);
        assert!(worker.active.is_none() && joined.load(Ordering::Relaxed));
        assert!(app.ci.log.is_none());
        assert_eq!(
            app.ci.view.as_ref().unwrap().job,
            if summary { None } else { Some(running) }
        );
    }
}

#[test]
fn queued_read_cancelled_before_finished_worker_is_reaped_never_launches() {
    let dir = tempfile::tempdir().unwrap();
    let repo: Repo = "example/demo".parse().unwrap();
    let mut app = App::new(
        repo.clone(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    let mut worker = Worker::new(repo, "github.com".into());
    worker.drive(&mut app);
    app.open_ci(None).unwrap();
    worker.drive(&mut app);
    let run = app.ci.detail.as_ref().unwrap().run.key;
    let (release, released) = mpsc::sync_channel(0);
    let cancel = Arc::new(AtomicBool::new(false));
    worker.active = Some(Active {
        request: Request {
            context: app.ci_context().unwrap(),
            serial: 0,
            read: Read::Detail(run),
        },
        progress: Default::default(),
        last_progress: None,
        cancel: cancel.clone(),
        handle: thread::spawn(move || {
            released.recv().unwrap();
            crate::github::ci_logs::Store::default()
        }),
    });
    app.ci.next = Some(Read::Detail(run));
    let queued = app.ci_next().unwrap();
    worker.start(queued, true);
    assert!(cancel.load(Ordering::Relaxed) && worker.queued.is_some());
    app.ci.select_summary(); // Cancel B while A is still ending.
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !worker.active.as_ref().unwrap().handle.is_finished() {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    worker.drive(&mut app); // Reaps A before examining the now-cancelled B.
    assert!(worker.queued.is_none() && worker.active.is_none());
    assert!(app.ci.pending.is_none());
}

#[test]
fn output_progress_only_reports_change_when_progress_advances() {
    let dir = tempfile::tempdir().unwrap();
    let repo: Repo = "example/demo".parse().unwrap();
    let mut app = App::new(
        repo.clone(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    let mut worker = Worker::new(repo, "github.com".into());
    worker.drive(&mut app);
    app.open_ci(None).unwrap();
    worker.drive(&mut app);
    let detail = app.ci.detail.clone().unwrap();
    let job = detail.jobs[0].key;
    let output = OutputId::Job;
    let request = Request {
        context: app.ci_context().unwrap(),
        serial: 99,
        read: Read::Output(OutputRequest {
            job,
            output,
            start: 0,
            expected: None,
            end: None,
            refresh: false,
        }),
    };
    app.ci.pending = Some(request.clone());
    let (release, released) = mpsc::sync_channel(0);
    let progress = crate::transfer::Shared::default();
    let cancel = Arc::new(AtomicBool::new(false));
    worker.active = Some(Active {
        request,
        progress: progress.clone(),
        last_progress: None,
        cancel,
        handle: thread::spawn(move || {
            let _ = released.recv();
            crate::github::ci_logs::Store::default()
        }),
    });
    assert!(worker.is_active());
    assert!(worker.drive(&mut app));
    assert!(!worker.drive(&mut app));
    progress.lock().unwrap().received = 4096;
    assert!(worker.drive(&mut app));
    assert!(!worker.drive(&mut app));
    let _ = release.send(());
    let deadline = Instant::now() + Duration::from_secs(2);
    while worker
        .active
        .as_ref()
        .is_some_and(|a| !a.handle.is_finished())
    {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    app.ci.pending = None;
    let _ = worker.drive(&mut app);
    assert!(!worker.is_active());
}
