//! Read-only CI values. Remote identities never become source/review anchors.
use crate::domain::safe_text;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunKey {
    pub id: u64,
    pub attempt: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub number: u64,
    pub name: String,
    pub status: Status,
    pub started: String,
    pub completed: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub key: JobKey,
    pub name: String,
    pub status: Status,
    pub check_id: Option<u64>,
    pub steps: Vec<Step>,
    pub runner: String,
    pub started: String,
    pub completed: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    pub run: Run,
    pub jobs: Vec<Job>,
    pub warnings: Vec<String>,
}
pub const LOG_BYTES: usize = 4 * 1024 * 1024;
pub const LOG_LINES: usize = 30_000;
pub const LOG_LINE_CHARS: usize = 8_192;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log {
    pub lines: Vec<String>,
    pub truncated: bool,
}
impl Log {
    pub fn parse(bytes: &[u8]) -> Self {
        // Capture is separately bounded by the process boundary. Bound decoded
        // work before parsing controls; no ZIP extraction or terminal execution.
        let mut truncated = bytes.len() > LOG_BYTES;
        // The library drops HT; expand it first so columns do not concatenate.
        let mut expanded = Vec::new();
        for byte in &bytes[..bytes.len().min(LOG_BYTES)] {
            if *byte == b'\t' {
                expanded.extend_from_slice(b"    ");
            } else {
                expanded.push(*byte);
            }
        }
        let plain = strip_ansi_escapes::strip(expanded);
        let text = String::from_utf8_lossy(&plain);
        let mut lines = Vec::new();
        for line in text.lines() {
            if lines.len() == LOG_LINES {
                truncated = true;
                break;
            }
            let mut chars = line.chars();
            let clipped: String = chars.by_ref().take(LOG_LINE_CHARS).collect();
            let overflow = chars.next().is_some();
            truncated |= overflow;
            let mut line = safe_text(&clipped).replace('\t', "    ");
            if overflow {
                line.push_str(" … [line truncated]");
            }
            lines.push(line);
        }
        Self { lines, truncated }
    }
}
/// One-line metadata is bounded independently of logs and Markdown output.
pub fn text(value: &str) -> String {
    safe_text(&value.chars().take(512).collect::<String>()).replace(['\n', '\t'], " ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub pr: u64,
    pub head: String,
    pub base: String,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Summary,
    Detail(RunKey),
    Log(JobKey),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub context: Context,
    pub serial: u64,
    pub read: Read,
}
pub enum Reply {
    Summary(Summary),
    Detail(Detail),
    Log(Log),
}
#[derive(Default)]
pub struct View {
    pub run: Option<RunKey>,
    pub check: Option<CheckId>,
    pub job: Option<JobKey>,
    pub tree_focus: bool,
    pub tree_scroll: crate::viewport::Scroll,
    pub scroll: crate::viewport::Scroll,
    pub horizontal: usize,
    pub horizontal_limit: usize,
    pub follow: bool,
    pub len: usize,
}
pub struct State {
    pub revision: u64,
    pub context: Option<Context>,
    pub view: Option<View>,
    pub expanded: bool,
    pub detail: Option<Detail>,
    pub log: Option<(JobKey, Log)>,
    pub error: Option<(Read, String)>,
    pub next: Option<Read>,
    pub pending: Option<Request>,
    pub serial: u64,
    pub summary_at: std::time::Instant,
    pub detail_at: std::time::Instant,
}
impl Default for State {
    fn default() -> Self {
        Self {
            revision: 0,
            context: None,
            view: None,
            expanded: false,
            detail: None,
            log: None,
            error: None,
            next: None,
            pending: None,
            serial: 0,
            summary_at: std::time::Instant::now(),
            detail_at: std::time::Instant::now(),
        }
    }
}
impl State {
    pub fn select_run(&mut self, run: RunKey) {
        if self.view.as_ref().is_some_and(|v| v.run == Some(run)) {
            return;
        }
        self.revision += 1;
        self.pending = None;
        self.view = Some(View {
            run: Some(run),
            tree_focus: true,
            follow: true,
            ..Default::default()
        });
        self.detail = None;
        self.log = None;
        self.error = None;
        self.next = Some(Read::Detail(run));
    }
    pub fn select_job(&mut self, job: Option<JobKey>) {
        if self.view.as_ref().is_some_and(|v| v.job == job) {
            return;
        }
        self.revision += 1;
        let Some(view) = &mut self.view else { return };
        view.job = job;
        view.scroll = Default::default();
        view.horizontal = 0;
        view.follow = true;
        self.log = None;
        self.error = None;
        self.pending = None;
        self.next = job
            .filter(|key| {
                self.detail.as_ref().is_some_and(|d| {
                    d.jobs
                        .iter()
                        .any(|j| j.key == *key && j.status.may_have_log())
                })
            })
            .map(Read::Log);
    }
    pub fn wants(&self, read: Read) -> bool {
        match read {
            Read::Summary => true,
            Read::Detail(key) => self.view.as_ref().is_some_and(|v| v.run == Some(key)),
            Read::Log(key) => self.view.as_ref().is_some_and(|v| v.job == Some(key)),
        }
    }
    pub fn scroll(&mut self, amount: isize) {
        if let Some(view) = &mut self.view {
            view.follow = false;
            view.scroll.scroll(amount, view.len);
        }
    }
}
