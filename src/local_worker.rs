//! One bounded, owned Git lane. It cannot cancel an API read or publication.
use crate::{domain::*, github::GitHub, local::*, process::Progress};
use anyhow::{Context, Result, ensure};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

pub enum Action {
    Prepare,
    Recover(u64, Box<PullRequest>, crate::projection::ViewSpec),
    Context(ChangedFile, ContextSize),
    Search(String),
    Open(Hit),
    Mark,
    Since,
}
pub enum Reply {
    Ready,
    Recovered(u64, Recovery),
    Document(LocalDocument),
    Search(SearchResult),
    Marked,
}
pub struct Event {
    pub snapshot: Snapshot,
    pub id: u64,
    pub revision: Option<u64>,
    pub result: Result<Reply, String>,
}
struct InFlightGuard(Arc<AtomicUsize>);
impl InFlightGuard {
    fn new(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(counter.clone())
    }
}
impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
struct Work {
    snapshot: Snapshot,
    id: u64,
    action: Action,
    cancel: Arc<AtomicBool>,
    progress: Progress,
    in_flight: InFlightGuard,
}
struct Queue {
    items: VecDeque<Work>,
    stop: bool,
}
#[derive(PartialEq, Eq)]
struct ContextKey {
    comparison: Comparison,
    path: String,
    previous_path: Option<String>,
    size: ContextSize,
}
#[derive(Default)]
struct ContextCache {
    entries: VecDeque<(ContextKey, LocalDocument)>,
}
impl ContextCache {
    fn get(&mut self, key: &ContextKey) -> Option<LocalDocument> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(i)?;
        let document = entry.1.clone();
        self.entries.push_back(entry);
        Some(document)
    }
    fn doc_bytes(document: &LocalDocument) -> usize {
        document
            .files
            .iter()
            .flat_map(|f| &f.lines)
            .map(|l| l.text.len())
            .sum::<usize>()
            + document
                .syntax_contexts
                .values()
                .map(crate::syntax::FileContext::approx_bytes)
                .sum::<usize>()
    }
    fn insert(&mut self, key: ContextKey, document: &LocalDocument) {
        // Two recent source results, not cursor, palette, projection or authority.
        // Both aggregate decoded bytes and row count bound retained memory.
        if document.files.iter().map(|f| f.lines.len()).sum::<usize>() > 50_000
            || Self::doc_bytes(document) > 16 * 1024 * 1024
        {
            return;
        }
        let mut document = document.clone();
        document.line = None;
        self.entries.retain(|(k, _)| k != &key);
        self.entries.push_back((key, document));
        while self.entries.len() > 2
            || self
                .entries
                .iter()
                .flat_map(|(_, d)| &d.files)
                .map(|f| f.lines.len())
                .sum::<usize>()
                > 50_000
            || self
                .entries
                .iter()
                .map(|(_, d)| Self::doc_bytes(d))
                .sum::<usize>()
                > 16 * 1024 * 1024
        {
            self.entries.pop_front();
        }
    }
}
pub struct Worker {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: mpsc::Receiver<(Arc<AtomicBool>, Event, InFlightGuard)>,
    handle: Option<thread::JoinHandle<()>>,
    cancel: Arc<AtomicBool>,
    in_flight: Arc<AtomicUsize>,
    pub snapshot: Option<Snapshot>,
    pub progress: Progress,
}
impl Worker {
    pub fn new(profile: PathBuf, repo: Repo, host: String) -> Result<Self> {
        let store = GitStore::new(&profile, &repo, &host)?;
        Self::with_store(store, repo, host)
    }
    pub(crate) fn with_store(store: GitStore, repo: Repo, host: String) -> Result<Self> {
        let progress: Progress = Default::default();
        let queue = Arc::new((
            Mutex::new(Queue {
                items: VecDeque::new(),
                stop: false,
            }),
            Condvar::new(),
        ));
        let work_queue = queue.clone();
        let (tx, rx) = mpsc::sync_channel(4);
        let handle = thread::Builder::new()
            .name("ght-git".into())
            .spawn(move || {
                let mut ready: Option<Ready> = None;
                let mut contexts = ContextCache::default();
                loop {
                    let work = {
                        let (lock, wake) = &*work_queue;
                        let mut queue = lock.lock().unwrap();
                        while queue.items.is_empty() && !queue.stop {
                            queue = wake.wait(queue).unwrap();
                        }
                        if queue.stop {
                            break;
                        }
                        queue.items.pop_front().unwrap()
                    };
                    if work.cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    let shared_progress = work.progress.clone();
                    let revision = match &work.action {
                        Action::Recover(revision, _, _) => Some(*revision),
                        _ => None,
                    };
                    let result = (|| -> Result<Reply> {
                        if let Action::Context(file, size) = &work.action
                            && let Some(ready) = ready
                                .as_ref()
                                .filter(|r| r.comparison.snapshot == work.snapshot)
                            && let Some(document) = contexts.get(&ContextKey {
                                comparison: ready.comparison.clone(),
                                path: file.path.clone(),
                                previous_path: file.previous_path.clone(),
                                size: *size,
                            })
                        {
                            return Ok(Reply::Document(document));
                        }
                        let _cache_guard = store.action_lock(&work.cancel, &shared_progress)?;
                        if matches!(work.action, Action::Prepare) {
                            ready = None;
                            contexts.entries.clear();
                            *shared_progress.lock().unwrap() =
                                "Git: resolving exact comparison".into();
                            let cache = store.comparison_path(&work.snapshot);
                            let comparison: Comparison = if let Ok(bytes) = std::fs::read(&cache) {
                                let value: Comparison = serde_json::from_slice(&bytes)
                                    .context("invalid comparison cache")?;
                                ensure!(
                                    value.snapshot == work.snapshot,
                                    "comparison cache identity mismatch"
                                );
                                value
                            } else {
                                GitHub::new(repo.clone(), host.clone(), work.cancel.clone())
                                    .comparison(work.snapshot.clone())?
                            };
                            let prepared = store.prepare(
                                comparison.clone(),
                                &work.cancel,
                                &shared_progress,
                            )?;
                            atomic_json(&cache, &comparison)?;
                            ready = Some(prepared);
                            return Ok(Reply::Ready);
                        }
                        let ready = ready
                            .as_ref()
                            .filter(|r| r.comparison.snapshot == work.snapshot)
                            .context("Git snapshot is not ready; retry after preparation")?;
                        Ok(match work.action {
                            Action::Prepare => unreachable!(),
                            Action::Recover(revision, mut pr, spec) => {
                                let mut recovery = store.recover(
                                    ready,
                                    &pr.files,
                                    &work.cancel,
                                    &shared_progress,
                                )?;
                                if !recovery.files.is_empty() {
                                    for file in &recovery.files {
                                        if let Some(old) =
                                            pr.files.iter_mut().find(|f| f.path == file.path)
                                        {
                                            *old = file.clone();
                                        }
                                    }
                                    *shared_progress.lock().unwrap() =
                                        "Git: preparing recovered diff view".into();
                                    recovery.projection = Some(Box::new(
                                        crate::projection::PreparedView::build(&pr, spec),
                                    ));
                                }
                                Reply::Recovered(revision, recovery)
                            }
                            Action::Context(file, size) => {
                                let key = ContextKey {
                                    comparison: ready.comparison.clone(),
                                    path: file.path.clone(),
                                    previous_path: file.previous_path.clone(),
                                    size,
                                };
                                let document = store.context(
                                    ready,
                                    &file,
                                    size,
                                    &work.cancel,
                                    &shared_progress,
                                )?;
                                if !work.cancel.load(Ordering::Relaxed) {
                                    contexts.insert(key, &document);
                                }
                                Reply::Document(document)
                            }
                            Action::Search(query) => Reply::Search(store.search(
                                ready,
                                query,
                                &work.cancel,
                                &shared_progress,
                            )?),
                            Action::Open(hit) => Reply::Document(store.open_hit(
                                ready,
                                &hit,
                                &work.cancel,
                                &shared_progress,
                            )?),
                            Action::Mark => {
                                *shared_progress.lock().unwrap() =
                                    "Git: saving local review checkpoint".into();
                                store.checkpoint(&work.snapshot, &work.cancel, &shared_progress)?;
                                Reply::Marked
                            }
                            Action::Since => Reply::Document(store.since(
                                ready,
                                &work.cancel,
                                &shared_progress,
                            )?),
                        })
                    })()
                    .map_err(|e| format!("{e:#}"));
                    if work.cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    *shared_progress.lock().unwrap() = match &result {
                        Ok(Reply::Ready) => "Git: objects ready · qualifying patch recovery".into(),
                        Ok(Reply::Recovered(_, r)) => format!(
                            "Git: ready · {} patches recovered · {} unavailable",
                            r.files.len(),
                            r.notes.len()
                        ),
                        Ok(Reply::Marked) => format!(
                            "Git: local checkpoint saved at {}",
                            work.snapshot.head.short()
                        ),
                        Ok(_) => "Git: ready".into(),
                        Err(e) => format!("Git: {e} · API reading available · Ctrl+g retry"),
                    };
                    let mut event = (
                        work.cancel.clone(),
                        Event {
                            snapshot: work.snapshot,
                            id: work.id,
                            revision,
                            result,
                        },
                        work.in_flight,
                    );
                    loop {
                        match tx.try_send(event) {
                            Ok(()) => break,
                            Err(mpsc::TrySendError::Full(e)) => {
                                event = e;
                                if work.cancel.load(Ordering::Relaxed) {
                                    break;
                                }
                                thread::sleep(std::time::Duration::from_millis(10));
                            }
                            Err(mpsc::TrySendError::Disconnected(_)) => return,
                        }
                    }
                }
            })?;
        Ok(Self {
            queue,
            rx,
            handle: Some(handle),
            cancel: Arc::new(AtomicBool::new(false)),
            in_flight: Arc::new(AtomicUsize::new(0)),
            snapshot: None,
            progress,
        })
    }
    pub fn set_snapshot(&mut self, snapshot: Snapshot) -> Result<()> {
        if self.snapshot.as_ref() == Some(&snapshot) {
            return Ok(());
        }
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.progress = Arc::new(Mutex::new("Git: preparing exact snapshot".into()));
        self.queue.0.lock().unwrap().items.clear();
        while self.rx.try_recv().is_ok() {}
        self.snapshot = Some(snapshot);
        self.request(0, Action::Prepare)
    }
    pub fn request(&self, id: u64, action: Action) -> Result<()> {
        ensure!(
            !self.cancel.load(Ordering::Relaxed),
            "Git paused; Ctrl+g resumes"
        );
        let snapshot = self.snapshot.clone().context("no active Git snapshot")?;
        let mut queue = self.queue.0.lock().unwrap();
        ensure!(
            queue.items.len() < 4,
            "Git request queue full; wait or cancel before retrying"
        );
        // Superseded auxiliary reads do not accumulate behind a long fetch.
        if id > 0 {
            queue
                .items
                .retain(|w| w.id == 0 || matches!(w.action, Action::Mark));
        }
        queue.items.push_back(Work {
            snapshot,
            id,
            action,
            cancel: self.cancel.clone(),
            progress: self.progress.clone(),
            in_flight: InFlightGuard::new(&self.in_flight),
        });
        self.queue.1.notify_one();
        Ok(())
    }
    pub fn is_active(&self) -> bool {
        self.in_flight.load(Ordering::Acquire) > 0
    }
    pub fn poll(&self) -> Option<Event> {
        while let Ok((cancel, event, _in_flight)) = self.rx.try_recv() {
            if !cancel.load(Ordering::Relaxed) {
                return Some(event);
            }
        }
        None
    }
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.queue.0.lock().unwrap().items.clear();
        while self.rx.try_recv().is_ok() {}
        self.progress = Arc::new(Mutex::new("Git: paused · Ctrl+g resume".into()));
    }
    pub fn restart(&mut self) -> Result<()> {
        let snapshot = self.snapshot.take().context("no active Git snapshot")?;
        self.set_snapshot(snapshot)
    }
}

#[cfg(test)]
#[path = "../tests/unit/local_worker.rs"]
mod tests;
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.queue.0.lock().unwrap().stop = true;
        self.queue.1.notify_one();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn drive(app: &mut crate::app::App, worker: &mut Worker) -> bool {
    use crate::{app::Page, local::Snapshot};
    let mut changed = false;
    let result = (|| -> Result<()> {
        if app.page != Page::Review {
            if worker.snapshot.is_some() {
                worker.stop();
                worker.snapshot = None;
                app.local.reset();
                changed = true;
            }
            while worker.rx.try_recv().is_ok() {}
            return Ok(());
        }
        if let Some(pr) = &app.pr
            && !worker.snapshot.as_ref().is_some_and(|s| s.matches(pr))
        {
            let snapshot = Snapshot::from_pr(pr)?;
            app.local.reset();
            worker.set_snapshot(snapshot)?;
            changed = true;
        }
        if let Some(resume) = app.local.control.take() {
            changed = true;
            if resume {
                app.local.ready = false;
                app.local.failed = false;
                worker.restart()?;
            } else {
                worker.stop();
            }
        }
        while let Some(event) = worker.poll() {
            app.receive_local(event);
            changed = true;
        }
        if app.local.ready
            && app.local.needs_recovery
            && !app.diff_pending
            && !app.local.paused
            && let Some(pr) = &app.pr
        {
            worker.request(
                0,
                Action::Recover(app.local.revision, Box::new(pr.clone()), app.view_spec()),
            )?;
            app.local.needs_recovery = false;
            changed = true;
        }
        if let Some(action) = app.local.request.take() {
            worker.request(app.local.id, action)?;
            changed = true;
        }
        Ok(())
    })();
    {
        let status = worker.progress.lock().unwrap();
        if app.local.status != *status {
            app.local.status.clone_from(&status);
            changed = true;
        }
    }
    if let Err(e) = result {
        if worker.cancel.load(Ordering::Relaxed) {
            while worker.rx.try_recv().is_ok() {}
        }
        app.local.failed = true;
        app.local.status = format!("Git: {e:#}");
        app.local.details.push(format!("{e:#}"));
        if app.local.pane.is_some() {
            app.local.pane = Some(crate::reading::Pane::Error(format!("{e:#}")));
        }
        changed = true;
    }
    changed
}
