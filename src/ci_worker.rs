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
        }
    }
    fn stop(&mut self) {
        if let Some(active) = self.active.take() {
            active.cancel.store(true, Ordering::Relaxed);
            self.store = active.handle.join().unwrap_or_default();
        }
    }
    fn start(&mut self, request: Request, keep_cache: bool) {
        self.stop();
        if !keep_cache {
            self.store = Default::default();
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let github = GitHub::new(self.repo.clone(), self.host.clone(), cancel.clone());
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
                Read::Summary => Ok(Reply::Summary(github.ci_summary(&request.context.head))),
                Read::Detail(key) => github
                    .ci_detail(key, &request.context.head)
                    .map(Reply::Detail),
                Read::Log(key) => github.ci_log(key, &request.context.head).map(Reply::Log),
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
        self.active = Some(Active { cancel, handle });
    }
    pub fn drive(&mut self, app: &mut App) {
        while let Ok((request, result)) = self.rx.try_recv() {
            app.ci_receive(request, result);
        }
        if app.ci_context().is_none() {
            self.stop();
            self.store = Default::default();
            app.ci = Default::default();
            return;
        }
        if let Some(request) = app.ci_next() {
            if app.demo {
                let reply = crate::demo::ci_reply(&request);
                app.ci_receive(request, reply);
            } else {
                self.start(request, app.ci.view.is_some());
            }
        } else if app.ci.pending.is_none() && self.active.is_some() {
            self.stop();
        }
        if app.ci.view.is_none() {
            self.store = Default::default();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
#[path = "../tests/unit/ci_worker.rs"]
mod tests;
