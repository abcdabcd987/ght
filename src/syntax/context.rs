//! Bounded, presentation-only preceding source context for syntax highlighting.
//! Never supplies review coordinates, comment anchors, or canonical diff text.
use crate::domain::{DiffLine, Side};
use std::sync::Arc;

/// Upper bound on a single source blob inspected for syntax warmup.
/// Oversized blobs skip warmup immediately to prioritize response speed.
pub const MAX_CONTEXT_BLOB_BYTES: usize = 2 * 1024 * 1024;
/// Upper bound on aggregate syntax warmup bytes retained across one PR.
pub const MAX_PR_CONTEXT_BYTES: usize = 4 * 1024 * 1024;
/// Lines longer than this are treated as minified/generated and excluded from warmup.
pub const MAX_WARMUP_LINE_BYTES: usize = 4_096;
/// Average line length threshold for detecting minified bundles in a warmup window.
const MAX_AVG_WARMUP_LINE_BYTES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextBudget {
    /// Max lines from line 1 to scan monotonically for exact state.
    pub exact_top_lines: usize,
    pub exact_top_bytes: usize,
    /// Max gap between two consecutive hunks to bridge without resetting state.
    pub max_bridge_lines: usize,
    pub max_bridge_bytes: usize,
    /// Fallback warmup window when inside a very long function/block in a huge file.
    pub fallback_window_lines: usize,
    pub fallback_window_bytes: usize,
    /// Extended lookback cap when searching upward for a top-level/method/delimiter anchor.
    pub max_anchor_lines: usize,
    pub max_anchor_bytes: usize,
    /// Aggregate warmup cap for one side of one file.
    pub max_file_warmup_lines: usize,
    pub max_file_warmup_bytes: usize,
}

impl ContextBudget {
    pub const fn single_file() -> Self {
        Self {
            exact_top_lines: 1_500,
            exact_top_bytes: 96 * 1024,
            max_bridge_lines: 400,
            max_bridge_bytes: 32 * 1024,
            fallback_window_lines: 160,
            fallback_window_bytes: 16 * 1024,
            max_anchor_lines: 600,
            max_anchor_bytes: 48 * 1024,
            max_file_warmup_lines: 2_500,
            max_file_warmup_bytes: 160 * 1024,
        }
    }

    pub const fn medium_pr() -> Self {
        Self {
            exact_top_lines: 600,
            exact_top_bytes: 48 * 1024,
            max_bridge_lines: 200,
            max_bridge_bytes: 16 * 1024,
            fallback_window_lines: 100,
            fallback_window_bytes: 12 * 1024,
            max_anchor_lines: 300,
            max_anchor_bytes: 24 * 1024,
            max_file_warmup_lines: 1_000,
            max_file_warmup_bytes: 64 * 1024,
        }
    }

    pub const fn big_pr() -> Self {
        Self {
            exact_top_lines: 200,
            exact_top_bytes: 16 * 1024,
            max_bridge_lines: 80,
            max_bridge_bytes: 8 * 1024,
            fallback_window_lines: 64,
            fallback_window_bytes: 8 * 1024,
            max_anchor_lines: 120,
            max_anchor_bytes: 12 * 1024,
            max_file_warmup_lines: 300,
            max_file_warmup_bytes: 24 * 1024,
        }
    }

    /// Adapt per-file warmup budgets to PR size so big diffs prioritize speed.
    pub fn for_pr(file_count: usize, total_diff_lines: usize) -> Self {
        if file_count > 80 || total_diff_lines > 15_000 {
            Self::big_pr()
        } else if file_count > 25 || total_diff_lines > 4_000 {
            Self::medium_pr()
        } else {
            Self::single_file()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileContext {
    pub old: SideContext,
    pub new: SideContext,
}

impl FileContext {
    pub fn is_empty(&self) -> bool {
        self.old.segments.is_empty() && self.new.segments.is_empty()
    }

    pub fn approx_bytes(&self) -> usize {
        let mut total = self.old.approx_bytes();
        for seg in &self.new.segments {
            total = total.saturating_add(std::mem::size_of::<ContextSegment>());
            let shared = self
                .old
                .segments
                .iter()
                .any(|old_seg| Arc::ptr_eq(&old_seg.lines, &seg.lines));
            if !shared {
                total = total.saturating_add(lines_approx_bytes(&seg.lines));
            }
        }
        total
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideContext {
    pub segments: Vec<ContextSegment>,
}

impl SideContext {
    pub fn segment_for(&self, target_line: u32) -> Option<&ContextSegment> {
        let index = self
            .segments
            .binary_search_by_key(&target_line, |s| s.target_line)
            .ok()?;
        Some(&self.segments[index])
    }

    pub fn approx_bytes(&self) -> usize {
        self.segments
            .iter()
            .map(|seg| std::mem::size_of::<ContextSegment>() + lines_approx_bytes(&seg.lines))
            .sum()
    }
}

fn lines_approx_bytes(lines: &[String]) -> usize {
    std::mem::size_of_val(lines) + lines.iter().map(String::len).sum::<usize>()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextSegment {
    /// 1-based line number of `lines[0]`.
    pub start_line: u32,
    /// 1-based line number where the target diff hunk begins.
    pub target_line: u32,
    /// When true, continues directly from the previous hunk without resetting ParseState.
    pub bridges_previous: bool,
    pub lines: Arc<[String]>,
}

/// Build bounded warmup segments for both sides of a changed file from exact source blobs.
pub fn build_file_context(
    path: &str,
    diff_lines: &[DiffLine],
    old_source: Option<&str>,
    new_source: Option<&str>,
    budget: &ContextBudget,
) -> FileContext {
    let old = old_source
        .filter(|s| !s.is_empty() && s.len() <= MAX_CONTEXT_BLOB_BYTES)
        .map(|source| {
            let hunks = side_hunks(diff_lines, Side::Left);
            build_side_context(path, &hunks, source, budget)
        })
        .unwrap_or_default();
    let mut new = new_source
        .filter(|s| !s.is_empty() && s.len() <= MAX_CONTEXT_BLOB_BYTES)
        .map(|source| {
            let hunks = side_hunks(diff_lines, Side::Right);
            build_side_context(path, &hunks, source, budget)
        })
        .unwrap_or_default();
    // Deduplicate identical warmup slices across old/new so RAM is halved and
    // the worker can clone warmed ParseState in O(1) via Arc::ptr_eq.
    for new_seg in &mut new.segments {
        if let Some(old_seg) = old.segments.iter().find(|old_seg| {
            old_seg.lines.len() == new_seg.lines.len() && old_seg.lines == new_seg.lines
        }) {
            new_seg.lines = Arc::clone(&old_seg.lines);
        }
    }
    FileContext { old, new }
}

/// Extract maximal sorted, contiguous 1-based line spans for one side from diff lines.
pub fn side_hunks(diff_lines: &[DiffLine], side: Side) -> Vec<(u32, u32)> {
    let mut spans: Vec<(u32, u32)> = Vec::new();
    let mut sorted = true;
    for line in diff_lines {
        let number = match side {
            Side::Left => line.old_line,
            Side::Right => line.new_line,
        };
        let Some(n) = number.filter(|&n| n > 0) else {
            continue;
        };
        if let Some((_, end)) = spans.last_mut() {
            if n == end.saturating_add(1) {
                *end = n;
                continue;
            }
            if n <= *end {
                sorted = false;
            }
        }
        spans.push((n, n));
    }
    if !sorted {
        spans.sort_unstable_by_key(|&(start, end)| (start, end));
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(spans.len());
        for (start, end) in spans {
            if let Some((_, prev_end)) = merged.last_mut()
                && start <= prev_end.saturating_add(1)
            {
                *prev_end = (*prev_end).max(end);
                continue;
            }
            merged.push((start, end));
        }
        return merged;
    }
    spans
}

pub fn build_side_context(
    path: &str,
    hunks: &[(u32, u32)],
    source: &str,
    budget: &ContextBudget,
) -> SideContext {
    if hunks.is_empty() || source.is_empty() || source.len() > MAX_CONTEXT_BLOB_BYTES {
        return SideContext::default();
    }
    let source_lines: Vec<&str> = source.lines().collect();
    if source_lines.is_empty() {
        return SideContext::default();
    }
    let family = SyntaxFamily::from_path(path);
    let mut segments = Vec::new();
    let mut prev_end: Option<u32> = None;
    let mut used_lines = 0usize;
    let mut used_bytes = 0usize;

    for &(start_line, end_line) in hunks {
        if start_line == 0 || start_line as usize > source_lines.len() {
            continue;
        }
        let target_idx = (start_line - 1) as usize;
        let remaining_lines = budget.max_file_warmup_lines.saturating_sub(used_lines);
        let remaining_bytes = budget.max_file_warmup_bytes.saturating_sub(used_bytes);

        if target_idx == 0 || remaining_lines == 0 || remaining_bytes == 0 {
            prev_end = Some(end_line);
            continue;
        }

        // Adjacent hunk: parser keeps its state across contiguous lines without warmup.
        if let Some(prev) = prev_end
            && start_line == prev.saturating_add(1)
        {
            prev_end = Some(end_line);
            continue;
        }

        // Case 1: Bridge a moderate gap directly from the previous hunk.
        if let Some(prev) = prev_end
            && start_line > prev.saturating_add(1)
        {
            let gap_start = prev as usize;
            if gap_start < target_idx {
                let gap = &source_lines[gap_start..target_idx];
                let gap_bytes = slice_bytes(gap);
                if gap.len() <= budget.max_bridge_lines.min(remaining_lines)
                    && gap_bytes <= budget.max_bridge_bytes.min(remaining_bytes)
                    && is_clean_slice(gap)
                {
                    used_lines += gap.len();
                    used_bytes += gap_bytes;
                    segments.push(ContextSegment {
                        start_line: gap_start as u32 + 1,
                        target_line: start_line,
                        bridges_previous: true,
                        lines: gap
                            .iter()
                            .map(|s| (*s).to_owned())
                            .collect::<Vec<_>>()
                            .into(),
                    });
                    prev_end = Some(end_line);
                    continue;
                }
            }
        }

        // Case 2: First hunk (or after no previous state) within exact-from-top budget.
        if prev_end.is_none() {
            let prefix = &source_lines[..target_idx];
            let prefix_bytes = slice_bytes(prefix);
            if prefix.len() <= budget.exact_top_lines.min(remaining_lines)
                && prefix_bytes <= budget.exact_top_bytes.min(remaining_bytes)
                && is_clean_slice(prefix)
            {
                used_lines += prefix.len();
                used_bytes += prefix_bytes;
                segments.push(ContextSegment {
                    start_line: 1,
                    target_line: start_line,
                    bridges_previous: false,
                    lines: prefix
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect::<Vec<_>>()
                        .into(),
                });
                prev_end = Some(end_line);
                continue;
            }
        }

        // Case 3: Deep hunk in a large file, huge gap, or earlier ultra-long line.
        // Never overlap an already-parsed previous hunk.
        let min_floor_idx = prev_end.map_or(0, |p| (p as usize).min(target_idx));
        if let Some(anchor_idx) = choose_anchor(
            &source_lines,
            min_floor_idx,
            target_idx,
            family,
            budget,
            remaining_lines,
            remaining_bytes,
        ) {
            let slice = &source_lines[anchor_idx..target_idx];
            let bytes = slice_bytes(slice);
            if !slice.is_empty()
                && slice.len() <= remaining_lines
                && bytes <= remaining_bytes
                && is_clean_slice(slice)
            {
                let bridges = prev_end.is_some_and(|p| anchor_idx == p as usize);
                used_lines += slice.len();
                used_bytes += bytes;
                segments.push(ContextSegment {
                    start_line: anchor_idx as u32 + 1,
                    target_line: start_line,
                    bridges_previous: bridges,
                    lines: slice
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect::<Vec<_>>()
                        .into(),
                });
            }
        }

        prev_end = Some(end_line);
    }

    SideContext { segments }
}

fn slice_bytes(lines: &[&str]) -> usize {
    lines.iter().map(|l| l.len().saturating_add(1)).sum()
}

fn is_clean_slice(lines: &[&str]) -> bool {
    if lines.is_empty() {
        return true;
    }
    let mut total = 0usize;
    let mut long_count = 0usize;
    for line in lines {
        if line.len() > MAX_WARMUP_LINE_BYTES {
            return false;
        }
        if line.len() > 512 {
            long_count += 1;
        }
        total = total.saturating_add(line.len());
    }
    if lines.len() >= 4 && total / lines.len() > MAX_AVG_WARMUP_LINE_BYTES {
        return false;
    }
    if lines.len() >= 8 && long_count * 5 > lines.len() {
        return false;
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyntaxFamily {
    CStyle {
        nested_comments: bool,
        backtick_strings: bool,
        backtick_escapes: bool,
        rust_raw_strings: bool,
    },
    PythonLike,
    Markdown,
    HtmlLike,
    Generic,
}

impl SyntaxFamily {
    fn from_path(path: &str) -> Self {
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "rs" => Self::CStyle {
                nested_comments: true,
                backtick_strings: false,
                backtick_escapes: false,
                rust_raw_strings: true,
            },
            "swift" | "kt" | "kts" => Self::CStyle {
                nested_comments: true,
                backtick_strings: false,
                backtick_escapes: false,
                rust_raw_strings: false,
            },
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Self::CStyle {
                nested_comments: false,
                backtick_strings: true,
                backtick_escapes: true,
                rust_raw_strings: false,
            },
            "go" => Self::CStyle {
                nested_comments: false,
                backtick_strings: true,
                backtick_escapes: false,
                rust_raw_strings: false,
            },
            "c" | "h" | "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" | "cu" | "cuh" | "java"
            | "cs" | "scala" | "php" | "css" | "scss" | "less" | "dart" | "m" | "mm" | "sql"
            | "proto" | "glsl" | "wgsl" | "hlsl" => Self::CStyle {
                nested_comments: false,
                backtick_strings: false,
                backtick_escapes: false,
                rust_raw_strings: false,
            },
            "py" | "pyi" | "pyx" | "toml" | "star" | "bzl" => Self::PythonLike,
            "md" | "markdown" | "mdx" => Self::Markdown,
            "html" | "htm" | "xml" | "svg" | "vue" | "svelte" | "astro" => Self::HtmlLike,
            _ => Self::Generic,
        }
    }
}

struct MultilineAnalysis {
    /// For each index `i` in `0..window.len()`, true if line `i` starts inside an
    /// active multiline construct (or before an unmatched closing delimiter).
    starts_inside: Vec<bool>,
    /// If `target_idx` (the line immediately after `window`) starts inside an unclosed
    /// multiline construct, the window-relative index of the opener that must be included.
    required_opener: Option<usize>,
    /// True when the opener itself is an exact self-contained context boundary
    /// (e.g. a Markdown code fence ```lang).
    exact_opener: bool,
}

fn choose_anchor(
    lines: &[&str],
    min_floor_idx: usize,
    target_idx: usize,
    family: SyntaxFamily,
    budget: &ContextBudget,
    remaining_lines: usize,
    remaining_bytes: usize,
) -> Option<usize> {
    let max_lines = budget.max_anchor_lines.min(remaining_lines);
    let max_bytes = budget.max_anchor_bytes.min(remaining_bytes);
    if max_lines == 0 || max_bytes == 0 || target_idx <= min_floor_idx {
        return None;
    }

    // Walk backward from target_idx to determine the clean lookback floor.
    let mut floor_idx = target_idx;
    let mut bytes = 0usize;
    while floor_idx > min_floor_idx && target_idx - floor_idx < max_lines {
        let candidate = lines[floor_idx - 1];
        if candidate.len() > MAX_WARMUP_LINE_BYTES {
            break;
        }
        let next_bytes = bytes.saturating_add(candidate.len().saturating_add(1));
        if next_bytes > max_bytes {
            break;
        }
        bytes = next_bytes;
        floor_idx -= 1;
    }
    if floor_idx == target_idx {
        return None;
    }

    // Reject minified files quickly before spending effort scanning anchors.
    let probe_start = target_idx.saturating_sub(32).max(floor_idx);
    if !is_clean_slice(&lines[probe_start..target_idx]) {
        return None;
    }

    let window = &lines[floor_idx..target_idx];
    let analysis = analyze_multiline(window, family, floor_idx > 0);

    if analysis.exact_opener
        && let Some(op) = analysis.required_opener
    {
        return Some(floor_idx + op);
    }

    let search_end = analysis
        .required_opener
        .map_or(window.len(), |op| op.saturating_add(1).min(window.len()));

    // 1. Prefer the nearest safe column-0 top-level declaration at or above search_end.
    if let Some(rel) = find_top_level_anchor(window, search_end, &analysis.starts_inside, family) {
        let rel = include_attached_prefix(window, rel, &analysis.starts_inside, family);
        return Some(floor_idx + rel);
    }

    // 2. Inside a very large impl/class/namespace: prefer the nearest safe low-indent method.
    if let Some(rel) = find_method_anchor(window, search_end, &analysis.starts_inside, family) {
        let rel = include_attached_prefix(window, rel, &analysis.starts_inside, family);
        return Some(floor_idx + rel);
    }

    // 3. If an enclosing multiline construct opened inside the window, include its opener.
    if let Some(op) = analysis.required_opener {
        let rel = include_attached_prefix(window, op, &analysis.starts_inside, family);
        return Some(floor_idx + rel);
    }

    // 4. Very long single function or unstructured block: pick the cleanest statement
    //    boundary within the bounded fallback window. Never fall back onto a line
    //    that starts inside a multiline construct.
    let fallback_lines = budget.fallback_window_lines.min(window.len());
    let fallback_bytes = budget.fallback_window_bytes.min(max_bytes);
    let mut fb_start = window.len();
    let mut fb_bytes = 0usize;
    while fb_start > 0 && window.len() - fb_start < fallback_lines {
        let next = fb_bytes.saturating_add(window[fb_start - 1].len().saturating_add(1));
        if next > fallback_bytes {
            break;
        }
        fb_bytes = next;
        fb_start -= 1;
    }
    if fb_start == window.len() {
        return None;
    }

    // Prefer a clean boundary in the upper half of the fallback window so the hunk
    // still receives generous preceding context.
    let fb_mid = fb_start + (window.len() - fb_start) / 2;
    let best = pick_clean_fallback(
        window,
        fb_start,
        fb_mid.max(fb_start + 1),
        &analysis.starts_inside,
    )
    .or_else(|| pick_clean_fallback(window, fb_start, window.len(), &analysis.starts_inside))
    .or_else(|| (fb_start..window.len()).find(|&i| !analysis.starts_inside[i]))?;
    Some(floor_idx + best)
}

fn analyze_multiline(window: &[&str], family: SyntaxFamily, truncated: bool) -> MultilineAnalysis {
    match family {
        SyntaxFamily::CStyle {
            nested_comments,
            backtick_strings,
            backtick_escapes,
            rust_raw_strings,
        } => analyze_c_comments(
            window,
            nested_comments,
            backtick_strings,
            backtick_escapes,
            rust_raw_strings,
            truncated,
        ),
        SyntaxFamily::PythonLike => analyze_triple_quotes(window, truncated),
        SyntaxFamily::Markdown => analyze_markdown_fences(window, truncated),
        SyntaxFamily::HtmlLike => analyze_html_blocks(window),
        SyntaxFamily::Generic => MultilineAnalysis {
            starts_inside: vec![false; window.len()],
            required_opener: None,
            exact_opener: false,
        },
    }
}

/// If `bytes[pos]` begins a valid Rust character literal (`'a'`, `'\n'`, `'\''`,
/// `'\x7f'`, `'\u{1f600}'`), return the byte index immediately after the closing `'`.
/// Returns `None` for lifetimes like `'a` or `'static`.
fn skip_rust_char_literal(bytes: &[u8], pos: usize) -> Option<usize> {
    if bytes.get(pos) != Some(&b'\'') {
        return None;
    }
    let next = *bytes.get(pos + 1)?;
    if next == b'\\' {
        let mut i = pos + 2;
        if i >= bytes.len() {
            return None;
        }
        // Scan up to 12 bytes for the closing single quote of an escape sequence.
        let limit = (i + 12).min(bytes.len());
        i += 1;
        while i < limit {
            if bytes[i] == b'\'' {
                return Some(i + 1);
            }
            if bytes[i].is_ascii_whitespace() {
                return None;
            }
            i += 1;
        }
        return None;
    }
    if next == b'\'' {
        return None;
    }
    // Single ASCII or UTF-8 scalar followed immediately by `'`.
    let ch_len = if next < 0x80 {
        1
    } else if next & 0xE0 == 0xC0 {
        2
    } else if next & 0xF0 == 0xE0 {
        3
    } else if next & 0xF8 == 0xF0 {
        4
    } else {
        return None;
    };
    if bytes.get(pos + 1 + ch_len) == Some(&b'\'') {
        Some(pos + 1 + ch_len + 1)
    } else {
        None
    }
}

/// Detect Rust raw string opener `r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#` at `bytes[pos]`.
/// Returns `(hash_count, byte_index_after_opening_quote)`.
fn match_rust_raw_string_open(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {
    if bytes.get(pos) != Some(&b'r') {
        return None;
    }
    // Preceding byte cannot be an identifier char except `b` or `c` (for `br#"` / `cr#"`).
    if pos > 0 {
        let prev = bytes[pos - 1];
        if prev == b'b' || prev == b'c' {
            if pos >= 2 && (bytes[pos - 2].is_ascii_alphanumeric() || bytes[pos - 2] == b'_') {
                return None;
            }
        } else if prev.is_ascii_alphanumeric() || prev == b'_' {
            return None;
        }
    }
    let mut i = pos + 1;
    let mut hashes = 0usize;
    while bytes.get(i) == Some(&b'#') {
        hashes += 1;
        i += 1;
    }
    if bytes.get(i) == Some(&b'"') {
        Some((hashes, i + 1))
    } else {
        None
    }
}

fn looks_like_backtick_closer(bytes: &[u8], pos: usize) -> bool {
    let after = bytes[pos + 1..]
        .iter()
        .find(|b| !b.is_ascii_whitespace())
        .copied();
    if !matches!(after, None | Some(b';' | b',' | b')' | b']' | b'}')) {
        return false;
    }
    // Tagged template literal (`sql\`...\``, `styled.div\`...\``, `tag()\`...\``).
    if pos > 0
        && matches!(
            bytes[pos - 1],
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'$' | b')' | b']'
        )
    {
        return false;
    }
    let Some(before_idx) = bytes[..pos].iter().rposition(|b| !b.is_ascii_whitespace()) else {
        return true;
    };
    if matches!(
        bytes[before_idx],
        b'=' | b'(' | b'[' | b'{' | b',' | b'+' | b':' | b'?' | b'!' | b'>'
    ) {
        return false;
    }
    let word_start = bytes[..=before_idx]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$'))
        .map_or(0, |idx| idx + 1);
    let word = &bytes[word_start..=before_idx];
    !matches!(
        word,
        b"return"
            | b"throw"
            | b"yield"
            | b"await"
            | b"default"
            | b"case"
            | b"else"
            | b"typeof"
            | b"void"
    )
}

fn analyze_c_comments(
    window: &[&str],
    nested: bool,
    backtick_strings: bool,
    backtick_escapes: bool,
    rust_raw_strings: bool,
    truncated: bool,
) -> MultilineAnalysis {
    let mut starts_inside = vec![false; window.len()];
    let mut depth = 0usize;
    let mut raw_hashes: Option<usize> = None;
    let mut in_backtick = false;
    let mut seen_backtick = false;
    let mut suspect_backtick_closer: Option<usize> = None;
    let mut opener: Option<usize> = None;
    let mut last_unmatched_close: Option<usize> = None;

    for (line_idx, line) in window.iter().enumerate() {
        if in_backtick
            && let Some(close_idx) = suspect_backtick_closer
            && !line.starts_with([' ', '\t'])
            && is_c_style_item(line)
        {
            for flag in &mut starts_inside[..=close_idx] {
                *flag = true;
            }
            for flag in &mut starts_inside[close_idx + 1..line_idx] {
                *flag = false;
            }
            in_backtick = false;
            opener = None;
            suspect_backtick_closer = None;
        }
        starts_inside[line_idx] = depth > 0 || raw_hashes.is_some() || in_backtick;
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_double = false;
        let mut in_single = false;

        while i < bytes.len() {
            if depth > 0 {
                if nested && bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    if depth == 0 {
                        opener = None;
                    }
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }
            if let Some(hashes) = raw_hashes {
                if bytes[i] == b'"'
                    && bytes
                        .get(i + 1..i + 1 + hashes)
                        .is_some_and(|s| s.iter().all(|&b| b == b'#'))
                {
                    raw_hashes = None;
                    opener = None;
                    i += 1 + hashes;
                    continue;
                }
                i += 1;
                continue;
            }
            if in_backtick {
                if backtick_escapes && bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'`' {
                    if let Some(close_idx) = suspect_backtick_closer
                        && !looks_like_backtick_closer(bytes, i)
                    {
                        for flag in &mut starts_inside[..=close_idx] {
                            *flag = true;
                        }
                        for flag in &mut starts_inside[close_idx + 1..=line_idx] {
                            *flag = false;
                        }
                        suspect_backtick_closer = None;
                        opener = Some(line_idx);
                    } else {
                        in_backtick = false;
                        opener = None;
                        suspect_backtick_closer = None;
                    }
                }
                i += 1;
                continue;
            }
            if in_double {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    in_double = false;
                }
                i += 1;
                continue;
            }
            if in_single {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'\'' {
                    in_single = false;
                }
                i += 1;
                continue;
            }
            if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
                break;
            }
            if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                if depth == 0 {
                    opener = Some(line_idx);
                }
                depth += 1;
                i += 2;
                continue;
            }
            if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                // Unmatched closer: everything above this line was inside a block comment.
                last_unmatched_close = Some(line_idx);
                i += 2;
                continue;
            }
            if rust_raw_strings && let Some((hashes, next_i)) = match_rust_raw_string_open(bytes, i)
            {
                raw_hashes = Some(hashes);
                opener = Some(line_idx);
                i = next_i;
                continue;
            }
            if backtick_strings && bytes[i] == b'`' {
                let is_suspect = truncated
                    && !seen_backtick
                    && !bytes[i + 1..].contains(&b'`')
                    && looks_like_backtick_closer(bytes, i);
                seen_backtick = true;
                in_backtick = true;
                opener = Some(line_idx);
                if is_suspect {
                    suspect_backtick_closer = Some(line_idx);
                }
                i += 1;
                continue;
            }
            if bytes[i] == b'"' {
                in_double = true;
            } else if bytes[i] == b'\'' {
                if nested {
                    if let Some(next_i) = skip_rust_char_literal(bytes, i) {
                        i = next_i;
                        continue;
                    }
                } else {
                    in_single = true;
                }
            }
            i += 1;
        }
    }

    if in_backtick && let Some(close_idx) = suspect_backtick_closer {
        for flag in &mut starts_inside[..=close_idx] {
            *flag = true;
        }
        for flag in &mut starts_inside[close_idx + 1..] {
            *flag = false;
        }
        in_backtick = false;
        opener = None;
    }

    if let Some(close) = last_unmatched_close {
        for flag in &mut starts_inside[..=close] {
            *flag = true;
        }
    }

    let in_multiline = depth > 0 || raw_hashes.is_some() || in_backtick;
    MultilineAnalysis {
        starts_inside,
        required_opener: if in_multiline { opener } else { None },
        exact_opener: false,
    }
}

fn is_python_code_statement(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("def ")
        || trimmed.starts_with("async def ")
        || trimmed.starts_with("class ")
        || trimmed.starts_with('@')
        || trimmed.starts_with("import ")
        || trimmed.starts_with("from ")
        || trimmed.starts_with("return ")
        || trimmed == "return"
        || trimmed.starts_with("if ")
        || trimmed.starts_with("elif ")
        || trimmed.starts_with("else:")
        || trimmed.starts_with("for ")
        || trimmed.starts_with("while ")
        || trimmed.starts_with("with ")
        || trimmed.starts_with("try:")
        || trimmed.starts_with("except")
        || trimmed.starts_with("finally:")
        || trimmed.starts_with("raise ")
        || trimmed.starts_with("assert ")
}

fn is_python_string_prefix(before: &[u8]) -> bool {
    let trimmed = before
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&[][..], |start| &before[start..]);
    (1..=2).contains(&trimmed.len())
        && trimmed
            .iter()
            .all(|b| matches!(b.to_ascii_lowercase(), b'r' | b'f' | b'b' | b'u'))
}

fn prev_nonblank_opens_python_string(window: &[&str], line_idx: usize) -> bool {
    for prev in window[..line_idx].iter().rev() {
        let trimmed = prev.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        return trimmed.ends_with([':', '=', '(', '[', '{', ',', '+', '\\']);
    }
    false
}

fn python_triple_quote_looks_like_opener(
    window: &[&str],
    line_idx: usize,
    bytes: &[u8],
    pos: usize,
) -> bool {
    let before = &bytes[..pos];
    let after = &bytes[pos + 3..];
    let after_trimmed = after
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&[][..], |p| &after[p..]);
    let has_trailing_text = !after_trimmed.is_empty() && after_trimmed[0] != b'#';
    let before_has_opener_token = is_python_string_prefix(before)
        || before
            .iter()
            .rposition(|b| !b.is_ascii_whitespace())
            .is_some_and(|p| matches!(bytes[p], b'=' | b'(' | b'[' | b'{' | b',' | b'+' | b':'));
    has_trailing_text
        || before_has_opener_token
        || prev_nonblank_opens_python_string(window, line_idx)
}

fn analyze_triple_quotes(window: &[&str], truncated: bool) -> MultilineAnalysis {
    let mut starts_inside = vec![false; window.len()];
    let mut active: Option<u8> = None; // b'"' or b'\''
    let mut opener: Option<usize> = None;
    let mut seen_any_triple = false;
    let mut seen_structural_before_triple = false;
    let mut suspect_first_closer: Option<usize> = None;

    for (line_idx, line) in window.iter().enumerate() {
        // If our truncated window started mid-docstring, the closing """ looks like an
        // opener until we hit Python code after it. Recover parity cleanly.
        if active.is_some()
            && let Some(close_idx) = suspect_first_closer
            && is_python_code_statement(line)
        {
            for flag in &mut starts_inside[..=close_idx] {
                *flag = true;
            }
            for flag in &mut starts_inside[close_idx + 1..line_idx] {
                *flag = false;
            }
            active = None;
            opener = None;
            suspect_first_closer = None;
        }
        starts_inside[line_idx] = active.is_some();
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut single_line_quote: Option<u8> = None;

        while i < bytes.len() {
            if let Some(q) = active {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q && bytes.get(i + 1) == Some(&q) && bytes.get(i + 2) == Some(&q) {
                    if let Some(close_idx) = suspect_first_closer
                        && python_triple_quote_looks_like_opener(window, line_idx, bytes, i)
                    {
                        for flag in &mut starts_inside[..=close_idx] {
                            *flag = true;
                        }
                        for flag in &mut starts_inside[close_idx + 1..=line_idx] {
                            *flag = false;
                        }
                        suspect_first_closer = None;
                        opener = Some(line_idx);
                    } else {
                        active = None;
                        opener = None;
                        suspect_first_closer = None;
                    }
                    i += 3;
                    continue;
                }
                i += 1;
                continue;
            }
            if let Some(q) = single_line_quote {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    single_line_quote = None;
                }
                i += 1;
                continue;
            }
            if bytes[i] == b'#' {
                break;
            }
            if (bytes[i] == b'"' || bytes[i] == b'\'')
                && bytes.get(i + 1) == Some(&bytes[i])
                && bytes.get(i + 2) == Some(&bytes[i])
            {
                let is_suspect = truncated
                    && !seen_any_triple
                    && !seen_structural_before_triple
                    && !python_triple_quote_looks_like_opener(window, line_idx, bytes, i);
                seen_any_triple = true;
                active = Some(bytes[i]);
                opener = Some(line_idx);
                if is_suspect {
                    suspect_first_closer = Some(line_idx);
                }
                i += 3;
                continue;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                single_line_quote = Some(bytes[i]);
            }
            i += 1;
        }
        if !seen_any_triple
            && (line.starts_with("def ")
                || line.starts_with("async def ")
                || line.starts_with("class ")
                || line.starts_with("import ")
                || line.starts_with("from "))
        {
            seen_structural_before_triple = true;
        }
    }

    // If a suspect bare closer in a truncated window remained unclosed to the end of
    // the window (e.g., docstring closed before ordinary statements in a long function),
    // treat it as a pre-window closer rather than anchoring on it and inverting highlighting.
    if active.is_some()
        && let Some(close_idx) = suspect_first_closer
    {
        for flag in &mut starts_inside[..=close_idx] {
            *flag = true;
        }
        for flag in &mut starts_inside[close_idx + 1..] {
            *flag = false;
        }
        active = None;
        opener = None;
    }

    MultilineAnalysis {
        starts_inside,
        required_opener: if active.is_some() { opener } else { None },
        exact_opener: false,
    }
}

fn is_markdown_heading_line(window: &[&str], line_idx: usize) -> bool {
    let line = window[line_idx];
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    (2..=6).contains(&hashes)
        && line.as_bytes().get(hashes) == Some(&b' ')
        && (line_idx == 0 || window[line_idx - 1].trim().is_empty())
}

fn analyze_markdown_fences(window: &[&str], truncated: bool) -> MultilineAnalysis {
    let mut starts_inside = vec![false; window.len()];
    // (fence_byte, fence_len, opener_idx, suspect_prewindow_closer)
    let mut open: Option<(u8, usize, usize, bool)> = None;
    let mut seen_any_fence = false;

    for (line_idx, line) in window.iter().enumerate() {
        if let Some((_, _, open_idx, true)) = open
            && is_markdown_heading_line(window, line_idx)
        {
            for flag in &mut starts_inside[..=open_idx] {
                *flag = true;
            }
            for flag in &mut starts_inside[open_idx + 1..=line_idx] {
                *flag = false;
            }
            open = None;
        }
        starts_inside[line_idx] = open.is_some();
        let leading = line.bytes().take_while(|&b| b == b' ').count();
        if leading > 3 {
            continue;
        }
        let rest = &line.as_bytes()[leading..];
        let Some(&ch) = rest.first().filter(|&&b| b == b'`' || b == b'~') else {
            continue;
        };
        let count = rest.iter().take_while(|&&b| b == ch).count();
        if count < 3 {
            continue;
        }
        let info = &rest[count..];
        let is_blank_info = info.iter().all(|b| b.is_ascii_whitespace());
        if let Some((open_ch, open_len, open_idx, suspect)) = open {
            if ch == open_ch && count >= open_len && is_blank_info {
                open = None;
            } else if suspect
                && ch == open_ch
                && count == open_len
                && !is_blank_info
                && (ch == b'~' || !info.contains(&b'`'))
            {
                // A same-length fence with an info string (e.g. ```python) cannot nest
                // inside a bare fence; the earlier bare fence was a pre-window closer.
                for flag in &mut starts_inside[..=open_idx] {
                    *flag = true;
                }
                for flag in &mut starts_inside[open_idx + 1..=line_idx] {
                    *flag = false;
                }
                open = Some((ch, count, line_idx, false));
            }
        } else if ch == b'~' || !info.contains(&b'`') {
            let suspect = truncated && !seen_any_fence && is_blank_info;
            seen_any_fence = true;
            open = Some((ch, count, line_idx, suspect));
        }
    }

    if let Some((_, _, open_idx, true)) = open {
        let preceded_by_code = open_idx > 0 && !window[open_idx - 1].trim().is_empty();
        if preceded_by_code {
            for flag in &mut starts_inside[..=open_idx] {
                *flag = true;
            }
            for flag in &mut starts_inside[open_idx + 1..] {
                *flag = false;
            }
            open = None;
        }
    }

    MultilineAnalysis {
        starts_inside,
        required_opener: open.map(|(_, _, idx, _)| idx),
        exact_opener: open.is_some_and(|(_, _, _, suspect)| !suspect),
    }
}

fn find_html_tag(haystack: &str, needle: &str) -> Option<usize> {
    let mut offset = 0usize;
    while let Some(rel) = haystack[offset..].find(needle) {
        let pos = offset + rel;
        let after = haystack.as_bytes().get(pos + needle.len()).copied();
        if matches!(
            after,
            None | Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')
        ) {
            return Some(pos);
        }
        offset = pos + needle.len();
    }
    None
}

fn analyze_html_blocks(window: &[&str]) -> MultilineAnalysis {
    let mut starts_inside = vec![false; window.len()];
    let mut in_comment = false;
    let mut active_tag: Option<&'static str> = None;
    let mut pending_open_tag: Option<&'static str> = None;
    let mut opener: Option<usize> = None;
    let mut last_unmatched_close: Option<usize> = None;

    for (line_idx, line) in window.iter().enumerate() {
        starts_inside[line_idx] = in_comment || active_tag.is_some() || pending_open_tag.is_some();
        let lower = line.to_ascii_lowercase();
        let mut rest = lower.as_str();
        while !rest.is_empty() {
            if let Some(tag) = pending_open_tag {
                if let Some(gt) = rest.find('>') {
                    let self_closing = rest[..gt].trim_end().ends_with('/');
                    pending_open_tag = None;
                    if self_closing {
                        opener = None;
                    } else {
                        active_tag = Some(tag);
                    }
                    rest = &rest[gt + 1..];
                } else {
                    break;
                }
            } else if in_comment {
                if let Some(pos) = rest.find("-->") {
                    in_comment = false;
                    opener = None;
                    rest = &rest[pos + 3..];
                } else {
                    break;
                }
            } else if let Some(tag) = active_tag {
                let close = if tag == "script" {
                    "</script"
                } else {
                    "</style"
                };
                if let Some(pos) = find_html_tag(rest, close) {
                    active_tag = None;
                    opener = None;
                    rest = &rest[pos + close.len()..];
                } else {
                    break;
                }
            } else {
                let c = rest.find("<!--");
                let c_close = rest.find("-->");
                let s = find_html_tag(rest, "<script");
                let s_close = find_html_tag(rest, "</script");
                let st = find_html_tag(rest, "<style");
                let st_close = find_html_tag(rest, "</style");
                match [
                    c.map(|p| (p, 0u8)),
                    s.map(|p| (p, 1)),
                    st.map(|p| (p, 2)),
                    c_close.map(|p| (p, 3)),
                    s_close.map(|p| (p, 4)),
                    st_close.map(|p| (p, 5)),
                ]
                .into_iter()
                .flatten()
                .min_by_key(|&(p, _)| p)
                {
                    Some((p, 0)) => {
                        in_comment = true;
                        opener = Some(line_idx);
                        rest = &rest[p + 4..];
                    }
                    Some((p, 1)) => {
                        pending_open_tag = Some("script");
                        opener = Some(line_idx);
                        rest = &rest[p + 7..];
                    }
                    Some((p, 2)) => {
                        pending_open_tag = Some("style");
                        opener = Some(line_idx);
                        rest = &rest[p + 6..];
                    }
                    Some((p, 3)) => {
                        last_unmatched_close = Some(line_idx);
                        rest = &rest[p + 3..];
                    }
                    Some((p, 4)) => {
                        last_unmatched_close = Some(line_idx);
                        rest = &rest[p + 8..];
                    }
                    Some((p, 5)) => {
                        last_unmatched_close = Some(line_idx);
                        rest = &rest[p + 7..];
                    }
                    _ => break,
                }
            }
        }
    }

    if let Some(close) = last_unmatched_close {
        for flag in &mut starts_inside[..=close] {
            *flag = true;
        }
    }

    let in_block = in_comment || active_tag.is_some() || pending_open_tag.is_some();
    MultilineAnalysis {
        starts_inside,
        required_opener: if in_block { opener } else { None },
        exact_opener: active_tag.is_some(),
    }
}

fn preceded_by_line_continuation(window: &[&str], idx: usize) -> bool {
    idx > 0 && window[idx - 1].trim_end().ends_with('\\')
}

fn indent_columns(line: &str) -> usize {
    line.bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .map(|b| if b == b'\t' { 4 } else { 1 })
        .sum()
}

fn find_top_level_anchor(
    window: &[&str],
    search_end: usize,
    starts_inside: &[bool],
    family: SyntaxFamily,
) -> Option<usize> {
    for i in (0..search_end).rev() {
        if starts_inside[i] || preceded_by_line_continuation(window, i) {
            continue;
        }
        let line = window[i];
        if line.is_empty() || line.starts_with([' ', '\t']) {
            continue;
        }
        if is_top_level_boundary(line, family) {
            return Some(i);
        }
    }
    None
}

fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn is_top_level_boundary(line: &str, family: SyntaxFamily) -> bool {
    match family {
        SyntaxFamily::Markdown => line.starts_with('#'),
        SyntaxFamily::PythonLike => {
            line.starts_with("def ")
                || line.starts_with("async def ")
                || line.starts_with("class ")
                || line.starts_with('[')
        }
        SyntaxFamily::HtmlLike => {
            starts_with_ignore_ascii_case(line, "<html")
                || starts_with_ignore_ascii_case(line, "<head")
                || starts_with_ignore_ascii_case(line, "<body")
                || starts_with_ignore_ascii_case(line, "<script")
                || starts_with_ignore_ascii_case(line, "<style")
                || starts_with_ignore_ascii_case(line, "<template")
                || starts_with_ignore_ascii_case(line, "<section")
                || starts_with_ignore_ascii_case(line, "<div")
                || starts_with_ignore_ascii_case(line, "<!doctype")
        }
        SyntaxFamily::CStyle { .. } => is_c_style_item(line),
        SyntaxFamily::Generic => {
            line.starts_with("fn ")
                || line.starts_with("def ")
                || line.starts_with("class ")
                || line.starts_with("module ")
                || line.starts_with("function ")
                || line.starts_with("func ")
                || line.starts_with("package ")
                || line.starts_with('[')
        }
    }
}

fn looks_like_function_signature(trimmed: &str) -> bool {
    let trimmed_end = trimmed.trim_end();
    if trimmed_end.ends_with(';') || trimmed_end.starts_with(['/', '#', '*', '{', '}', '[', '(']) {
        return false;
    }
    let Some(paren) = trimmed_end.find('(') else {
        return false;
    };
    let head = trimmed_end[..paren].trim_end();
    if head.is_empty() || head.contains('=') {
        return false;
    }
    let first_word = head.split_whitespace().next().unwrap_or("");
    if matches!(
        first_word,
        "if" | "else"
            | "for"
            | "while"
            | "switch"
            | "catch"
            | "return"
            | "throw"
            | "case"
            | "do"
            | "try"
            | "new"
            | "delete"
            | "sizeof"
            | "assert"
    ) {
        return false;
    }
    // Must end with `{` or `)` (or `const`/`noexcept`/`override`/`final`) to avoid function calls.
    trimmed_end.ends_with('{')
        || trimmed_end.ends_with(')')
        || trimmed_end.ends_with("const")
        || trimmed_end.ends_with("noexcept")
        || trimmed_end.ends_with("override")
}

fn is_c_style_item(trimmed: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "fn ",
        "pub fn ",
        "pub(crate) fn ",
        "pub(super) fn ",
        "pub(in ",
        "async fn ",
        "pub async fn ",
        "pub(crate) async fn ",
        "pub(super) async fn ",
        "const fn ",
        "pub const fn ",
        "pub(crate) const fn ",
        "pub(super) const fn ",
        "unsafe fn ",
        "pub unsafe fn ",
        "pub(crate) unsafe fn ",
        "pub(super) unsafe fn ",
        "extern ",
        "pub extern ",
        "impl ",
        "impl<",
        "unsafe impl ",
        "unsafe impl<",
        "struct ",
        "pub struct ",
        "pub(crate) struct ",
        "pub(super) struct ",
        "enum ",
        "pub enum ",
        "pub(crate) enum ",
        "pub(super) enum ",
        "trait ",
        "pub trait ",
        "pub(crate) trait ",
        "pub(super) trait ",
        "mod ",
        "pub mod ",
        "pub(crate) mod ",
        "macro_rules!",
        "const ",
        "pub const ",
        "pub(crate) const ",
        "static ",
        "pub static ",
        "pub(crate) static ",
        "type ",
        "pub type ",
        "pub(crate) type ",
        "function ",
        "async function ",
        "export ",
        "default ",
        "class ",
        "abstract class ",
        "interface ",
        "namespace ",
        "template<",
        "template <",
        "func ",
        "package ",
        "public ",
        "private ",
        "protected ",
        "internal ",
        "virtual ",
        "inline ",
        "constexpr ",
        "__global__ ",
        "__device__ ",
        "__host__ ",
        "#define ",
    ];
    PREFIXES.iter().any(|p| trimmed.starts_with(p))
        || (trimmed.contains(' ') && looks_like_function_signature(trimmed))
}

fn find_method_anchor(
    window: &[&str],
    search_end: usize,
    starts_inside: &[bool],
    family: SyntaxFamily,
) -> Option<usize> {
    if matches!(family, SyntaxFamily::Markdown | SyntaxFamily::HtmlLike) {
        return None;
    }
    for i in (0..search_end).rev() {
        if starts_inside[i] || preceded_by_line_continuation(window, i) {
            continue;
        }
        let line = window[i];
        let indent = indent_columns(line);
        if indent == 0 || indent > 8 {
            continue;
        }
        let trimmed = line.trim_start();
        let is_method = match family {
            SyntaxFamily::PythonLike => {
                trimmed.starts_with("def ")
                    || trimmed.starts_with("async def ")
                    || trimmed.starts_with("class ")
            }
            SyntaxFamily::CStyle { .. } => {
                trimmed.starts_with("fn ")
                    || trimmed.starts_with("pub fn ")
                    || trimmed.starts_with("pub(crate) fn ")
                    || trimmed.starts_with("pub(super) fn ")
                    || trimmed.starts_with("pub(in ")
                    || trimmed.starts_with("async fn ")
                    || trimmed.starts_with("pub async fn ")
                    || trimmed.starts_with("pub(crate) async fn ")
                    || trimmed.starts_with("pub(super) async fn ")
                    || trimmed.starts_with("const fn ")
                    || trimmed.starts_with("pub const fn ")
                    || trimmed.starts_with("pub(crate) const fn ")
                    || trimmed.starts_with("unsafe fn ")
                    || trimmed.starts_with("pub unsafe fn ")
                    || trimmed.starts_with("pub(crate) unsafe fn ")
                    || trimmed.starts_with("function ")
                    || trimmed.starts_with("async function ")
                    || trimmed.starts_with("async ")
                    || trimmed.starts_with("public ")
                    || trimmed.starts_with("private ")
                    || trimmed.starts_with("protected ")
                    || trimmed.starts_with("static ")
                    || trimmed.starts_with("virtual ")
                    || trimmed.starts_with("inline ")
                    || trimmed.starts_with("constexpr ")
                    || trimmed.starts_with("class ")
                    || trimmed.starts_with("struct ")
                    || trimmed.starts_with("enum ")
                    || trimmed.starts_with("impl ")
                    || trimmed.starts_with("impl<")
                    || trimmed.starts_with("unsafe impl ")
                    || trimmed.starts_with("unsafe impl<")
                    || (indent <= 4
                        && trimmed.ends_with('{')
                        && looks_like_function_signature(trimmed))
            }
            SyntaxFamily::Generic => {
                trimmed.starts_with("def ")
                    || trimmed.starts_with("fn ")
                    || trimmed.starts_with("function ")
                    || trimmed.starts_with("func ")
            }
            SyntaxFamily::Markdown | SyntaxFamily::HtmlLike => false,
        };
        if is_method {
            return Some(i);
        }
    }
    None
}

/// Include immediately contiguous attributes/decorators (`#[...]`, `@decorator`, `///`)
/// directly attached above a chosen declaration anchor.
fn include_attached_prefix(
    window: &[&str],
    mut idx: usize,
    starts_inside: &[bool],
    family: SyntaxFamily,
) -> usize {
    let base_indent = indent_columns(window[idx]);
    let mut steps = 0usize;
    while idx > 0 && steps < 12 {
        let prev = idx - 1;
        if starts_inside[prev] || preceded_by_line_continuation(window, prev) {
            break;
        }
        let line = window[prev];
        if line.trim().is_empty() || indent_columns(line) != base_indent {
            break;
        }
        let trimmed = line.trim_start();
        let attached = match family {
            SyntaxFamily::PythonLike => trimmed.starts_with('@'),
            SyntaxFamily::CStyle { .. } => {
                trimmed.starts_with("#[")
                    || trimmed.starts_with("@")
                    || trimmed.starts_with("///")
                    || trimmed.starts_with("template<")
                    || trimmed.starts_with("template <")
            }
            _ => false,
        };
        if !attached {
            break;
        }
        idx = prev;
        steps += 1;
    }
    idx
}

fn pick_clean_fallback(
    window: &[&str],
    start: usize,
    end: usize,
    starts_inside: &[bool],
) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for i in start..end.min(window.len()) {
        if starts_inside[i] || preceded_by_line_continuation(window, i) {
            continue;
        }
        let trimmed = window[i].trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let mut score = 0i32;
        if i == 0 || window[i - 1].trim().is_empty() {
            score += 40;
        }
        let indent = indent_columns(window[i]).min(32) as i32;
        score -= indent * 2;
        if is_continuation_start(trimmed) {
            score -= 60;
        }
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((i, score));
        }
    }
    best.map(|(idx, _)| idx)
}

fn is_continuation_start(trimmed: &str) -> bool {
    trimmed.starts_with(['}', ')', ']', '.', ',', '?', ':', '&', '|'])
        || trimmed.starts_with("else")
        || trimmed.starts_with("elif")
        || trimmed.starts_with("catch")
        || trimmed.starts_with("finally")
        || trimmed.starts_with("where ")
        || trimmed.starts_with("* ")
}

#[cfg(test)]
#[path = "../../tests/unit/syntax_context.rs"]
mod tests;
