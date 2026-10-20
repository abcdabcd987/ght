//! Terminal-independent review documents and source coordinates.
use anyhow::ensure;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    owner: String,
    name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionsTarget {
    pub run: u64,
    pub job: Option<u64>,
    pub attempt: Option<u64>,
    /// URL navigation context only; never a substitute for the run's head.
    pub pr_hint: Option<u64>,
}
/// Repository, canonical PR URL, or standalone read-only Actions URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub repo: Repo,
    pub pr: Option<u64>,
    pub actions: Option<ActionsTarget>,
}
impl FromStr for Target {
    type Err = anyhow::Error;
    fn from_str(input: &str) -> anyhow::Result<Self> {
        if !input.contains("://") {
            return Ok(Self {
                repo: input.parse()?,
                pr: None,
                actions: None,
            });
        }
        let url = url::Url::parse(input)?;
        ensure!(
            url.scheme() == "https"
                && url.host_str() == Some("github.com")
                && url.username().is_empty()
                && url.password().is_none()
                && url.port().is_none(),
            "expected a canonical https://github.com PR or Actions URL"
        );
        let parts: Vec<_> = url.path_segments().into_iter().flatten().collect();
        if parts.len() == 2 || (parts.len() == 3 && parts[2].is_empty()) {
            ensure!(
                url.query().is_none() && url.fragment().is_none(),
                "Repository URL cannot contain query or fragment"
            );
            return Ok(Self {
                repo: format!("{}/{}", parts[0], parts[1]).parse()?,
                pr: None,
                actions: None,
            });
        }
        fn positive(value: &str) -> anyhow::Result<u64> {
            ensure!(
                !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()),
                "expected a positive numeric identity"
            );
            let value: u64 = value.parse()?;
            ensure!(value > 0, "identity must be positive");
            Ok(value)
        }
        if parts.get(2) == Some(&"actions") {
            ensure!(
                parts.get(3) == Some(&"runs") && matches!(parts.len(), 5 | 7),
                "expected an Actions run or job URL"
            );
            let mut actions = ActionsTarget {
                run: positive(parts[4])?,
                job: None,
                attempt: None,
                pr_hint: None,
            };
            if parts.len() == 7 {
                match parts[5] {
                    "job" => actions.job = Some(positive(parts[6])?),
                    "attempts" => actions.attempt = Some(positive(parts[6])?),
                    _ => anyhow::bail!("expected an Actions job or attempt"),
                }
            }
            for (key, value) in url.query_pairs() {
                ensure!(
                    key == "pr" && actions.pr_hint.is_none(),
                    "unsupported or duplicate Actions URL query"
                );
                actions.pr_hint = Some(positive(&value)?);
            }
            return Ok(Self {
                repo: format!("{}/{}", parts[0], parts[1]).parse()?,
                pr: None,
                actions: Some(actions),
            });
        }
        ensure!(
            parts.len() >= 4
                && parts[2] == "pull"
                && !parts[3].is_empty()
                && parts[3].bytes().all(|b| b.is_ascii_digit()),
            "expected a GitHub PR number"
        );
        let number: u64 = parts[3].parse()?;
        ensure!(number > 0, "PR number must be positive");
        Ok(Self {
            repo: format!("{}/{}", parts[0], parts[1]).parse()?,
            pr: Some(number),
            actions: None,
        })
    }
}

impl FromStr for Repo {
    type Err = anyhow::Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (owner, name) = value
            .split_once('/')
            .ok_or_else(|| anyhow::anyhow!("use OWNER/REPO"))?;
        fn valid(part: &str) -> bool {
            !part.is_empty()
                && part.len() <= 100
                && part != "."
                && part != ".."
                && !part.starts_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        }
        anyhow::ensure!(
            valid(owner) && valid(name),
            "invalid repository; use OWNER/REPO"
        );
        Ok(Self {
            owner: owner.to_ascii_lowercase(),
            name: name.to_ascii_lowercase(),
        })
    }
}
impl Repo {
    pub fn owner(&self) -> &str {
        &self.owner
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for Repo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrSummary {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub head_sha: String,
    pub body: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PullRequest {
    pub summary: PrSummary,
    #[serde(default)]
    pub ci: Option<crate::ci::Summary>,
    #[serde(default)]
    pub context: PrContext,
    pub base_sha: String,
    pub files: Vec<ChangedFile>,
    pub discussion: Vec<DiscussionEntry>,
    #[serde(default)]
    pub discussion_state: DiscussionState,
    /// PR-wide notices (file coverage belongs to each ChangedFile).
    pub warnings: Vec<String>,
}
impl PullRequest {
    pub fn allows_review_anchor(&self, anchor: &LineAnchor) -> bool {
        anchor.head_sha == self.summary.head_sha
            && anchor.base_sha == self.base_sha
            && self.files.iter().any(|file| {
                file.path == anchor.path
                    && file
                        .review_lines
                        .as_deref()
                        .unwrap_or_else(|| {
                            if file.coverage == PatchCoverage::Complete {
                                &file.lines
                            } else {
                                &[]
                            }
                        })
                        .iter()
                        .any(|line| {
                            line_anchor_on_side(
                                &self.summary.head_sha,
                                &self.base_sha,
                                &file.path,
                                line,
                                anchor.side,
                            )
                            .as_ref()
                                == Some(anchor)
                        })
            })
    }
    pub fn unavailable_files(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.coverage.is_unavailable())
            .count()
    }
    pub fn coverage_summary(&self) -> Option<String> {
        let unavailable = self.unavailable_files();
        let renames = self
            .files
            .iter()
            .filter(|f| f.coverage == PatchCoverage::RenameMetadata)
            .count();
        if unavailable == 0 && renames == 0 {
            return None;
        }
        let (added, removed) = self
            .files
            .iter()
            .filter(|f| f.coverage.is_unavailable())
            .fold((0u64, 0u64), |(a, d), f| {
                (a.saturating_add(f.additions), d.saturating_add(f.deletions))
            });
        Some(format!(
            "Coverage: {unavailable} files unavailable (+{added} / -{removed} reported); {renames} renames report no textual edits."
        ))
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PrContext {
    pub state: PrState,
    pub base_branch: Option<String>,
    pub head_branch: Option<String>,
    pub changed_files: Option<u64>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrState {
    Open,
    Draft,
    Closed,
    Merged,
    #[default]
    Unknown,
}
impl PrState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "OPEN",
            Self::Draft => "DRAFT",
            Self::Closed => "CLOSED",
            Self::Merged => "MERGED",
            Self::Unknown => "PR",
        }
    }
    pub fn from_remote(state: Option<&str>, draft: bool, merged: bool) -> Self {
        if merged || state.is_some_and(|s| s.eq_ignore_ascii_case("merged")) {
            Self::Merged
        } else {
            match state {
                Some(s) if s.eq_ignore_ascii_case("open") => {
                    if draft {
                        Self::Draft
                    } else {
                        Self::Open
                    }
                }
                Some(s) if s.eq_ignore_ascii_case("closed") => Self::Closed,
                _ => Self::Unknown,
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub previous_path: Option<String>,
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
    pub patch: Option<String>,
    pub lines: Vec<DiffLine>,
    pub coverage: PatchCoverage,
    /// Local enrichment must never enlarge publication authority.
    /// None uses original lines only for Complete API patches; Some retains
    /// explicit canonical eligibility when display lines are enriched.
    #[serde(default)]
    pub review_lines: Option<Vec<DiffLine>>,
}
/// An absent patch is not evidence of binary or identical content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchCoverage {
    Complete,
    RenameMetadata,
    Missing,
    Invalid { reason: String },
    Local,
}
impl PatchCoverage {
    pub fn is_unavailable(&self) -> bool {
        matches!(self, Self::Missing | Self::Invalid { .. })
    }
    pub fn explanation(&self) -> String {
        match self {
            Self::Complete => "No textual changes in the returned patch.".into(),
            Self::RenameMetadata => "Rename metadata only; GitHub reports no textual line changes. File contents were not compared. No inline comment anchors.".into(),
            Self::Missing => "Patch unavailable: GitHub did not return it (the API does not identify why). Changes are not shown; inline commenting disabled.".into(),
            Self::Invalid { reason } => format!("Patch unavailable: {reason}. Changes are not shown; inline commenting disabled."),
            Self::Local => "Local Git source (read-only); inline publication is limited to original API anchors.".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineKind {
    Hunk,
    Context,
    Added,
    Removed,
    Meta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineAnchor {
    head_sha: String,
    base_sha: String,
    path: String,
    side: Side,
    line: u32,
}

impl LineAnchor {
    pub fn head_sha(&self) -> &str {
        &self.head_sha
    }
    pub fn base_sha(&self) -> &str {
        &self.base_sha
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn side(&self) -> Side {
        self.side
    }
    pub fn line(&self) -> u32 {
        self.line
    }
    pub fn comment(&self, body: String) -> ReviewComment {
        ReviewComment {
            path: self.path.clone(),
            side: self.side,
            line: self.line,
            body,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiscussionState {
    #[default]
    Loading,
    Complete,
    Partial,
}
/// Endpoint-qualified identity. IDs from different REST feeds can collide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ActivitySource {
    Conversation,
    Review,
    Inline,
}
/// Stable remote identity or an explicitly load-local navigation coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKey {
    Remote(ActivitySource, u64),
    Transient(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublishedReviewState {
    Approved,
    Commented,
    ChangesRequested,
    Dismissed,
    Pending,
    Unknown,
}
impl PublishedReviewState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Approved => "APPROVED",
            Self::Commented => "COMMENTED",
            Self::ChangesRequested => "CHANGES REQUESTED",
            Self::Dismissed => "DISMISSED",
            Self::Pending => "PENDING",
            Self::Unknown => "UNKNOWN REVIEW",
        }
    }
}
/// Remote display metadata, deliberately not a LineAnchor.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InlineLocation {
    /// Explicit REST review membership, for display grouping only.
    #[serde(default)]
    pub review_id: Option<u64>,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub side: Option<Side>,
    pub original_line: Option<u32>,
    pub in_reply_to: Option<u64>,
    /// Recorded GitHub comment context, never canonical review source.
    #[serde(default)]
    pub diff_hunk: Option<String>,
    #[serde(default)]
    pub thread: Option<Box<ThreadInfo>>,
}
/// Verified thread membership and snapshot, not publication authority.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThreadInfo {
    pub node_id: String,
    pub root_id: u64,
    pub head_sha: String,
    pub base_sha: String,
    pub path: Option<String>,
    pub side: Option<Side>,
    pub line: Option<u32>,
    pub outdated: Option<bool>,
    pub resolved: Option<bool>,
    pub can_resolve: Option<bool>,
    #[serde(default)]
    pub can_unresolve: Option<bool>,
}
impl ThreadInfo {
    pub fn current_location<'a>(&'a self, pr: &PullRequest) -> Option<(&'a str, Side, u32)> {
        if self.outdated != Some(false)
            || self.head_sha != pr.summary.head_sha
            || self.base_sha != pr.base_sha
        {
            return None;
        }
        Some((
            self.path.as_deref()?,
            self.side?,
            self.line.filter(|&n| n > 0)?,
        ))
    }
    /// Resolve only exact current source; historic original_line is never used.
    pub fn anchor(&self, pr: &PullRequest) -> Option<LineAnchor> {
        let (path, side, number) = self.current_location(pr)?;
        let file = pr.files.iter().find(|f| f.path == path)?;
        file.lines.iter().find_map(|line| {
            line_anchor_on_side(&pr.summary.head_sha, &pr.base_sha, path, line, side)
                .filter(|anchor| anchor.line() == number)
        })
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub enum DiscussionKind {
    #[default]
    Conversation,
    Review(PublishedReviewState),
    Inline(InlineLocation),
}
impl DiscussionKind {
    pub fn source(&self) -> ActivitySource {
        match self {
            Self::Conversation => ActivitySource::Conversation,
            Self::Review(_) => ActivitySource::Review,
            Self::Inline(_) => ActivitySource::Inline,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiscussionEntry {
    pub id: Option<u64>,
    pub author: String,
    pub body: String,
    pub kind: DiscussionKind,
    pub posted_at: Option<chrono::DateTime<chrono::Utc>>,
}
impl DiscussionEntry {
    pub fn key(&self, index: usize) -> ActivityKey {
        self.id.map_or(ActivityKey::Transient(index), |id| {
            ActivityKey::Remote(self.kind.source(), id)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewDecision {
    Comment,
    Approve,
    RequestChanges,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewComment {
    pub path: String,
    pub side: Side,
    pub line: u32,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submission {
    pub id: u64,
    pub url: String,
}

/// A payload checked against a loaded PR's source coordinates, never screen rows.
#[derive(Clone, Debug, Serialize)]
pub struct ReviewRequest {
    number: u64,
    head_sha: String,
    base_sha: String,
    body: String,
    decision: ReviewDecision,
    comments: Vec<ReviewComment>,
}

impl ReviewRequest {
    pub fn checked(
        pr: &PullRequest,
        head: &str,
        base: &str,
        body: String,
        decision: ReviewDecision,
        comments: Vec<(LineAnchor, String)>,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            head == pr.summary.head_sha,
            "draft belongs to an older head; preserve/export it before starting a new review"
        );
        anyhow::ensure!(
            base == pr.base_sha,
            "draft belongs to an older base; preserve/export it before starting a new review"
        );
        anyhow::ensure!(
            comments.len() <= 100,
            "prototype supports at most 100 staged comments per review"
        );
        let mut checked = Vec::new();
        for (anchor, text) in comments {
            anyhow::ensure!(!text.trim().is_empty(), "staged comment is empty");
            anyhow::ensure!(anchor.head_sha == head, "comment belongs to an older head");
            anyhow::ensure!(anchor.base_sha == base, "comment belongs to an older base");
            let present = pr.allows_review_anchor(&anchor);
            anyhow::ensure!(
                present,
                "comment anchor is not in the loaded patch: {}",
                anchor.path
            );
            checked.push(anchor.comment(text));
        }
        anyhow::ensure!(
            decision != ReviewDecision::Comment || !body.trim().is_empty() || !checked.is_empty(),
            "write a review message or stage an inline comment first"
        );
        anyhow::ensure!(
            decision != ReviewDecision::RequestChanges || !body.trim().is_empty(),
            "request changes needs a review message"
        );
        Ok(Self {
            number: pr.summary.number,
            head_sha: head.into(),
            base_sha: base.into(),
            body,
            decision,
            comments: checked,
        })
    }
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn head_sha(&self) -> &str {
        &self.head_sha
    }
    pub fn base_sha(&self) -> &str {
        &self.base_sha
    }
    pub fn body(&self) -> &str {
        &self.body
    }
    pub fn decision(&self) -> ReviewDecision {
        self.decision
    }
    pub fn comments(&self) -> &[ReviewComment] {
        &self.comments
    }
}

/// Parse GitHub's per-file unified patch, preserving source coordinates.
pub fn parse_patch(patch: &str) -> anyhow::Result<Vec<DiffLine>> {
    parse_patch_lines(patch, true).map(|(lines, _)| lines)
}

/// GitHub's recorded comment hunk may end early. This read-only parser shares
/// syntax/coordinate validation, but reports final incompleteness explicitly.
/// Canonical patch parsing above still rejects incomplete content.
pub(crate) fn parse_recorded_patch(patch: &str) -> anyhow::Result<(Vec<DiffLine>, bool)> {
    parse_patch_lines(patch, false)
}
fn parse_patch_lines(patch: &str, require_complete: bool) -> anyhow::Result<(Vec<DiffLine>, bool)> {
    let mut result = Vec::new();
    let (mut old, mut new, mut old_left, mut new_left) = (0u32, 0u32, 0u32, 0u32);
    let mut hunk = false;
    for text in patch.lines() {
        let (kind, old_line, new_line) = if text.starts_with("@@ ") {
            anyhow::ensure!(old_left == 0 && new_left == 0, "incomplete previous hunk");
            let mut parts = text.split_whitespace();
            anyhow::ensure!(parts.next() == Some("@@"), "invalid hunk");
            let parse_range = |value: Option<&str>, prefix: char| -> anyhow::Result<(u32, u32)> {
                let value = value
                    .and_then(|v| v.strip_prefix(prefix))
                    .ok_or_else(|| anyhow::anyhow!("invalid hunk range"))?;
                let (start, count) = value.split_once(',').unwrap_or((value, "1"));
                let start = start.parse()?;
                let count = count.parse()?;
                anyhow::ensure!(start > 0 || count == 0, "zero source line");
                Ok((start, count))
            };
            (old, old_left) = parse_range(parts.next(), '-')?;
            (new, new_left) = parse_range(parts.next(), '+')?;
            anyhow::ensure!(parts.next() == Some("@@"), "invalid hunk terminator");
            hunk = true;
            (LineKind::Hunk, None, None)
        } else if text == "\\ No newline at end of file" && hunk {
            (LineKind::Meta, None, None)
        } else {
            anyhow::ensure!(hunk, "patch content outside hunk");
            match text.as_bytes().first() {
                Some(b'+') => {
                    anyhow::ensure!(new_left > 0, "excess added line");
                    new_left -= 1;
                    let line = new;
                    new = new
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("source line overflow"))?;
                    (LineKind::Added, None, Some(line))
                }
                Some(b'-') => {
                    anyhow::ensure!(old_left > 0, "excess removed line");
                    old_left -= 1;
                    let line = old;
                    old = old
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("source line overflow"))?;
                    (LineKind::Removed, Some(line), None)
                }
                Some(b' ') => {
                    anyhow::ensure!(old_left > 0 && new_left > 0, "excess context line");
                    old_left -= 1;
                    new_left -= 1;
                    let coords = (LineKind::Context, Some(old), Some(new));
                    old = old
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("source line overflow"))?;
                    new = new
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("source line overflow"))?;
                    coords
                }
                _ => anyhow::bail!("invalid patch line"),
            }
        };
        result.push(DiffLine {
            kind,
            old_line,
            new_line,
            text: text.into(),
        });
    }
    let complete = old_left == 0 && new_left == 0;
    anyhow::ensure!(!require_complete || complete, "incomplete final hunk");
    Ok((result, complete))
}

/// No anchor exists for hunk headers, metadata, or missing content.
pub fn line_anchor(
    head_sha: &str,
    base_sha: &str,
    path: &str,
    line: &DiffLine,
) -> Option<LineAnchor> {
    let side = match line.kind {
        LineKind::Added | LineKind::Context => Side::Right,
        LineKind::Removed => Side::Left,
        _ => return None,
    };
    line_anchor_on_side(head_sha, base_sha, path, line, side)
}

pub fn line_anchor_on_side(
    head_sha: &str,
    base_sha: &str,
    path: &str,
    line: &DiffLine,
    side: Side,
) -> Option<LineAnchor> {
    let number = match (line.kind, side) {
        (LineKind::Context | LineKind::Removed, Side::Left) => line.old_line?,
        (LineKind::Context | LineKind::Added, Side::Right) => line.new_line?,
        _ => return None,
    };
    if number == 0 {
        return None;
    }
    Some(LineAnchor {
        head_sha: head_sha.into(),
        base_sha: base_sha.into(),
        path: path.into(),
        side,
        line: number,
    })
}

/// Repository/API text is data, never terminal controls. Preserve newlines/tabs.
pub fn safe_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/domain.rs"]
mod tests;
