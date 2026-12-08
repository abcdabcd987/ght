//! Independent read lane: stack discovery never delays or cancels the PR reader.
use crate::{
    app::{App, Page},
    github::GitHub,
    stack::Owner,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

struct Active {
    owner: Owner,
    serial: u64,
    cancel: Arc<AtomicBool>,
    handle: thread::JoinHandle<()>,
}
type Reply = (Owner, u64, Result<Option<crate::stack::Stack>, String>);
pub struct Worker {
    host: String,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    active: Option<Active>,
}
impl Worker {
    pub fn new(host: String) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            host,
            tx,
            rx,
            active: None,
        }
    }
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }
    pub fn drive(&mut self, app: &mut App) -> bool {
        let mut changed = false;
        if app.navigation.pending.is_some() {
            if let Some(active) = &self.active {
                active.cancel.store(true, Ordering::Relaxed);
            }
            return false;
        }
        let owner = app
            .pr
            .as_ref()
            .filter(|_| app.page == Page::Review && app.ci_standalone.is_none())
            .map(|p| Owner {
                repo: app.repo.clone(),
                pr: p.summary.number,
                generation: app.generation,
            });
        if app.stack.owner != owner {
            let popup = app.stack.popup;
            let serial = app.stack.serial.wrapping_add(1);
            let retained = app
                .stack
                .owner
                .as_ref()
                .zip(owner.as_ref())
                .is_some_and(|(old, new)| old.repo == new.repo && old.pr == new.pr);
            let previous = std::mem::take(&mut app.stack);
            app.stack = crate::stack::State {
                owner: owner.clone(),
                popup,
                serial,
                data: if retained { previous.data } else { None },
                selected: if retained { previous.selected } else { 0 },
                offset: if retained { previous.offset } else { 0 },
                ..Default::default()
            };
            changed = true;
        }
        if let Some(active) = &self.active
            && (owner.as_ref() != Some(&active.owner) || app.stack.serial != active.serial)
        {
            active.cancel.store(true, Ordering::Relaxed);
        }
        if self.active.as_ref().is_some_and(|a| a.handle.is_finished()) {
            let _ = self.active.take().unwrap().handle.join();
        }
        while let Ok((owner, serial, reply)) = self.rx.try_recv() {
            app.stack.receive(&owner, serial, reply);
            changed = true;
        }
        let Some(owner) = owner else { return changed };
        if self.active.is_some() || app.stack.loaded || app.stack.loading {
            return changed;
        }
        app.stack.loading = true;
        changed = true;
        let serial = app.stack.serial;
        if app.demo {
            app.stack
                .receive(&owner, serial, Ok(crate::stack::demo(owner.pr)));
            return true;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let github = GitHub::new(owner.repo.clone(), self.host.clone(), cancel.clone());
        let target = owner.clone();
        let tx = self.tx.clone();
        let handle = thread::spawn(move || {
            let result = github
                .pull_request_stack(target.pr)
                .map_err(|e| format!("{e:#}"));
            if !stopped.load(Ordering::Relaxed) {
                let _ = tx.send((target, serial, result));
            }
        });
        self.active = Some(Active {
            owner,
            serial,
            cancel,
            handle,
        });
        changed
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(active) = self.active.take() {
            active.cancel.store(true, Ordering::Relaxed);
            let _ = active.handle.join();
        }
    }
}
