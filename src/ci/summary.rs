//! Portable, read-only CI summary types.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Unknown,
    Queued,
    Running,
    Passed,
    Failed,
    Skipped,
    Cancelled,
}
impl Status {
    pub fn parse(state: &str, conclusion: Option<&str>) -> Self {
        match state {
            "queued" | "pending" | "waiting" | "requested" => Self::Queued,
            "in_progress" => Self::Running,
            "completed" => match conclusion {
                Some("success") => Self::Passed,
                Some("failure" | "timed_out" | "action_required" | "startup_failure") => {
                    Self::Failed
                }
                Some("skipped" | "neutral") => Self::Skipped,
                Some("cancelled") => Self::Cancelled,
                _ => Self::Unknown,
            },
            _ => Self::Unknown,
        }
    }
    pub fn legacy(state: &str) -> Self {
        match state {
            "success" => Self::Passed,
            "failure" | "error" => Self::Failed,
            "pending" => Self::Queued,
            _ => Self::Unknown,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "? unknown",
            Self::Queued => "◷ queued",
            Self::Running => "● running",
            Self::Passed => "✓ passed",
            Self::Failed => "✕ failed",
            Self::Skipped => "− skipped",
            Self::Cancelled => "⊘ cancelled",
        }
    }
    pub fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
    pub fn may_have_log(self) -> bool {
        matches!(self, Self::Passed | Self::Failed | Self::Cancelled)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CheckId {
    Check(u64),
    Legacy(u64),
    Workflow(u64),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RunKey {
    pub id: u64,
    pub attempt: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobKey {
    pub run: RunKey,
    pub id: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub id: CheckId,
    pub name: String,
    pub status: Status,
    pub run: Option<RunKey>,
    pub suite: Option<u64>,
    pub output: String,
    pub url: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub key: RunKey,
    pub workflow: u64,
    pub name: String,
    pub title: String,
    pub number: u64,
    pub head: String,
    pub suite: u64,
    pub status: Status,
    pub event: String,
    pub url: String,
    pub started: String,
    pub updated: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub loaded: bool,
    pub checks: Vec<Check>,
    pub runs: Vec<Run>,
    pub warnings: Vec<String>,
}
impl Summary {
    fn latest_runs(&self) -> impl Iterator<Item = &Run> {
        self.runs.iter().filter(|run| {
            !self
                .runs
                .iter()
                .any(|other| other.workflow == run.workflow && other.key.id > run.key.id)
        })
    }
    pub fn active_runs(&self) -> usize {
        self.latest_runs().filter(|r| r.status.active()).count()
    }
    pub fn failed(&self) -> usize {
        self.checks
            .iter()
            .filter(|c| c.status == Status::Failed)
            .count()
    }
    pub fn label(&self) -> String {
        if !self.loaded {
            return "CI · loading…".into();
        }
        let running = self.checks.iter().filter(|c| c.status.active()).count();
        let unknown = self
            .checks
            .iter()
            .filter(|c| c.status == Status::Unknown)
            .count();
        let cancelled = self
            .checks
            .iter()
            .filter(|c| c.status == Status::Cancelled)
            .count();
        format!(
            "CI · {}{} failed checks{} · {running} pending{}{}{}{}",
            self.failed(),
            if self.warnings.is_empty() { "" } else { "+" },
            {
                let mut notices = String::new();
                for (status, label) in [
                    (Status::Failed, "failed"),
                    (Status::Unknown, "unknown"),
                    (Status::Cancelled, "cancelled"),
                ] {
                    let count = self.latest_runs().filter(|r| r.status == status).count();
                    if count > 0 {
                        notices.push_str(&format!(" · {count} {label} workflows"));
                    }
                }
                notices
            },
            if unknown > 0 {
                format!(" · {unknown} unknown")
            } else {
                String::new()
            },
            if cancelled > 0 {
                format!(" · {cancelled} cancelled")
            } else {
                String::new()
            },
            if self.active_runs() > 0 {
                format!(" · {} active runs", self.active_runs())
            } else {
                String::new()
            },
            if !self.warnings.is_empty() {
                " · PARTIAL"
            } else if self.checks.is_empty() {
                " · no checks reported"
            } else {
                ""
            }
        )
    }
    pub fn status(&self) -> Status {
        if self.failed() > 0 || self.latest_runs().any(|r| r.status == Status::Failed) {
            Status::Failed
        } else if !self.loaded
            || !self.warnings.is_empty()
            || self.latest_runs().any(|r| r.status == Status::Unknown)
        {
            Status::Unknown
        } else if self.checks.iter().any(|c| c.status.active()) || self.active_runs() > 0 {
            Status::Running
        } else if self.checks.is_empty() || self.checks.iter().any(|c| c.status == Status::Unknown)
        {
            Status::Unknown
        } else if self.checks.iter().any(|c| c.status == Status::Cancelled)
            || self.latest_runs().any(|r| r.status == Status::Cancelled)
        {
            Status::Cancelled
        } else if self.checks.iter().all(|c| c.status == Status::Skipped) {
            Status::Skipped
        } else {
            Status::Passed
        }
    }
}
