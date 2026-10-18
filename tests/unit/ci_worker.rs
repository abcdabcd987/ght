use super::*;
use crate::{app::Response, demo, drafts::DraftStore};
use std::time::{Duration, Instant};

#[test]
fn changing_job_to_no_read_cancels_and_joins_the_owned_lane_and_rejects_queued_completion() {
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
        app.ci.toggle_group(GroupId::Output);
        let old = app.ci_next().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let joined = Arc::new(AtomicBool::new(false));
        let (ready, started) = mpsc::sync_channel(0);
        let cancelled = cancel.clone();
        let ended = joined.clone();
        let delivery = worker.tx.clone();
        let handle = thread::spawn(move || {
            ready.send(()).unwrap();
            while !cancelled.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(1));
            }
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
            cancel: cancel.clone(),
            handle,
        });
        app.ci
            .select_job(if summary { None } else { Some(running) });
        let before = Instant::now();
        worker.drive(&mut app);
        assert!(before.elapsed() < Duration::from_secs(1));
        assert!(cancel.load(Ordering::Relaxed) && joined.load(Ordering::Relaxed));
        assert!(worker.active.is_none());
        worker.drive(&mut app);
        assert!(app.ci.log.is_none());
        assert_eq!(
            app.ci.view.as_ref().unwrap().job,
            if summary { None } else { Some(running) }
        );
    }
}
