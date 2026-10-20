//! Opt-in runtime Markdown, separate from Checks output and ordinary CI polling.
//! App state carries intent/results, never authentication material.
mod browser;
mod child;
mod detection;
mod reader;
mod worker;
pub use browser::{Environment, take_environment};
#[doc(hidden)]
pub use child::run as run_child;
pub use detection::detected_sources;
pub use worker::Worker;

use crate::{ci, domain::safe_text};
use std::collections::VecDeque;

pub const ENV: &str = "GHT_GITHUB_USER_SESSION";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    Environment,
    Chrome,
    Chromium,
    Comet,
    Brave,
    Edge,
    Vivaldi,
    Arc,
    Opera,
    Safari,
}
impl Source {
    pub(super) fn candidates(platform: &str) -> Vec<Self> {
        let mut choices = vec![Self::Environment];
        if matches!(platform, "macos" | "linux") {
            choices.extend([
                Self::Chrome,
                Self::Chromium,
                Self::Comet,
                Self::Brave,
                Self::Edge,
                Self::Vivaldi,
                Self::Opera,
            ]);
        }
        if platform == "macos" {
            choices.extend([Self::Arc, Self::Safari]);
        }
        choices
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Environment => "Environment variable",
            Self::Chrome => "Chrome",
            Self::Chromium => "Chromium",
            Self::Comet => "Comet",
            Self::Brave => "Brave",
            Self::Edge => "Edge",
            Self::Vivaldi => "Vivaldi",
            Self::Arc => "Arc",
            Self::Opera => "Opera",
            Self::Safari => "Safari (default profile)",
        }
    }
    pub fn has_profile(self) -> bool {
        !matches!(self, Self::Environment | Self::Safari)
    }
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Comet => "comet",
            Self::Brave => "brave",
            Self::Edge => "edge",
            Self::Vivaldi => "vivaldi",
            Self::Arc => "arc",
            Self::Opera => "opera",
            Self::Safari => "safari",
        }
    }
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Environment => "Environment",
            Self::Safari => "Safari",
            _ => self.label(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Target {
    pub context: ci::Context,
    pub run: ci::RunKey,
    pub account: String,
    pub jobs: Vec<(u64, String)>,
}
impl Target {
    fn same_run(&self, other: &Self) -> bool {
        self.context.head == other.context.head
            && self.run == other.run
            && self.account == other.account
    }
    pub(crate) fn matches_snapshot(&self, other: &Self) -> bool {
        self.same_run(other) && self.jobs == other.jobs
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Request {
    pub target: Target,
    pub source: Source,
    pub profile: String,
    pub serial: u64,
    pub mode: ReadMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReadMode {
    OnDemand,
    Prefetch,
}

#[derive(Clone)]
pub struct Consent {
    pub target: Target,
    pub sources: Vec<Source>,
    pub source_index: usize,
    pub profile: String,
    pub editing_profile: bool,
    pub error: Option<String>,
    /// The full disclosure must be visible on one page before approval.
    pub fits: bool,
}
impl Consent {
    pub fn source(&self) -> Source {
        self.sources[self.source_index]
    }
}

/// Permission, not a credential. Never serialized or saved in preferences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub repo: String,
    pub account: String,
    pub source: Source,
    pub profile: String,
    pub mode: ReadMode,
}
impl Grant {
    pub fn allows(&self, repo: &str, request: &Request) -> bool {
        self.repo == repo
            && self.account == request.target.account
            && self.source == request.source
            && self.profile == request.profile
            && (request.mode == ReadMode::OnDemand || self.mode == ReadMode::Prefetch)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Summary {
    pub check: u64,
    pub name: String,
    pub markdown: String,
}
/// Bounded session-only content, never credentials.
struct Snapshot {
    target: Target,
    summaries: Option<Vec<Summary>>,
    error: Option<String>,
}
#[derive(PartialEq, Eq)]
struct Visit {
    run: ci::RunKey,
    head: String,
    account: String,
}
impl From<&Target> for Visit {
    fn from(target: &Target) -> Self {
        Self {
            run: target.run,
            head: target.context.head.clone(),
            account: target.account.clone(),
        }
    }
}
pub struct State {
    pub dialog: Option<Consent>,
    pub next: Option<Request>,
    pub pending: Option<Request>,
    pub result: Option<(Target, Vec<Summary>)>,
    pub error: Option<(Target, String)>,
    pub environment_available: bool,
    pub sources: Vec<Source>,
    pub grant: Option<Grant>,
    pub serial: u64,
    snapshots: VecDeque<Snapshot>,
    visible: Option<Target>,
    /// Independent of content eviction; a failed/cancelled read is not retried.
    visits: Vec<Visit>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            dialog: None,
            next: None,
            pending: None,
            result: None,
            error: None,
            environment_available: false,
            sources: vec![Source::Environment],
            grant: None,
            serial: 0,
            snapshots: VecDeque::new(),
            visible: None,
            visits: Vec::new(),
        }
    }
}
impl State {
    /// Preserve session policy, bounded snapshots and visit suppression only in
    /// the same repository. No queued request or old visible target is transferred.
    pub(crate) fn take_for_navigation(
        &mut self,
        previous: &crate::domain::Repo,
        next: &crate::domain::Repo,
    ) -> Self {
        self.cancel();
        let mut state = Self {
            sources: self.sources.clone(),
            environment_available: self.environment_available,
            serial: self.serial,
            ..Default::default()
        };
        if previous == next {
            state.grant = self.grant.take();
            state.snapshots = std::mem::take(&mut self.snapshots);
            state.visits = std::mem::take(&mut self.visits);
        }
        state
    }
    pub fn begin(&mut self, target: Target, source: Source, profile: String) {
        self.begin_read(target, source, profile, ReadMode::OnDemand);
    }
    fn begin_read(&mut self, target: Target, source: Source, profile: String, mode: ReadMode) {
        if let Some(index) = self
            .snapshots
            .iter()
            .position(|s| s.target.same_run(&target))
        {
            let mut cached = self.snapshots.remove(index).unwrap();
            if !cached.target.matches_snapshot(&target) {
                cached.summaries = None;
                cached.target = target.clone();
            }
            cached.error = None;
            self.snapshots.push_back(cached);
        } else {
            self.snapshots.push_back(Snapshot {
                target: target.clone(),
                summaries: None,
                error: None,
            });
            if self.snapshots.len() > 8 {
                self.snapshots.pop_front();
            }
        }
        let visit = Visit::from(&target);
        if self.visits.len() < 64 && !self.visits.contains(&visit) {
            self.visits.push(visit);
        }
        self.serial += 1;
        let request = Request {
            target,
            source,
            profile,
            serial: self.serial,
            mode,
        };
        self.next = Some(request.clone());
        self.pending = Some(request);
        self.error = None;
    }
    pub fn authorize(&mut self, grant: Grant) {
        // Changing mode/source/profile replaces permission and the prefetch
        // history. Already displayed content remains readable.
        self.cancel();
        self.snapshots.clear();
        self.visits.clear();
        self.grant = Some(grant);
    }
    pub(crate) fn visible_target(&self) -> Option<&Target> {
        self.pending
            .as_ref()
            .map(|r| &r.target)
            .or(self.visible.as_ref())
    }
    /// Called by the existing worker on the selected run's complete job list.
    /// Does not enumerate other runs, poll summaries or touch credentials.
    pub fn plan(&mut self, repo: &str, target: Option<&Target>, suspended: bool) -> bool {
        let mut changed = false;
        if self
            .pending
            .as_ref()
            .is_some_and(|r| Some(&r.target) != target)
        {
            self.cancel();
            changed = true;
        }
        if self.visible.as_ref() != target {
            self.visible = target.cloned();
            if let Some(index) = self
                .snapshots
                .iter()
                .position(|s| target.is_some_and(|t| s.target.same_run(t)))
            {
                let cached = self.snapshots.remove(index).unwrap();
                if cached.target.matches_snapshot(target.unwrap()) {
                    self.result = cached
                        .summaries
                        .as_ref()
                        .map(|rows| (cached.target.clone(), rows.clone()));
                    self.error = cached
                        .error
                        .as_ref()
                        .map(|e| (cached.target.clone(), e.clone()));
                } else {
                    self.result = None;
                    self.error = Some((
                        target.unwrap().clone(),
                        "Job list changed since this snapshot. Press s on Summary to read again."
                            .into(),
                    ));
                }
                self.snapshots.push_back(cached);
                changed = true;
            }
        }
        let Some(target) = target else { return changed };
        let Some(grant) = &self.grant else {
            return changed;
        };
        if suspended
            || self.dialog.is_some()
            || self.pending.is_some()
            || grant.mode != ReadMode::Prefetch
            || grant.repo != repo
            || grant.account != target.account
            || self.snapshots.iter().any(|s| s.target.same_run(target))
        {
            return changed;
        }
        let notice = if self.visits.contains(&Visit::from(target)) {
            Some("Already tried this session; snapshot evicted. Press s on Summary to read again.")
        } else if self.visits.len() >= 64 {
            Some("Prefetch paused after 64 run visits. Press s on Summary, or S then Y to renew.")
        } else {
            None
        };
        if let Some(notice) = notice {
            let error = Some((target.clone(), notice.into()));
            if self.error != error {
                self.error = error;
                return true;
            }
            return changed;
        }
        self.begin_read(
            target.clone(),
            grant.source,
            grant.profile.clone(),
            ReadMode::Prefetch,
        );
        true
    }
    pub fn cancel(&mut self) {
        self.serial += 1;
        self.next = None;
        if let Some(request) = self.pending.take() {
            let error = "Summary read cancelled. Press s to retry on the run's Summary.";
            if let Some(cached) = self
                .snapshots
                .iter_mut()
                .find(|s| s.target.same_run(&request.target))
            {
                cached.error = Some(error.into());
            }
            self.error = Some((request.target, error.into()));
        }
    }
    pub fn receive(&mut self, request: Request, result: Result<Vec<Summary>, String>) -> bool {
        if self.pending.as_ref() != Some(&request) {
            return false;
        }
        self.pending = None;
        if let Some(cached) = self
            .snapshots
            .iter_mut()
            .find(|s| s.target.same_run(&request.target))
        {
            match &result {
                Ok(rows) => {
                    cached.target = request.target.clone();
                    cached.summaries = Some(rows.clone());
                    cached.error = None;
                }
                Err(error) => cached.error = Some(safe_text(error)),
            }
        }
        match result {
            Ok(value) => {
                self.error = None;
                self.result = Some((request.target, value));
            }
            Err(error) => self.error = Some((request.target, safe_text(&error))),
        }
        true
    }
}

#[cfg(test)]
#[path = "../tests/unit/web_summary.rs"]
mod tests;
