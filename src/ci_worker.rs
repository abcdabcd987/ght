//! Independent cancellable CI reader. It never dispatches a publication effect.
use crate::{app::App, ci::*, domain::Repo, github::GitHub};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

struct Active {
    request: Request,
    progress: crate::transfer::Shared,
    last_progress: Option<crate::transfer::Progress>,
    cancel: Arc<AtomicBool>,
    handle: thread::JoinHandle<crate::github::ci_logs::Store>,
}
pub struct Worker {
    repo: Repo,
    host: String,
    tx: mpsc::Sender<(Request, Result<Reply, String>)>,
    rx: mpsc::Receiver<(Request, Result<Reply, String>)>,
    active: Option<Active>,
    store: crate::github::ci_logs::Store,
    queued: Option<Request>,
    discard_store: bool,
}
impl Worker {
    pub fn new(repo: Repo, host: String) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            repo,
            host,
            tx,
            rx,
            active: None,
            store: Default::default(),
            queued: None,
            discard_store: false,
        }
    }
    fn stop(&mut self) {
        self.queued = None;
        if let Some(active) = &self.active {
            active.cancel.store(true, Ordering::Relaxed);
        }
    }
    fn reap(&mut self) {
        if self.active.as_ref().is_some_and(|a| a.handle.is_finished()) {
            self.store = self
                .active
                .take()
                .unwrap()
                .handle
                .join()
                .unwrap_or_default();
            if self.discard_store {
                self.store = Default::default();
                self.discard_store = false;
            }
        }
    }
    fn start(&mut self, request: Request, keep_cache: bool) {
        self.stop();
        if !keep_cache {
            self.store = Default::default();
            self.discard_store = self.active.is_some();
        }
        self.queued = Some(request);
        self.launch();
    }
    fn launch(&mut self) {
        self.reap();
        if self.active.is_some() {
            return;
        }
        let Some(request) = self.queued.take() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = crate::transfer::Shared::default();
        let github = GitHub::new(self.repo.clone(), self.host.clone(), cancel.clone())
            .with_log_progress(progress.clone());
        let active_request = request.clone();
        let cancelled = cancel.clone();
        let tx = self.tx.clone();
        let mut store = std::mem::take(&mut self.store);
        if let Read::Output(output) = request.read {
            store.prepare(&request.context, output.job.run);
        } else if let Read::Detail(run) = request.read {
            store.prepare(&request.context, run);
        }
        let handle = thread::spawn(move || {
            let result = match request.read {
                Read::Summary => Ok(Reply::Summary(github.ci_summary_progress(
                    &request.context.head,
                    |value| {
                        if !cancelled.load(Ordering::Relaxed) {
                            let _ = tx.send((request.clone(), Ok(Reply::SummaryProgress(value))));
                        }
                    },
                ))),
                Read::Detail(key) => github
                    .ci_detail_progress(key, &request.context.head, |value| {
                        if !cancelled.load(Ordering::Relaxed) {
                            let _ = tx.send((request.clone(), Ok(Reply::DetailProgress(value))));
                        }
                    })
                    .map(|detail| {
                        if !cancelled.load(Ordering::Relaxed) {
                            store.remember_detail(detail.clone());
                        }
                        Reply::Detail(detail)
                    }),
                Read::Log(key) => github.ci_log(key, &request.context.head).map(Reply::Log),
                Read::Report(key) => github
                    .ci_report(key, &request.context.head)
                    .map(Reply::Report),
                Read::Output(output) => github
                    .ci_output(output, &request.context.head, &mut store, &cancelled)
                    .map(Reply::Output),
            }
            .map_err(|e: anyhow::Error| format!("{e:#}"));
            if !cancelled.load(Ordering::Relaxed) {
                let _ = tx.send((request, result));
            }
            store
        });
        self.active = Some(Active {
            cancel,
            handle,
            request: active_request,
            progress,
            last_progress: None,
        });
    }
    pub fn is_active(&self) -> bool {
        self.active.is_some() || self.queued.is_some()
    }
    pub fn drive(&mut self, app: &mut App) -> bool {
        let before_revision = app.ci.revision;
        let before_error = app.ci.error.is_some();
        let before_context = app.ci.context.is_some();
        let before_pending = app.ci.pending.as_ref().map(|r| r.serial);
        let mut changed = false;
        self.reap();
        while let Ok((request, result)) = self.rx.try_recv() {
            app.ci_receive(request, result);
            changed = true;
        }
        if let Some(active) = &mut self.active
            && matches!(active.request.read, Read::Output(_))
        {
            let progress = *active.progress.lock().unwrap();
            if active.last_progress != Some(progress) {
                active.last_progress = Some(progress);
                app.ci_receive(active.request.clone(), Ok(Reply::OutputProgress(progress)));
                changed = true;
            }
        }
        if app.ci_context().is_none() {
            self.stop();
            self.store = Default::default();
            self.discard_store = self.active.is_some();
            if before_context
                || app.ci.revision != 0
                || before_error
                || before_pending.is_some()
                || app.ci.view.is_some()
                || app.ci.detail.is_some()
            {
                app.ci = Default::default();
                changed = true;
            }
            return changed;
        }
        if let Some(request) = app.ci_next() {
            changed = true;
            if app.demo {
                self.stop();
                let reply = crate::demo::ci_reply(&request);
                app.ci_receive(request, reply);
            } else {
                self.start(request, true);
            }
        } else if app.ci.pending.is_none() && (self.active.is_some() || self.queued.is_some()) {
            self.stop();
        }
        if self
            .queued
            .as_ref()
            .is_some_and(|request| app.ci.pending.as_ref() != Some(request))
        {
            self.queued = None;
        }
        self.launch();
        changed
            || app.ci.revision != before_revision
            || app.ci.error.is_some() != before_error
            || app.ci.context.is_some() != before_context
            || app.ci.pending.as_ref().map(|r| r.serial) != before_pending
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
        if let Some(active) = self.active.take() {
            let _ = active.handle.join();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/ci_worker.rs"]
mod tests;
