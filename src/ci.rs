//! Read-only CI values. Remote identities never become source/review anchors.
use crate::domain::safe_text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod output;
mod residency;
mod tree;
pub use output::OutputBuffer;
pub use residency::{ColdOutput, Residency};
pub use tree::{Tree, TreeTarget};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReportKey {
    pub job: JobKey,
    pub check: u64,
    pub suite: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckReport {
    pub key: ReportKey,
    pub title: String,
    pub summary: String,
    pub text: String,
    pub truncated: bool,
}
#[derive(Default)]
pub struct ReportSlot {
    pub stale: bool,
    pub value: Option<CheckReport>,
    pub error: Option<String>,
}
pub const LOG_BYTES: usize = 4 * 1024 * 1024;
pub const LOG_LINES: usize = 30_000;
pub const LOG_LINE_CHARS: usize = 8_192;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GroupId {
    Output,
    Line(usize),
    Step(u64),
    StepLine(u64, usize),
    Boundary(OutputId, bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum OutputId {
    Job,
    Step { number: u64, position: usize },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputRequest {
    pub job: JobKey,
    pub output: OutputId,
    pub start: u64,
    pub expected: Option<[u8; 32]>,
    /// A previously observed decoded boundary, retained across spool eviction.
    pub end: Option<u64>,
    /// Explicit retry of an unavailable initial read; refresh source inventory.
    /// Never set on continuation/seek reads with retained version boundaries.
    pub refresh: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputPage {
    /// Requested selection. Source separately qualifies inferred attribution.
    pub output: OutputId,
    pub token: [u8; 32],
    pub log: Log,
    pub start: u64,
    pub next: Option<u64>,
    pub total: u64,
    pub source: OutputSource,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputSource {
    Native(String),
    Reconstructed,
}
impl std::fmt::Display for OutputSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Native(source) => source,
            Self::Reconstructed => "Reconstructed from job log",
        })
    }
}
impl From<String> for OutputSource {
    fn from(value: String) -> Self {
        Self::Native(value)
    }
}
impl From<&str> for OutputSource {
    fn from(value: &str) -> Self {
        Self::Native(value.into())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogGroup {
    pub id: GroupId,
    pub start: usize,
    pub end: usize,
    pub title: String,
    pub depth: usize,
    pub complete: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Log {
    pub lines: Vec<String>,
    pub styles: Vec<std::sync::Arc<[crate::ansi::Run]>>,
    pub truncated: bool,
    pub elapsed: Vec<Option<i64>>,
    pub groups: Vec<LogGroup>,
    pub group_ends: BTreeSet<usize>,
    /// Per-row parser provenance. None means an older cache/carried context did
    /// not preserve whether its visible suffix was generated or authored.
    #[serde(default)]
    pub(crate) clipped: Vec<Option<bool>>,
    /// Fragments of oversized physical lines may not create structural markers.
    pub(crate) continuations: BTreeSet<usize>,
    pub(crate) structure_limited: bool,
}
impl Log {
    pub(crate) fn clipped_line(&self, index: usize) -> Option<bool> {
        self.clipped
            .get(index)
            .copied()
            .unwrap_or_else(|| (!self.truncated).then_some(false))
    }
    pub(crate) fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.lines.len() <= LOG_LINES
                && self.styles.len() == self.lines.len()
                && self.elapsed.len() == self.lines.len()
                && (self.clipped.is_empty() || self.clipped.len() == self.lines.len()),
            "Invalid cached log shape"
        );
        for (text, runs) in self.lines.iter().zip(&self.styles) {
            validate_line(text, runs)?;
        }
        anyhow::ensure!(
            self.groups.iter().all(|g| g.start < g.end
                && g.end <= self.lines.len()
                && !g.title.chars().any(char::is_control))
                && self
                    .group_ends
                    .iter()
                    .chain(&self.continuations)
                    .all(|i| *i < self.lines.len()),
            "Invalid cached log structure"
        );
        Ok(())
    }
    /// Conservative allocation charge, including style storage. Shared spans
    /// may be charged twice; allocator/RSS and unrelated application data are
    /// deliberately not described by this reading-cache accounting.
    pub fn resident_bytes(&self) -> usize {
        self.lines.capacity() * std::mem::size_of::<String>()
            + self.lines.iter().map(String::capacity).sum::<usize>()
            + self.styles.capacity() * std::mem::size_of::<std::sync::Arc<[crate::ansi::Run]>>()
            + self
                .styles
                .iter()
                .map(|s| std::mem::size_of_val(s.as_ref()))
                .sum::<usize>()
            + self.elapsed.capacity() * std::mem::size_of::<Option<i64>>()
            + self.clipped.capacity() * std::mem::size_of::<Option<bool>>()
            + self.groups.capacity() * std::mem::size_of::<LogGroup>()
            + self
                .groups
                .iter()
                .map(|g| g.title.capacity())
                .sum::<usize>()
            + 64 * (self.group_ends.len() + self.continuations.len())
            + 512
    }
    pub fn parse(bytes: &[u8]) -> Self {
        Self::parse_from(bytes, None, true, false).0
    }
    pub fn first_timestamp(bytes: &[u8]) -> Option<chrono::DateTime<chrono::FixedOffset>> {
        Self::parse_from(bytes, None, true, false).1
    }
    pub fn parse_at(bytes: &[u8], origin: Option<chrono::DateTime<chrono::FixedOffset>>) -> Self {
        Self::parse_from(bytes, origin, false, false).0
    }
    pub fn parse_fragment(
        bytes: &[u8],
        origin: Option<chrono::DateTime<chrono::FixedOffset>>,
        continuation: bool,
    ) -> Self {
        Self::parse_from(bytes, origin, false, continuation).0
    }
    pub(crate) fn parse_styled_fragment(
        bytes: &[u8],
        origin: Option<chrono::DateTime<chrono::FixedOffset>>,
        continuation: bool,
        style: crate::ansi::Style,
    ) -> Self {
        Self::parse_styled(bytes, origin, false, continuation, style).0
    }
    fn parse_from(
        bytes: &[u8],
        origin: Option<chrono::DateTime<chrono::FixedOffset>>,
        discover: bool,
        continuation: bool,
    ) -> (Self, Option<chrono::DateTime<chrono::FixedOffset>>) {
        Self::parse_styled(bytes, origin, discover, continuation, Default::default())
    }
    fn parse_styled(
        bytes: &[u8],
        mut origin: Option<chrono::DateTime<chrono::FixedOffset>>,
        discover: bool,
        continuation: bool,
        initial: crate::ansi::Style,
    ) -> (Self, Option<chrono::DateTime<chrono::FixedOffset>>) {
        // Capture is separately bounded by the process boundary. Bound decoded
        // work before parsing controls; no ZIP extraction or terminal execution.
        let mut truncated = bytes.len() > LOG_BYTES;
        let styled = crate::ansi::Text::parse(&bytes[..bytes.len().min(LOG_BYTES)], initial);
        let mut lines = Vec::new();
        let mut styles = Vec::new();
        let mut clipped_rows = Vec::new();
        let mut offset = 0;
        for line in styled.text.split_inclusive('\n') {
            if lines.len() == LOG_LINES {
                truncated = true;
                break;
            }
            let raw = line.trim_end_matches('\n');
            let mut chars = raw.chars();
            let clipped: String = chars.by_ref().take(LOG_LINE_CHARS).collect();
            let overflow = chars.next().is_some();
            clipped_rows.push(Some(overflow));
            truncated |= overflow;
            let mut line = clipped;
            styles.push(std::sync::Arc::from(crate::ansi::slice(
                &styled.runs,
                offset,
                offset + line.len(),
            )));
            offset += raw.len() + usize::from(line.ends_with('\n'));
            // split_inclusive retains the physical separator, not a source row.
            if styled.text.as_bytes().get(offset) == Some(&b'\n') {
                offset += 1;
            }
            if overflow {
                line.push_str(" … [line truncated]");
            }
            lines.push(line);
        }
        let mut elapsed = Vec::new();
        for (i, line) in lines.iter_mut().enumerate() {
            if i == 0 && continuation {
                elapsed.push(None);
                continue;
            }
            if i == 0
                && let Some(rest) = line.strip_prefix('\u{feff}')
            {
                styles[i] = crate::ansi::slice(&styles[i], 3, line.len()).into();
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
                styles[i] =
                    crate::ansi::slice(&styles[i], line.len() - rest.len(), line.len()).into();
                *line = rest;
                Some(micros)
            }));
        }
        let identities = (0..lines.len()).collect::<Vec<_>>();
        let continuations = if continuation {
            BTreeSet::from([0])
        } else {
            BTreeSet::new()
        };
        let (groups, group_ends, structure_limited) =
            Self::structure(&lines, &identities, &continuations);
        (
            Self {
                lines,
                styles,
                clipped: clipped_rows,
                truncated,
                elapsed,
                groups,
                group_ends,
                continuations,
                structure_limited,
            },
            origin,
        )
    }
    /// Compose adjacent retained segments before interpreting groups. A marker
    /// split across HTTP reads is completed by the spool before this boundary.
    pub fn compose<'a>(pages: impl Iterator<Item = &'a OutputPage>) -> (Self, Vec<usize>) {
        Self::compose_context(pages, &[])
    }
    pub(crate) fn compose_context<'a>(
        pages: impl Iterator<Item = &'a OutputPage>,
        context: &[output::ContextLine],
    ) -> (Self, Vec<usize>) {
        let mut lines = context
            .iter()
            .map(|c| c.text.to_string())
            .collect::<Vec<_>>();
        let mut elapsed = context.iter().map(|c| c.elapsed).collect::<Vec<_>>();
        let mut styles = context.iter().map(|c| c.styles.clone()).collect::<Vec<_>>();
        let mut clipped = vec![None; context.len()];
        let mut identities = context.iter().map(|c| c.id).collect::<Vec<_>>();
        let mut truncated = false;
        let mut continuations = BTreeSet::new();
        for page in pages {
            clipped.extend((0..page.log.lines.len()).map(|i| page.log.clipped_line(i)));
            continuations.extend(page.log.continuations.iter().map(|i| lines.len() + i));
            identities.extend((0..page.log.lines.len()).map(|i| page.start as usize + i));
            lines.extend(page.log.lines.iter().cloned());
            styles.extend(page.log.styles.iter().cloned());
            elapsed.extend(page.log.elapsed.iter().copied());
            truncated |= page.log.truncated;
        }
        let (groups, group_ends, structure_limited) =
            Self::structure(&lines, &identities, &continuations);
        (
            Self {
                lines,
                styles,
                clipped,
                elapsed,
                truncated,
                groups,
                group_ends,
                continuations,
                structure_limited,
            },
            identities,
        )
    }
    fn structure(
        lines: &[String],
        identities: &[usize],
        continuations: &BTreeSet<usize>,
    ) -> (Vec<LogGroup>, BTreeSet<usize>, bool) {
        let mut groups: Vec<LogGroup> = Vec::new();
        let mut stack: Vec<(Option<usize>, Option<String>)> = Vec::new();
        let mut active = BTreeMap::new();
        let mut ambiguous = BTreeSet::new();
        let mut ends = BTreeSet::new();
        let mut limited = false;
        for (i, line) in lines.iter().enumerate() {
            if continuations.contains(&i) {
                continue;
            }
            let start = line
                .strip_prefix("##[group]")
                .or_else(|| line.strip_prefix("::group::"))
                .map(|title| (title.to_string(), None))
                .or_else(|| {
                    action_attributes(line, "start-action").and_then(|attrs| {
                        let title = attrs.get("display")?;
                        let id = attrs.get("id")?;
                        if id.is_empty() || id.len() > 128 {
                            return None;
                        }
                        Some((title.to_string(), Some(id.to_string())))
                    })
                });
            if let Some((title, id)) = start {
                // Beyond the nesting budget, preserve the remaining literal
                // content rather than guess which later closing marker owns it.
                if stack.len() == 256 {
                    limited = true;
                    break;
                }
                if let Some(id) = &id
                    && let Some(index) = active.get(id)
                {
                    ambiguous.insert(*index);
                    // A checkpoint of valid headings cannot represent this
                    // duplicate-ID barrier. Do not discard its literal history.
                    limited = true;
                    stack.push((None, Some(id.clone())));
                    continue;
                }
                let index = groups.len();
                groups.push(LogGroup {
                    id: GroupId::Line(identities[i]),
                    start: i,
                    end: lines.len(),
                    title,
                    depth: stack.len(),
                    complete: false,
                });
                if let Some(id) = &id {
                    active.insert(id.clone(), index);
                }
                stack.push((Some(index), id));
                continue;
            }
            let end = if matches!(line.as_str(), "##[endgroup]" | "::endgroup::") {
                Some(None)
            } else {
                action_attributes(line, "end-action")
                    .and_then(|a| a.get("id").map(|id| Some(id.to_string())))
            };
            if let Some(end) = end
                && stack.last().is_some_and(|(_, id)| *id == end)
            {
                let (index, id) = stack.pop().unwrap();
                if let Some(index) = index {
                    if let Some(id) = id {
                        active.remove(&id);
                    }
                    if !ambiguous.contains(&index) {
                        groups[index].end = i + 1;
                        groups[index].complete = true;
                        ends.insert(i);
                    }
                }
            }
        }
        groups = groups
            .into_iter()
            .enumerate()
            .filter_map(|(i, g)| (!ambiguous.contains(&i)).then_some(g))
            .collect();
        (groups, ends, limited)
    }
    /// Raw line identities survive folds. Only matched end markers disappear.
    pub fn display_line(&self, index: usize) -> &str {
        if self.continuations.contains(&index) {
            &self.lines[index]
        } else {
            log_text(&self.lines[index])
        }
    }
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
fn validate_line(text: &str, runs: &[crate::ansi::Run]) -> anyhow::Result<()> {
    anyhow::ensure!(
        !text.chars().any(char::is_control) && text.chars().count() <= LOG_LINE_CHARS + 32,
        "Invalid cached log text"
    );
    let mut previous = 0;
    for run in runs {
        anyhow::ensure!(
            run.start >= previous
                && run.start < run.end
                && run.end <= text.len()
                && text.is_char_boundary(run.start)
                && text.is_char_boundary(run.end),
            "Invalid cached log style"
        );
        previous = run.end;
    }
    Ok(())
}
fn action_attributes<'a>(line: &'a str, marker: &str) -> Option<BTreeMap<&'a str, &'a str>> {
    let rest = line
        .strip_prefix("##[")?
        .strip_prefix(marker)?
        .strip_prefix(' ')?
        .strip_suffix(']')?;
    let mut values = BTreeMap::new();
    for attribute in rest.split(';') {
        let (key, value) = attribute.split_once('=')?;
        if values.insert(key, value).is_some() {
            return None;
        }
    }
    Some(values)
}
pub fn log_text(line: &str) -> &str {
    if action_attributes(line, "end-action").is_some_and(|v| v.contains_key("id")) {
        "Unmatched action end"
    } else if matches!(line, "##[endgroup]" | "::endgroup::") {
        "Unmatched group end"
    } else {
        line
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    PullRequest { number: u64, base: String },
    Actions { run: u64 },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    Report(ReportKey),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub context: Context,
    pub serial: u64,
    pub read: Read,
}
pub enum Reply {
    Summary(Summary),
    SummaryProgress(Summary),
    Detail(Detail),
    DetailProgress(Detail),
    Log(Log),
    Output(OutputPage),
    OutputProgress(crate::transfer::Progress),
    Report(CheckReport),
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
    pub select_first_run: bool,
    pub output_pages: BTreeMap<OutputId, OutputBuffer>,
    pub output_cold: BTreeMap<OutputId, ColdOutput>,
    pub reading_epoch: u64,
    pub cache_demand: Option<OutputId>,
    pub geometry_revision: u64,
    pub restore_anchor: Option<(u64, (GroupId, isize))>,
    pub output_errors: BTreeMap<OutputId, String>,
    pub output_failed: BTreeMap<OutputId, u64>,
    pub output_ranges: BTreeMap<OutputId, (usize, usize)>,
    pub visible_lines: BTreeSet<GroupId>,
    pub output_notice: Option<String>,
    pub reveal_output: Option<GroupId>,
    pub follow_output: Option<OutputId>,
    pub sidebar_limit: u16,
    pub requested_reveal: Option<OutputId>,
    pub read_direction: i8,
    pub top_landmark: Option<(GroupId, isize)>,
}
impl View {
    pub(crate) fn reading_input(&mut self) {
        self.reading_epoch = self.reading_epoch.wrapping_add(1);
        self.cache_demand = None;
        self.restore_anchor = None;
        for cold in self.output_cold.values_mut() {
            cold.forget_resume();
        }
    }
    pub(crate) fn open_tail(&mut self, output: OutputId) {
        self.groups.insert(output.group(), true);
        if let Some(buffer) = self.output_pages.get(&output) {
            let (log, ids) = &buffer.composed;
            if let Some(last) = (0..log.lines.len())
                .rev()
                .find(|i| !log.group_ends.contains(i))
            {
                for g in &log.groups {
                    if g.start <= last && last < g.end {
                        self.groups.insert(output.line(ids[g.start]), true);
                    }
                }
            }
        }
    }
    /// One target shared by the retry key and its authored, clickable cue.
    pub fn retry_output(&self) -> Option<(OutputId, u64)> {
        self.output_failed
            .iter()
            .find(|(output, _)| {
                if let Some(selected) = self.selected_group {
                    output.owns(selected)
                } else {
                    self.output_ranges.get(output).is_some_and(|(a, b)| {
                        self.scroll.top <= *b && self.scroll.top + self.scroll.height >= *a
                    })
                }
            })
            .map(|(output, start)| (*output, *start))
    }
}
pub struct Standalone {
    pub run: Run,
    pub summary: Summary,
}
pub struct State {
    pub residency: Residency,
    pub revision: u64,
    pub context: Option<Context>,
    pub view: Option<View>,
    pub parked: Option<View>,
    pub prefetch_run: Option<RunKey>,
    pub expanded: bool,
    pub detail: Option<Detail>,
    pub details: BTreeMap<RunKey, Detail>,
    pub tree: Tree,
    pub(crate) readings: BTreeMap<(Option<RunKey>, Option<JobKey>), View>,
    pub reports: BTreeMap<ReportKey, ReportSlot>,
    pub log: Option<(JobKey, Log)>,
    pub error: Option<(Read, String)>,
    pub next: Option<Read>,
    pub pending: Option<Request>,
    pub progress: Option<(Request, crate::transfer::Progress)>,
    pub serial: u64,
    pub summary_at: std::time::Instant,
    pub detail_at: std::time::Instant,
}
impl Default for State {
    fn default() -> Self {
        Self {
            residency: Residency::default(),
            revision: 0,
            context: None,
            view: None,
            parked: None,
            prefetch_run: None,
            expanded: false,
            detail: None,
            details: BTreeMap::new(),
            tree: Tree::default(),
            readings: BTreeMap::new(),
            reports: BTreeMap::new(),
            log: None,
            error: None,
            next: None,
            pending: None,
            progress: None,
            serial: 0,
            summary_at: std::time::Instant::now(),
            detail_at: std::time::Instant::now(),
        }
    }
}
impl State {
    pub fn select_summary(&mut self) {
        let tree_scroll = self.retain_view();
        self.retain_detail();
        self.view = Some(View {
            tree_focus: true,
            tree_scroll,
            ..Default::default()
        });
        self.tree.selected = TreeTarget::Summary;
        self.tree.reveal = true;
        self.revision += 1;
        self.log = None;
        self.error = None;
        if !self
            .pending
            .as_ref()
            .is_some_and(|r| r.read == Read::Summary)
        {
            self.pending = None;
        }
        self.next = None;
    }
    pub fn select_run_for_job(&mut self, job: JobKey) {
        if self.view.as_ref().and_then(|v| v.run) != Some(job.run) {
            self.select_run(job.run);
        }
    }
    fn retain_view(&mut self) -> crate::viewport::Scroll {
        let scroll = self
            .view
            .as_ref()
            .map(|v| v.tree_scroll)
            .unwrap_or_default();
        if let Some(mut view) = self.view.take() {
            view.requested_reveal = None;
            view.read_direction = 0;
            view.visible_lines.clear();
            self.readings.insert((view.run, view.job), view);
            while self.readings.len() > 4 {
                let key = *self.readings.keys().next().unwrap();
                self.readings.remove(&key);
            }
        }
        scroll
    }
    fn retain_detail(&mut self) {
        if let Some(detail) = self.detail.take() {
            self.details.insert(detail.run.key, detail);
            while self.details.len() > 8 {
                let key = *self.details.keys().next().unwrap();
                self.details.remove(&key);
            }
        }
    }
    pub fn select_run(&mut self, run: RunKey) {
        if self.view.as_ref().is_some_and(|v| v.run == Some(run)) {
            return;
        }
        self.tree.open_runs.insert(run.id);
        self.tree.open_attempts.insert(run);
        self.tree.selected = TreeTarget::Attempt(run);
        self.tree.reveal = true;
        self.revision += 1;
        let pending = self
            .pending
            .as_ref()
            .is_some_and(|r| r.read == Read::Detail(run) || r.read == Read::Summary);
        if !pending {
            self.pending = None;
        }
        let tree_scroll = self.retain_view();
        self.retain_detail();
        self.view = Some(self.readings.remove(&(Some(run), None)).unwrap_or(View {
            run: Some(run),
            tree_focus: true,
            follow: true,
            ..Default::default()
        }));
        self.view.as_mut().unwrap().tree_scroll = tree_scroll;
        self.detail = self.details.remove(&run);
        let cached = self.detail.is_some();
        self.log = None;
        self.error = None;
        self.next = if cached
            || self
                .pending
                .as_ref()
                .is_some_and(|r| r.read == Read::Detail(run))
        {
            None
        } else {
            Some(Read::Detail(run))
        };
    }
    pub fn select_job(&mut self, job: Option<JobKey>) {
        if let Some(view) = &mut self.view {
            view.read_direction = 0;
        }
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
        let Some(run) = self.view.as_ref().and_then(|v| v.run) else {
            return;
        };
        let tree_scroll = self.retain_view();
        let cached = self.readings.remove(&(Some(run), job));
        let restored = cached.is_some();
        self.view = Some(cached.unwrap_or(View {
            run: Some(run),
            job,
            tree_focus: true,
            ..Default::default()
        }));
        let view = self.view.as_mut().unwrap();
        view.tree_scroll = tree_scroll;
        view.groups_default_open = self.detail.as_ref().is_some_and(|d| {
            d.jobs
                .iter()
                .any(|j| Some(j.key) == job && j.status.active())
        });
        self.log = None;
        self.error = None;
        if !self
            .pending
            .as_ref()
            .is_some_and(|r| matches!(r.read, Read::Summary) || r.read == Read::Detail(run))
        {
            self.pending = None;
        }
        if !restored {
            view.follow = false;
            view.selected_group = self
                .detail
                .as_ref()
                .and_then(|d| d.jobs.iter().find(|j| Some(j.key) == job))
                .and_then(|j| j.steps.first())
                .map(|s| GroupId::Step(s.number));
        }
        if let Some(job) = job {
            self.tree.selected = TreeTarget::Job(job);
        } else {
            self.tree.selected = TreeTarget::Attempt(run);
        }
        self.tree.reveal = true;
        self.next = None; // Metadata is useful without downloading any output.
    }
    pub fn wants(&self, read: Read) -> bool {
        match read {
            Read::Summary => true,
            Read::Detail(key) => {
                self.view.as_ref().is_some_and(|v| v.run == Some(key))
                    || (self.view.is_none() && self.prefetch_run == Some(key))
            }
            Read::Log(key) => self.view.as_ref().is_some_and(|v| v.job == Some(key)),
            Read::Report(key) => self.view.as_ref().is_some_and(|v| v.job == Some(key.job)),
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
            view.reading_input();
            view.requested_reveal = None;
            view.follow = false;
            view.read_direction = amount.signum() as i8;
            view.scroll.scroll(amount, view.len);
        }
    }
    pub fn toggle_group(&mut self, group: GroupId) {
        let Some(view) = &mut self.view else { return };
        view.reading_input();
        view.read_direction = 0;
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
        if matches!(group, GroupId::Line(_) | GroupId::StepLine(_, _)) {
            let output = view
                .output_pages
                .keys()
                .find(|output| match (output, group) {
                    (OutputId::Job, GroupId::Line(_)) => true,
                    (OutputId::Step { number, .. }, GroupId::StepLine(n, _)) => *number == n,
                    _ => false,
                })
                .copied();
            if let Some(output) = output
                && let Some(buffer) = view.output_pages.get_mut(&output)
            {
                if !open
                    && let Some(start) = buffer.seek_group(group)
                    && let Some(job) = view.job
                {
                    view.output_errors.remove(&output);
                    view.output_failed.remove(&output);
                    view.requested_reveal = Some(output);
                    self.next = Some(Read::Output(OutputRequest {
                        job,
                        output,
                        start,
                        expected: Some(buffer.first().token),
                        end: buffer.end_for(start),
                        refresh: false,
                    }));
                    self.pending = None;
                } else if open && buffer.seek.is_some_and(|(_, id)| id == group) {
                    buffer.seek = None;
                    view.requested_reveal = None;
                    self.pending = None;
                    self.next = None;
                }
            }
            return;
        }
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
            if !open && view.output_cold.contains_key(&output) {
                view.cache_demand = Some(output);
            } else if !open && eligible && !view.output_pages.contains_key(&output) {
                view.output_errors.remove(&output);
                view.output_failed.remove(&output);
                view.requested_reveal = Some(output);
                if let Some(job) = view.job {
                    self.next = Some(Read::Output(OutputRequest {
                        job,
                        output,
                        start: 0,
                        expected: None,
                        end: None,
                        refresh: false,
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
            view.reading_input();
            view.read_direction = 0;
            view.requested_reveal = None;
            view.reveal_output = None;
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
                    .chain(view.output_cold.keys())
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
                if view.selected_group.is_some() {
                    // An unavailable selected step must not follow another step.
                    None
                } else {
                    view.output_pages
                        .keys()
                        .rev()
                        .find(|o| view.groups.get(&o.group()) == Some(&true))
                        .copied()
                }
            });
            if let Some(output) = view.follow_output {
                view.open_tail(output);
                if view.output_cold.contains_key(&output) {
                    view.cache_demand = Some(output);
                    if let Some((_, row)) =
                        view.group_rows.iter().find(|(g, _)| *g == output.group())
                    {
                        view.scroll.top = *row;
                    }
                }
            }
            self.revision += 1;
        }
    }
    pub fn fold_loaded(&mut self, open: bool) {
        let Some(view) = &mut self.view else { return };
        view.reading_input();
        view.read_direction = 0;
        view.requested_reveal = None;
        view.reveal_output = None;
        if !open {
            if self
                .pending
                .as_ref()
                .is_some_and(|r| matches!(r.read, Read::Output(_)))
            {
                self.pending = None;
            }
            if matches!(self.next, Some(Read::Output(_))) {
                self.next = None;
            }
            for buffer in view.output_pages.values_mut() {
                buffer.seek = None;
            }
        }
        for (id, _) in &view.group_rows {
            view.groups.insert(
                *id,
                open && !matches!(id, GroupId::Step(_) | GroupId::Output),
            );
        }
        for (output, buffer) in &view.output_pages {
            view.groups.insert(output.group(), open);
            let (log, ids) = &buffer.composed;
            for group in &log.groups {
                view.groups.insert(output.line(ids[group.start]), open);
            }
        }
        for (output, cold) in &mut view.output_cold {
            view.groups.insert(output.group(), open);
            cold.fold = Some(open);
        }
        view.follow = false;
        self.revision += 1;
    }
    /// Read-only check matching `output_read()` to determine whether an immediate
    /// promotion or log-segment read is ready without mutating residency state.
    pub fn has_pending_output_read(&self) -> bool {
        let Some(view) = self.view.as_ref() else {
            return false;
        };
        if view.job.is_none() {
            return false;
        }
        let top = view.scroll.top;
        let bottom = top.saturating_add(view.scroll.height);
        let margin = view.scroll.height.max(1).saturating_mul(2);
        for (&output, buffer) in &view.output_pages {
            if !view.groups.get(&output.group()).copied().unwrap_or(false) {
                continue;
            }
            let (first, last) = view
                .output_ranges
                .get(&output)
                .copied()
                .unwrap_or((usize::MAX, 0));
            let near_head =
                view.read_direction < 0 && top <= first.saturating_add(margin) && bottom >= first;
            let near_tail = (view.read_direction > 0
                || (view.follow && view.follow_output == Some(output)))
                && bottom.saturating_add(margin) >= last
                && top <= last;
            let following = view.follow && view.follow_output == Some(output);
            if (near_head && buffer.can_promote_or_stop(true, &view.visible_lines, following))
                || (near_tail && buffer.can_promote_or_stop(false, &view.visible_lines, following))
            {
                return true;
            }
            if view.output_errors.contains_key(&output) || (buffer.stopped.is_some() && !near_head)
            {
                continue;
            }
            let start = if near_head && buffer.previous().is_some() {
                buffer.previous()
            } else if near_tail || buffer.prefetched.is_none() {
                buffer.next()
            } else {
                None
            };
            if let Some(start) = start
                && buffer
                    .prefetched
                    .as_ref()
                    .is_none_or(|page| page.start != start)
                && self.can_request_output(output)
            {
                return true;
            }
        }
        false
    }
    /// Fetch interest follows the independently scrolled viewport, not selection.
    pub fn output_read(&mut self) -> Option<Read> {
        let mut order = {
            let view = self.view.as_ref()?;
            let top = view.scroll.top;
            let bottom = top.saturating_add(view.scroll.height);
            let mut order = view
                .output_pages
                .keys()
                .copied()
                .map(|o| (o, self.can_request_output(o)))
                .collect::<Vec<_>>();
            order.sort_by_key(|(o, _)| {
                view.output_ranges
                    .get(o)
                    .is_none_or(|(a, b)| *a > bottom || *b < top)
            });
            order
        };
        let view = self.view.as_mut()?;
        let job = view.job?;
        let top = view.scroll.top;
        let bottom = top.saturating_add(view.scroll.height);
        let margin = view.scroll.height.max(1).saturating_mul(2);
        for (output, allowed) in order.drain(..) {
            if !view.groups.get(&output.group()).copied().unwrap_or(false) {
                continue;
            }
            let (first, last) = view
                .output_ranges
                .get(&output)
                .copied()
                .unwrap_or((usize::MAX, 0));
            let near_head =
                view.read_direction < 0 && top <= first.saturating_add(margin) && bottom >= first;
            let near_tail = (view.read_direction > 0
                || (view.follow && view.follow_output == Some(output)))
                && bottom.saturating_add(margin) >= last
                && top <= last;
            let buffer = view.output_pages.get_mut(&output).unwrap();
            let stopped = buffer.stopped.is_some();
            let following = view.follow && view.follow_output == Some(output);
            if (near_head && buffer.promote(true, &view.visible_lines, following))
                || (near_tail && buffer.promote(false, &view.visible_lines, following))
            {
                self.revision += 1;
                view.read_direction = 0;
                // A draw restores the typed top and recomputes boundary geometry
                // before another promotion can use it.
                return None;
            }
            if !stopped && buffer.stopped.is_some() {
                self.revision += 1;
                view.read_direction = 0;
                return None;
            }
            if !allowed
                || view.output_errors.contains_key(&output)
                || (buffer.stopped.is_some() && !near_head)
            {
                continue;
            }
            let start = if near_head && buffer.previous().is_some() {
                buffer.previous()
            } else if near_tail || buffer.prefetched.is_none() {
                buffer.next()
            } else {
                None
            };
            if let Some(start) = start
                && buffer
                    .prefetched
                    .as_ref()
                    .is_none_or(|page| page.start != start)
            {
                return Some(Read::Output(OutputRequest {
                    job,
                    output,
                    start,
                    expected: Some(buffer.first().token),
                    end: buffer.end_for(start),
                    refresh: false,
                }));
            }
        }
        None
    }
}
impl OutputId {
    pub fn owns(self, group: GroupId) -> bool {
        self.group() == group
            || match (self, group) {
                (Self::Job, GroupId::Line(_)) => true,
                (Self::Step { number, .. }, GroupId::StepLine(n, _)) => number == n,
                (output, GroupId::Boundary(other, _)) => output == other,
                _ => false,
            }
    }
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
