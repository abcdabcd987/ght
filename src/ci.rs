//! Read-only CI values. Remote identities never become source/review anchors.
use crate::domain::safe_text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
    /// None if the raw remote name cannot safely identify an archive folder.
    pub archive_name: Option<String>,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroupId {
    Output,
    Line(usize),
    Step(u64),
    StepLine(u64, usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutputId {
    Job,
    Step { number: u64, position: usize },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputRequest {
    pub job: JobKey,
    pub output: OutputId,
    pub start: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputPage {
    pub log: Log,
    pub start: u64,
    pub next: Option<u64>,
    pub total: u64,
    pub source: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogGroup {
    pub id: GroupId,
    pub start: usize,
    pub end: usize,
    pub title: String,
    pub depth: usize,
    pub complete: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log {
    pub lines: Vec<String>,
    pub truncated: bool,
    pub elapsed: Vec<Option<i64>>,
    pub groups: Vec<LogGroup>,
    pub group_ends: BTreeSet<usize>,
}
impl Log {
    pub fn parse(bytes: &[u8]) -> Self {
        Self::parse_from(bytes, None, true).0
    }
    pub fn first_timestamp(bytes: &[u8]) -> Option<chrono::DateTime<chrono::FixedOffset>> {
        Self::parse_from(bytes, None, true).1
    }
    pub fn parse_at(bytes: &[u8], origin: Option<chrono::DateTime<chrono::FixedOffset>>) -> Self {
        Self::parse_from(bytes, origin, false).0
    }
    fn parse_from(
        bytes: &[u8],
        mut origin: Option<chrono::DateTime<chrono::FixedOffset>>,
        discover: bool,
    ) -> (Self, Option<chrono::DateTime<chrono::FixedOffset>>) {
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
        let mut elapsed = Vec::new();
        let mut groups: Vec<LogGroup> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut group_ends = BTreeSet::new();
        let len = lines.len();
        for (i, line) in lines.iter_mut().enumerate() {
            if i == 0
                && let Some(rest) = line.strip_prefix('\u{feff}')
            {
                *line = rest.to_string();
            }
            let timestamp = line.split_once(' ').and_then(|(token, rest)| {
                chrono::DateTime::parse_from_rfc3339(token)
                    .ok()
                    .map(|time| (time, rest.to_string()))
            });
            elapsed.push(timestamp.and_then(|(time, rest)| {
                if origin.is_none() && discover {
                    origin = Some(time);
                }
                let first = origin?;
                let micros = time.signed_duration_since(first).num_microseconds()?;
                *line = rest;
                Some(micros)
            }));
            if let Some(title) = line
                .strip_prefix("##[group]")
                .or_else(|| line.strip_prefix("::group::"))
            {
                let index = groups.len();
                groups.push(LogGroup {
                    id: GroupId::Line(i),
                    start: i,
                    end: len,
                    title: title.to_string(),
                    depth: stack.len(),
                    complete: false,
                });
                stack.push(index);
            } else if matches!(line.as_str(), "##[endgroup]" | "::endgroup::")
                && let Some(index) = stack.pop()
            {
                groups[index].end = i + 1;
                groups[index].complete = true;
                group_ends.insert(i);
            }
        }
        (
            Self {
                lines,
                truncated,
                elapsed,
                groups,
                group_ends,
            },
            origin,
        )
    }
    /// Raw line identities survive folds. Only matched end markers disappear.
    pub fn visible(&self, overrides: &BTreeMap<GroupId, bool>, default_open: bool) -> Vec<usize> {
        let starts: BTreeMap<_, _> = self.groups.iter().map(|g| (g.start, g)).collect();
        let mut rows = Vec::new();
        let mut i = 0;
        while i < self.lines.len() {
            if !self.group_ends.contains(&i) {
                rows.push(i);
            }
            if let Some(group) = starts.get(&i)
                && !overrides.get(&group.id).copied().unwrap_or(default_open)
            {
                i = group.end;
            } else {
                i += 1;
            }
        }
        rows
    }
}
pub fn elapsed_label(microseconds: i64) -> String {
    let value = microseconds.unsigned_abs();
    format!(
        "[{}{}.{:06}]",
        if microseconds < 0 { "-" } else { "" },
        value / 1_000_000,
        value % 1_000_000
    )
}
/// One-line metadata is bounded independently of logs and Markdown output.
pub fn text(value: &str) -> String {
    safe_text(&value.chars().take(512).collect::<String>()).replace(['\n', '\t'], " ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    PullRequest { number: u64, base: String },
    Actions { run: u64 },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub origin: Origin,
    pub head: String,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Summary,
    Detail(RunKey),
    Log(JobKey),
    Output(OutputRequest),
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
    Output(OutputPage),
}
#[derive(Default)]
pub struct RunPicker {
    pub selected: Option<u64>,
    pub scroll: crate::viewport::Scroll,
    pub reveal: bool,
}
#[derive(Default)]
pub struct View {
    pub run: Option<RunKey>,
    pub check: Option<CheckId>,
    pub job: Option<JobKey>,
    pub requested_job: Option<JobKey>,
    pub tree_focus: bool,
    pub tree_scroll: crate::viewport::Scroll,
    pub scroll: crate::viewport::Scroll,
    pub horizontal: usize,
    pub horizontal_limit: usize,
    pub follow: bool,
    pub len: usize,
    pub groups: BTreeMap<GroupId, bool>,
    pub selected_group: Option<GroupId>,
    pub group_rows: Vec<(GroupId, usize)>,
    pub groups_default_open: bool,
    pub run_picker: Option<RunPicker>,
    pub output_pages: BTreeMap<OutputId, OutputPage>,
    pub output_errors: BTreeMap<OutputId, String>,
    pub page_history: BTreeMap<OutputId, Vec<u64>>,
    pub reveal_output: Option<GroupId>,
    pub follow_output: Option<OutputId>,
    pub sidebar_limit: u16,
    pub page_reveal_pending: bool,
}
pub struct Standalone {
    pub run: Run,
    pub summary: Summary,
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
        if let Some(view) = &mut self.view
            && view.requested_job.take().is_some()
        {
            self.revision += 1;
            self.error = None;
        }
        if self.view.as_ref().is_some_and(|v| v.job == job) {
            return;
        }
        self.revision += 1;
        let Some(view) = &mut self.view else { return };
        view.job = job;
        view.scroll = Default::default();
        view.horizontal = 0;
        view.follow = true;
        view.groups.clear();
        view.output_pages.clear();
        view.output_errors.clear();
        view.page_history.clear();
        view.selected_group = None;
        view.group_rows.clear();
        view.groups_default_open = self.detail.as_ref().is_some_and(|d| {
            d.jobs
                .iter()
                .any(|j| Some(j.key) == job && j.status.active())
        });
        self.log = None;
        self.error = None;
        self.pending = None;
        view.follow = false;
        view.selected_group = self
            .detail
            .as_ref()
            .and_then(|d| d.jobs.iter().find(|j| Some(j.key) == job))
            .and_then(|j| j.steps.first())
            .map(|s| GroupId::Step(s.number));
        self.next = None; // Metadata is useful without downloading any output.
    }
    pub fn wants(&self, read: Read) -> bool {
        match read {
            Read::Summary => true,
            Read::Detail(key) => self.view.as_ref().is_some_and(|v| v.run == Some(key)),
            Read::Log(key) => self.view.as_ref().is_some_and(|v| v.job == Some(key)),
            Read::Output(request) => self.view.as_ref().is_some_and(|v| {
                v.job == Some(request.job)
                    && v.groups
                        .get(&request.output.group())
                        .copied()
                        .unwrap_or(v.groups_default_open)
            }),
        }
    }
    pub fn scroll(&mut self, amount: isize) {
        if let Some(view) = &mut self.view {
            view.page_reveal_pending = false;
            view.follow = false;
            view.scroll.scroll(amount, view.len);
        }
    }
    pub fn toggle_group(&mut self, group: GroupId) {
        let Some(view) = &mut self.view else { return };
        let Some((_, row)) = view.group_rows.iter().find(|(id, _)| *id == group) else {
            return;
        };
        let row = *row;
        let open = view
            .groups
            .get(&group)
            .copied()
            .unwrap_or(view.groups_default_open);
        view.groups.insert(group, !open);
        view.selected_group = Some(group);
        view.follow = false;
        view.scroll.reveal(row, view.len);
        self.revision += 1;
        let output = match group {
            GroupId::Output => Some(OutputId::Job),
            GroupId::Step(number) => self
                .detail
                .as_ref()
                .and_then(|d| d.jobs.iter().find(|j| Some(j.key) == view.job))
                .and_then(|j| j.steps.iter().position(|s| s.number == number))
                .map(|position| OutputId::Step { number, position }),
            _ => None,
        };
        if let Some(output) = output {
            let eligible = self
                .detail
                .as_ref()
                .and_then(|d| d.jobs.iter().find(|j| Some(j.key) == view.job))
                .is_some_and(|j| {
                    j.status.may_have_log()
                        && match output {
                            OutputId::Job => true,
                            OutputId::Step { number, .. } => j
                                .steps
                                .iter()
                                .any(|s| s.number == number && s.status.may_have_log()),
                        }
                });
            if !open && eligible && !view.output_pages.contains_key(&output) {
                view.output_errors.remove(&output);
                if let Some(job) = view.job {
                    self.next = Some(Read::Output(OutputRequest {
                        job,
                        output,
                        start: 0,
                    }));
                    self.pending = None;
                }
            } else if open
                && (self
                    .pending
                    .as_ref()
                    .is_some_and(|r| matches!(r.read,Read::Output(p) if p.output==output))
                    || self
                        .next
                        .is_some_and(|r| matches!(r,Read::Output(p) if p.output==output)))
            {
                self.pending = None;
                self.next = None;
            }
        }
    }
    pub fn follow_tail(&mut self) {
        if let Some(view) = &mut self.view {
            view.follow = true;
            view.scroll.scroll(isize::MAX, view.len);
            // Follow only already loaded output, never fetch every folded step.
            if self.log.is_some() {
                view.groups.insert(GroupId::Output, true);
            }
            if let Some((_, log)) = &self.log {
                let last = (0..log.lines.len())
                    .rev()
                    .find(|i| !log.group_ends.contains(i));
                for group in &log.groups {
                    if last.is_some_and(|last| group.start <= last && last < group.end) {
                        view.groups.insert(group.id, true);
                    }
                }
            }
            let preferred = view.selected_group.and_then(|g| {
                view.output_pages
                    .keys()
                    .find(|o| match (o, g) {
                        (OutputId::Job, GroupId::Output | GroupId::Line(_)) => true,
                        (
                            OutputId::Step { number, .. },
                            GroupId::Step(n) | GroupId::StepLine(n, _),
                        ) => *number == n,
                        _ => false,
                    })
                    .copied()
            });
            view.follow_output = preferred.or_else(|| {
                view.output_pages
                    .keys()
                    .rev()
                    .find(|o| view.groups.get(&o.group()) == Some(&true))
                    .copied()
            });
            if let Some(output) = view.follow_output
                && let Some(page) = view.output_pages.get(&output)
            {
                view.groups.insert(output.group(), true);
                if let Some(last) = (0..page.log.lines.len())
                    .rev()
                    .find(|i| !page.log.group_ends.contains(i))
                {
                    for g in &page.log.groups {
                        if g.start <= last && last < g.end {
                            view.groups
                                .insert(output.line(page.start as usize + g.start), true);
                        }
                    }
                }
            }
            self.revision += 1;
        }
    }
    pub fn fold_loaded(&mut self, open: bool) {
        let Some(view) = &mut self.view else { return };
        for (id, _) in &view.group_rows {
            view.groups.insert(
                *id,
                open && !matches!(id, GroupId::Step(_) | GroupId::Output),
            );
        }
        for (output, page) in &view.output_pages {
            view.groups.insert(output.group(), open);
            for group in &page.log.groups {
                view.groups
                    .insert(output.line(page.start as usize + group.start), open);
            }
        }
        view.follow = false;
        self.revision += 1;
    }
    pub fn page_output(&mut self, next: bool) {
        let Some(view) = &mut self.view else { return };
        let Some(output) = view.selected_group.and_then(|g| match g {
            GroupId::Output | GroupId::Line(_) => Some(OutputId::Job),
            GroupId::Step(n) | GroupId::StepLine(n, _) => self
                .detail
                .as_ref()?
                .jobs
                .iter()
                .find(|j| Some(j.key) == view.job)?
                .steps
                .iter()
                .position(|s| s.number == n)
                .map(|position| OutputId::Step {
                    number: n,
                    position,
                }),
        }) else {
            return;
        };
        let Some(page) = view.output_pages.get(&output) else {
            return;
        };
        if !view.groups.get(&output.group()).copied().unwrap_or(false) {
            return;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|r| matches!(r.read,Read::Output(p) if p.output==output))
            || self
                .next
                .is_some_and(|r| matches!(r,Read::Output(p) if p.output==output))
        {
            return;
        }
        let start = if next {
            page.next
        } else {
            view.page_history
                .get(&output)
                .and_then(|v| v.last().copied())
        };
        if let (Some(start), Some(job)) = (start, view.job) {
            view.page_reveal_pending = true;
            view.follow = false;
            self.pending = None;
            self.next = Some(Read::Output(OutputRequest { job, output, start }));
            self.revision += 1;
        }
    }
}
impl OutputId {
    pub fn group(self) -> GroupId {
        match self {
            Self::Job => GroupId::Output,
            Self::Step { number, .. } => GroupId::Step(number),
        }
    }
    pub fn line(self, line: usize) -> GroupId {
        match self {
            Self::Job => GroupId::Line(line),
            Self::Step { number, .. } => GroupId::StepLine(number, line),
        }
    }
}
