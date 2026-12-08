use super::{Environment, Request, Summary, browser, child};
use crate::{app::App, domain::Repo};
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
    cancel: Arc<AtomicBool>,
    handle: thread::JoinHandle<()>,
}
pub struct Worker {
    repo: Repo,
    host: String,
    environment: Environment,
    active: Option<Active>,
    tx: mpsc::Sender<(Request, Result<Vec<Summary>, String>)>,
    rx: mpsc::Receiver<(Request, Result<Vec<Summary>, String>)>,
}
impl Worker {
    /// A destination switch ends prior scoped work. App transfers same-repo
    /// session permission, but a different repository still needs new consent.
    pub fn rebind(&mut self, repo: Repo) {
        if let Some(active) = self.active.take() {
            active.cancel.store(true, Ordering::Relaxed);
            let _ = active.handle.join();
        }
        let (tx, rx) = mpsc::channel();
        self.repo = repo;
        self.tx = tx;
        self.rx = rx;
    }
    pub fn new(repo: Repo, host: String, environment: Environment) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            repo,
            host,
            environment,
            active: None,
            tx,
            rx,
        }
    }
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }
    pub fn drive(&mut self, app: &mut App) -> bool {
        let mut changed = false;
        let environment_available = self.environment.available();
        if app.web_summary.environment_available != environment_available {
            app.web_summary.environment_available = environment_available;
            changed = true;
        }
        let ready = app.web_summary_target().is_some();
        let target = app.web_summary_display_target();
        if app.web_summary.plan(
            &self.repo.to_string(),
            target.as_ref(),
            app.input_suspended || !ready,
        ) {
            app.ci.revision += 1;
            changed = true;
            if app
                .web_summary
                .pending
                .as_ref()
                .is_some_and(|r| r.mode == super::ReadMode::Prefetch)
            {
                app.status =
                    "Prefetching this run's summaries… Ctrl+g cancels · S cookie access.".into();
            }
        }
        if let Some(active) = &self.active
            && app.web_summary.pending.as_ref() != Some(&active.request)
        {
            active.cancel.store(true, Ordering::Relaxed);
        }
        if self.active.as_ref().is_some_and(|a| a.handle.is_finished()) {
            let _ = self.active.take().unwrap().handle.join();
        }
        while let Ok((request, reply)) = self.rx.try_recv() {
            let on_job = app.ci.view.as_ref().is_some_and(|v| v.job.is_some());
            let status = match (&reply, on_job) {
                (Ok(rows), true) => format!("Read {} summaries · select the run's Summary to read them.", rows.len()),
                (Err(_), true) => "Summary read failed · open the run's Summary for details/retry; S configures access.".into(),
                (Ok(rows), false) => format!(
                    "Read {} runtime job summaries · s reads again · scroll down for the snapshot.",
                    rows.len()
                ),
                (Err(_), false) => "Web summary read failed · s retries · scroll down for details.".into(),
            };
            if app.web_summary.receive(request, reply) {
                app.status = status;
                app.ci.revision += 1;
                changed = true;
            }
        }
        if self.active.is_some() || !ready {
            return changed;
        }
        let Some(request) = app.web_summary.next.take() else {
            return changed;
        };
        if Some(&request.target) != target.as_ref()
            || app.web_summary.pending.as_ref() != Some(&request)
        {
            return changed;
        }
        if !app
            .web_summary
            .grant
            .as_ref()
            .is_some_and(|g| g.allows(&self.repo.to_string(), &request))
        {
            app.web_summary.receive(
                request,
                Err("Session permission changed. Press S to review cookie access.".into()),
            );
            app.status = "Web-summary session permission is not valid.".into();
            app.ci.revision += 1;
            return true;
        }
        if self.host != "github.com" || app.demo {
            let message = if app.demo {
                "Demo mode never reads browser cookies or the network."
            } else {
                "Web runtime summaries currently support github.com only."
            };
            app.web_summary.receive(request, Err(message.into()));
            app.status = message.into();
            app.ci.revision += 1;
            return true;
        }
        let environment = if request.source == super::Source::Environment {
            Some(self.environment.credential())
        } else {
            None
        };
        let repo = self.repo.clone();
        let tx = self.tx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let active_request = request.clone();
        let handle = thread::spawn(move || {
            let result = (|| {
                anyhow::ensure!(!stopped.load(Ordering::Relaxed), "Summary read cancelled");
                let wire = child::Input { repo: repo.to_string(), request: request.clone() };
                let mut input = zeroize::Zeroizing::new(serde_json::to_vec(&wire)?);
                input.push(b'\n');
                if let Some(value) = environment {
                    let value = browser::validate(value?)?;
                    input.extend_from_slice(value.as_bytes());
                }
                // Browser snapshots may contain other sites' rows. Parent owns
                // and deletes this 0700 root even if the child is killed.
                let temporary = tempfile::Builder::new().prefix("ght-web-summary-").tempdir()?;
                let mut command = std::process::Command::new(std::env::current_exe()?);
                command.arg("--internal-web-summary-worker")
                    .env("TMPDIR", temporary.path()).env("TMP", temporary.path()).env("TEMP", temporary.path());
                let output = crate::process::run(command, Some(&input), &stopped,
                    std::time::Duration::from_secs(90), None, None)
                    .map_err(|_| anyhow::anyhow!(
                        "Web-summary reader stopped or exceeded its 90-second limit. Try again or use the environment variable."
                    ))?;
                drop(input);
                let result: Result<Vec<Summary>, String> = serde_json::from_slice(&output)
                    .map_err(|_| anyhow::anyhow!("Invalid web-summary worker response"))?;
                result.map_err(anyhow::Error::msg)
            })().map_err(|e: anyhow::Error| e.to_string());
            if !stopped.load(Ordering::Relaxed) {
                let _ = tx.send((request, result));
            }
        });
        self.active = Some(Active {
            request: active_request,
            cancel,
            handle,
        });
        true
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
