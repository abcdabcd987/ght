//! One source-aware projection for both layouts and both file scopes.
use crate::{
    domain::*,
    preferences::{DiffLayout, Preferences},
    syntax::{HighlightedLine, Syntax},
    theme::{Theme, rgb},
};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

#[derive(Clone)]
pub struct Cell {
    pub text: String,
    pub kind: LineKind,
    pub anchor: LineAnchor,
    pub rich: std::sync::Arc<Line<'static>>,
    /// Index in the immutable accepted file snapshot, not a screen coordinate.
    pub(crate) source_index: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Description,
    Ci,
    Changes,
    Discussion,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Section(Section),
    File,
    Hunk,
    Gap { old: u32, new: u32 },
    Activity(ActivityKey),
    Thread(ActivityKey),
}
/// Display placement only; neither variant grants source authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPlacement {
    FullWidth,
    /// Inline discussion stays under the file bar, but is never a source row.
    SplitRight {
        file: usize,
    },
    /// Bit per supported description source ending on this visual line.
    ImageCaption(u8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewRail {
    None,
    Body,
    End,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityRow {
    Content,
    Controls,
    Notice,
}
/// The left column gets the floor half; one cell separates the two columns.
pub fn split_right_width(width: usize) -> usize {
    width.saturating_sub(width.saturating_sub(1) / 2 + 1)
}
pub struct DocRow {
    /// Original logical text and this visual fragment's byte range.
    pub(crate) copy_text: Option<(std::sync::Arc<str>, std::ops::Range<usize>)>,
    pub text: String,
    pub kind: LineKind,
    pub anchor: Option<LineAnchor>,
    pub left: Option<Cell>,
    pub right: Option<Cell>,
    pub rich: Option<Line<'static>>,
    pub file: Option<usize>,
    pub band: Option<Band>,
    pub statistics: Option<(u64, u64)>,
    pub gutter_digits: usize,
    pub placement: RowPlacement,
    /// Display-only grouping; individual activity bands still own every action.
    pub review_rail: ReviewRail,
    pub activity_role: ActivityRow,
}
impl DocRow {
    pub(crate) fn prose(line: Line<'static>) -> Self {
        Self {
            copy_text: None,
            text: line.to_string(),
            kind: LineKind::Meta,
            anchor: None,
            left: None,
            right: None,
            rich: Some(line),
            file: None,
            band: None,
            statistics: None,
            gutter_digits: 4,
            placement: RowPlacement::FullWidth,
            review_rail: ReviewRail::None,
            activity_role: ActivityRow::Content,
        }
    }
    fn divider(text: String, file: Option<usize>, band: Band) -> Self {
        let mut row = Self::prose(Line::raw(text));
        row.band = Some(band);
        row.file = file;
        row
    }
    pub fn is_divider(&self) -> bool {
        self.review_rail == ReviewRail::None
            && matches!(
                self.band,
                Some(Band::Section(_) | Band::File | Band::Activity(..) | Band::Thread(..))
            )
    }
    pub fn is_split_right(&self, layout: DiffLayout) -> bool {
        layout == DiffLayout::Split && matches!(self.placement, RowPlacement::SplitRight { .. })
    }
    /// The real file divider is already visible when it is the top row.
    pub fn pinned_file(&self) -> Option<usize> {
        if self.band == Some(Band::File) {
            return None;
        }
        match self.placement {
            RowPlacement::SplitRight { file } => Some(file),
            _ => self.file,
        }
    }
    pub fn unified_gutter(&self) -> String {
        let old = self
            .left
            .as_ref()
            .map(|c| c.anchor.line().to_string())
            .unwrap_or_default();
        let new = self
            .right
            .as_ref()
            .map(|c| c.anchor.line().to_string())
            .unwrap_or_default();
        let sign = match self.kind {
            LineKind::Added => '+',
            LineKind::Removed => '-',
            _ => ' ',
        };
        format!(
            "{old:>digits$} {new:>digits$}{sign} ",
            digits = self.gutter_digits
        )
    }
    pub fn width(&self, layout: DiffLayout) -> usize {
        if self.activity_role == ActivityRow::Notice {
            // Paint-time local-state diagnostics remain horizontally reachable.
            return 64;
        }
        if self.left.is_some() || self.right.is_some() {
            let code = self
                .left
                .iter()
                .chain(self.right.iter())
                .map(|c| unicode_width::UnicodeWidthStr::width(c.text.as_str()))
                .max()
                .unwrap_or(0);
            code + if layout == DiffLayout::Split {
                self.gutter_digits + 2
            } else {
                Line::raw(self.unified_gutter()).width()
            }
        } else {
            (if self.is_divider() {
                3
            } else if self.band.is_some() {
                2
            } else {
                0
            }) + self
                .statistics
                .map_or(0, |(a, d)| format!("+{a} −{d}").chars().count() + 2)
                + unicode_width::UnicodeWidthStr::width(self.text.as_str())
                + if self.review_rail == ReviewRail::None {
                    0
                } else {
                    3
                }
        }
    }
    pub fn selected_anchor(&self, layout: DiffLayout, side: Side) -> Option<&LineAnchor> {
        if layout == DiffLayout::Unified && self.kind != LineKind::Context {
            return self.anchor.as_ref();
        }
        match side {
            Side::Left => self.left.as_ref(),
            Side::Right => self.right.as_ref(),
        }
        .map(|c| &c.anchor)
    }
    /// A reading landmark is not an API-authorized comment anchor. Gap rows
    /// retain the following hunk's coordinates across context expansion.
    pub fn reading_position(&self, layout: DiffLayout, side: Side) -> Option<(Side, u32)> {
        self.selected_anchor(layout, side)
            .map(|anchor| (anchor.side(), anchor.line()))
            .or(match self.band {
                Some(Band::Gap { old, new }) => match side {
                    Side::Left if old > 0 => Some((Side::Left, old)),
                    _ if new > 0 => Some((Side::Right, new)),
                    _ => None,
                },
                _ => None,
            })
    }
    pub fn contains_anchor(&self, anchor: &LineAnchor) -> bool {
        self.anchor.as_ref() == Some(anchor)
            || self.left.as_ref().is_some_and(|c| &c.anchor == anchor)
            || self.right.as_ref().is_some_and(|c| &c.anchor == anchor)
    }
}
fn wrap_line(line: Line<'static>, width: usize) -> Vec<DocRow> {
    let text = line.to_string();
    if text.is_empty() {
        return vec![DocRow::prose(line)];
    }
    let mut offset = 0;
    let mut out = Vec::new();
    let original: std::sync::Arc<str> = text.as_str().into();
    for part in textwrap::wrap(&text, width.max(1)) {
        let start = offset + text[offset..].find(part.as_ref()).unwrap_or(0);
        let end = start + part.len();
        let mut span_start = 0;
        let mut spans = Vec::new();
        for span in &line.spans {
            let span_end = span_start + span.content.len();
            let a = start.max(span_start);
            let b = end.min(span_end);
            if a < b {
                spans.push(Span::styled(
                    span.content[a - span_start..b - span_start].to_string(),
                    line.style.patch(span.style),
                ));
            }
            span_start = span_end;
        }
        let mut row = DocRow::prose(Line::from(spans));
        row.copy_text = Some((original.clone(), start..end));
        out.push(row);
        offset = end;
    }
    out
}
fn prose(rows: &mut Vec<DocRow>, text: &str, width: usize) {
    for line in safe_text(text).lines() {
        rows.extend(wrap_line(Line::raw(line.to_string()), width));
    }
}
/// Shared safe prose projection. Remote Markdown never fetches or executes
/// content; callers retain their own identity and viewport landmarks.
pub(crate) fn prose_lines(
    text: &str,
    width: usize,
    rich: bool,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let mut rows = Vec::new();
    if rich {
        markdown(&mut rows, text, width, theme)
    } else {
        prose(&mut rows, text, width)
    }
    rows.into_iter()
        .map(|r| r.rich.unwrap_or_else(|| Line::raw(r.text)))
        .collect()
}
// Tables have a bounded readability budget independent of the 88-cell prose
// measure. The viewport clips/scrolls these complete rows, never rewraps them.
const TABLE_WIDTH: usize = 128;
#[derive(Clone)]
struct MarkdownStyles;
impl tui_markdown::StyleSheet for MarkdownStyles {
    fn image_alt(&self) -> markdown_core::style::Style {
        // As with table borders, strip this private marker in the adapter.
        use markdown_core::style::{Modifier, Style};
        Style::default().add_modifier(Modifier::DIM | Modifier::ITALIC | Modifier::SLOW_BLINK)
    }
    fn table_border(&self) -> markdown_core::style::Style {
        // The library exposes styled lines, not block identities. Mark only its
        // authored table borders at this adapter boundary; remove the marker
        // before producing any visible style. Remote text cannot set this bit.
        markdown_core::style::Style::default()
            .fg(markdown_core::style::Color::DarkGray)
            .add_modifier(markdown_core::style::Modifier::HIDDEN)
    }
}
fn markdown(rows: &mut Vec<DocRow>, text: &str, width: usize, theme: &Theme) {
    render_markdown(rows, text, width, theme, &[]);
}

fn render_markdown(
    rows: &mut Vec<DocRow>,
    text: &str,
    width: usize,
    theme: &Theme,
    sources: &[String],
) {
    let slot = |src: &str| {
        sources
            .iter()
            .position(|s| s == src.trim())
            .map_or(0, |i| 1u8 << i)
    };
    let input = safe_text(text);
    let options = pulldown_cmark::Options::ENABLE_TABLES
        | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
        | pulldown_cmark::Options::ENABLE_TASKLISTS;
    if pulldown_cmark::Parser::new_ext(&input, options).any(|e| {
        matches!(
            e,
            pulldown_cmark::Event::Html(_) | pulldown_cmark::Event::InlineHtml(_)
        )
    }) {
        // Convert mixed Markdown/HTML through real parsers. Fenced and inline
        // code is escaped by pulldown; html2text never executes or fetches content.
        let mut html = String::new();
        pulldown_cmark::html::push_html(
            &mut html,
            pulldown_cmark::Parser::new_ext(&input, options),
        );
        if let Ok(rendered) = html2text::config::rich()
            .empty_img_mode(html2text::config::ImageRenderMode::Replace("[img]"))
            .max_wrap_width(width.max(1))
            .min_wrap_width(24)
            .lines_from_read(html.as_bytes(), TABLE_WIDTH)
        {
            use html2text::render::RichAnnotation as A;
            for line in rendered {
                let mut slots = 0;
                let spans = line
                    .tagged_strings()
                    .map(|s| {
                        let mut style = Style::default();
                        for tag in &s.tag {
                            style = match tag {
                                A::Strong => style.add_modifier(Modifier::BOLD),
                                A::Emphasis => style.add_modifier(Modifier::ITALIC),
                                A::Strikeout => style.add_modifier(Modifier::CROSSED_OUT),
                                A::Code | A::Preformat(_) => style.bg(rgb(theme.panel)),
                                A::Image(src) => {
                                    slots |= slot(src);
                                    style.fg(rgb(theme.accent))
                                }
                                A::Link(_) => style.fg(rgb(theme.accent)),
                                _ => style,
                            };
                        }
                        // Entity decoding is another terminal-control boundary.
                        Span::styled(safe_text(&s.s), style)
                    })
                    .collect::<Vec<_>>();
                // html2text already wraps prose to max_wrap_width. Rewrapping
                // here would destroy wide tables and split their column rules.
                let mut row = DocRow::prose(Line::from(spans));
                if slots != 0 {
                    row.placement = RowPlacement::ImageCaption(slots);
                }
                rows.push(row);
            }
            return;
        }
        // A failed HTML layout retains visible raw content rather than omission.
        prose(rows, &input, width);
        return;
    }
    let mut images = pulldown_cmark::Parser::new_ext(&input, options).filter_map(|event| {
        if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image { dest_url, .. }) = event {
            Some(slot(&dest_url))
        } else {
            None
        }
    });
    let options = tui_markdown::Options::new(MarkdownStyles).table_width(TABLE_WIDTH as u16);
    let rendered = tui_markdown::from_str_with_options(&input, &options);
    for line in rendered.lines {
        let mut slots = 0;
        let table = line.spans.iter().any(|span| {
            span.style
                .add_modifier
                .contains(markdown_core::style::Modifier::HIDDEN)
        });
        let spans = line
            .spans
            .into_iter()
            .map(|span| {
                let source = line.style.patch(span.style);
                if !sources.is_empty()
                    && source
                        .add_modifier
                        .contains(markdown_core::style::Modifier::SLOW_BLINK)
                    && span.content.trim_end() == "[img]"
                {
                    slots |= images.next().unwrap_or(0);
                }
                // Adapter between the Markdown library's ratatui-core and our pinned
                // textarea-compatible Ratatui. Keep decorations, use our RGB palette.
                let mut style = Style::default()
                    .add_modifier(
                        Modifier::from_bits_truncate(source.add_modifier.bits())
                            .difference(Modifier::HIDDEN | Modifier::SLOW_BLINK),
                    )
                    .remove_modifier(
                        Modifier::from_bits_truncate(source.sub_modifier.bits())
                            .difference(Modifier::HIDDEN),
                    );
                if let Some(color) = source.fg {
                    style = style.fg(rgb(match color {
                        markdown_core::style::Color::DarkGray
                        | markdown_core::style::Color::Gray => theme.muted,
                        _ => theme.accent,
                    }));
                }
                if source.bg.is_some() {
                    style = style.bg(rgb(theme.panel));
                }
                Span::styled(safe_text(&span.content), style)
            })
            .collect::<Vec<_>>();
        let line = Line::from(spans);
        if table {
            rows.push(DocRow::prose(line));
        } else {
            rows.extend(wrap_line(line, width));
        }
        if slots != 0
            && let Some(row) = rows.last_mut()
        {
            row.placement = RowPlacement::ImageCaption(slots);
        }
    }
}
fn cell(
    pr: &PullRequest,
    path: &str,
    line: &DiffLine,
    source_index: usize,
    side: Side,
    rich: Option<&std::sync::Arc<Line<'static>>>,
) -> Option<Cell> {
    let anchor = line_anchor_on_side(&pr.summary.head_sha, &pr.base_sha, path, line, side)?;
    let text = safe_text(line.text.get(1..).unwrap_or("")).replace('\t', "    ");
    Some(Cell {
        source_index,
        rich: rich
            .cloned()
            .unwrap_or_else(|| std::sync::Arc::new(Line::raw(text.clone()))),
        text,
        kind: line.kind,
        anchor,
    })
}
fn diff_row(
    pr: &PullRequest,
    index: usize,
    source_index: usize,
    styled: &HighlightedLine,
) -> DocRow {
    let line = &pr.files[index].lines[source_index];
    let path = &pr.files[index].path;
    let old = line.old_line.map(|n| n.to_string()).unwrap_or_default();
    let new = line.new_line.map(|n| n.to_string()).unwrap_or_default();
    DocRow {
        copy_text: None,
        text: format!(
            "{old:>5} {new:>5} │ {}",
            safe_text(&line.text).replace('\t', "    ")
        ),
        kind: line.kind,
        anchor: line_anchor(&pr.summary.head_sha, &pr.base_sha, path, line),
        left: cell(
            pr,
            path,
            line,
            source_index,
            Side::Left,
            styled.left.as_ref(),
        ),
        right: cell(
            pr,
            path,
            line,
            source_index,
            Side::Right,
            styled.right.as_ref(),
        ),
        rich: None,
        file: Some(index),
        band: if line.kind == LineKind::Hunk {
            Some(Band::Hunk)
        } else {
            None
        },
        statistics: None,
        gutter_digits: 4,
        placement: RowPlacement::FullWidth,
        review_rail: ReviewRail::None,
        activity_role: ActivityRow::Content,
    }
}
/// Hunk ranges describe omitted context, never commentable source cells.
fn hunk_gap(text: &str, previous: &mut (u32, u32)) -> Option<(String, Band)> {
    let mut parts = text.split_whitespace();
    if parts.next()? != "@@" {
        return None;
    }
    let range = |part: &str, sign| -> Option<(u32, u32)> {
        let text = part.strip_prefix(sign)?;
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let (old, count_old) = range(parts.next()?, '-')?;
    let (new, count_new) = range(parts.next()?, '+')?;
    let old_gap = old
        .saturating_sub(u32::from(count_old > 0))
        .saturating_sub(previous.0);
    let new_gap = new
        .saturating_sub(u32::from(count_new > 0))
        .saturating_sub(previous.1);
    *previous = (
        old.saturating_add(count_old)
            .saturating_sub(u32::from(count_old > 0)),
        new.saturating_add(count_new)
            .saturating_sub(u32::from(count_new > 0)),
    );
    if old_gap == 0 && new_gap == 0 {
        None
    } else if old_gap == new_gap {
        Some((
            format!("⋯ {old_gap} unchanged lines ⋯"),
            Band::Gap { old, new },
        ))
    } else {
        Some((
            format!("⋯ omitted context: {old_gap} old / {new_gap} new lines ⋯"),
            Band::Gap { old, new },
        ))
    }
}
pub fn build(
    pr: &PullRequest,
    selected: usize,
    prefs: &Preferences,
    width: usize,
    theme: &Theme,
    syntax: &mut Syntax,
) -> Vec<DocRow> {
    build_folded(
        pr,
        selected,
        prefs,
        width,
        theme,
        syntax,
        &Default::default(),
    )
}
pub fn build_folded(
    pr: &PullRequest,
    selected: usize,
    prefs: &Preferences,
    width: usize,
    theme: &Theme,
    syntax: &mut Syntax,
    folded: &std::collections::BTreeSet<String>,
) -> Vec<DocRow> {
    // Keep prose's reading measure independent of the available pane width.
    // A split comment uses the real right column, not half the capped measure.
    let thread_width = if prefs.layout == DiffLayout::Split {
        split_right_width(width)
    } else {
        width
    }
    .clamp(1, 88);
    let width = width.clamp(1, 88);
    let mut rows = Vec::new();
    rows.push(DocRow::divider(
        format!("DESCRIPTION · @{}", safe_text(&pr.summary.author)),
        None,
        Band::Section(Section::Description),
    ));
    if prefs.markdown {
        render_markdown(
            &mut rows,
            &pr.summary.body,
            width,
            theme,
            &crate::description::references(&pr.summary.body),
        );
    } else {
        prose(&mut rows, &pr.summary.body, width);
    }
    for warning in &pr.warnings {
        prose(&mut rows, &format!("NOTICE: {warning}"), width);
    }
    if let Some(ci) = &pr.ci {
        rows.extend(ci_rows(ci, width, theme));
    } else {
        rows.extend(ci_rows(&crate::ci::Summary::default(), width, theme));
    }
    // Put secondary discussion after changes: arriving comments cannot push the
    // diff away from the cursor, and the initial reading path stays short.
    rows.push(DocRow::divider(
        format!(
            "CHANGES · {} · {:?}",
            if prefs.all_files {
                "all files"
            } else {
                "selected file"
            },
            prefs.layout
        ),
        None,
        Band::Section(Section::Changes),
    ));
    if let Some(summary) = pr.coverage_summary() {
        let mut line = Line::raw(summary);
        line.spans.extend(
            crate::shortcuts::hints(theme, " ! marks unavailable patches; `i` details.").spans,
        );
        rows.extend(wrap_line(line, width));
    }
    let indices = if prefs.all_files {
        if prefs.tree {
            crate::sidebar::files(&pr.files, true, &Default::default())
                .iter()
                .filter_map(|e| e.file())
                .collect()
        } else {
            (0..pr.files.len()).collect::<Vec<_>>()
        }
    } else {
        vec![selected]
    };
    // Index only loaded thread destinations, not every source line. Matching
    // actual source cells below qualifies coordinates without widening authority.
    let thread_groups = crate::activity::threads(&pr.discussion);
    let mut threads = std::collections::BTreeMap::<
        &str,
        std::collections::BTreeMap<(Side, u32), Vec<&crate::activity::Thread>>,
    >::new();
    let mut seen = std::collections::BTreeSet::new();
    if prefs.show_comments {
        for group in &thread_groups {
            if let Some(id) = pr.discussion[group.root].id
                && seen.insert(id)
                && let Some((path, side, line)) = group.indices().find_map(|i| {
                    let DiscussionKind::Inline(location) = &pr.discussion[i].kind else {
                        return None;
                    };
                    location.thread.as_ref()?.current_location(pr)
                })
            {
                threads
                    .entry(path)
                    .or_default()
                    .entry((side, line))
                    .or_default()
                    .push(group);
            }
        }
    }
    for index in indices {
        let Some(file) = pr.files.get(index) else {
            continue;
        };
        let file_start = rows.len();
        let mut header = DocRow::divider(
            format!(
                "{}  [{}]{}",
                safe_text(&file.path),
                crate::sidebar::status(&file.status),
                if file.coverage.is_unavailable() {
                    " · ! patch unavailable"
                } else if file.coverage == PatchCoverage::Local {
                    " · local Git · read-only"
                } else {
                    ""
                }
            ),
            Some(index),
            Band::File,
        );
        header.statistics = Some((file.additions, file.deletions));
        if folded.contains(&file.path) {
            header.text.push_str(" · folded");
        }
        rows.push(header);
        if folded.contains(&file.path) {
            continue;
        }
        if let Some(previous) = &file.previous_path {
            let start = rows.len();
            prose(
                &mut rows,
                &format!("Renamed from: {}", safe_text(previous)),
                width,
            );
            for row in &mut rows[start..] {
                row.file = Some(index);
            }
        }
        let digits = file
            .lines
            .iter()
            .flat_map(|l| [l.old_line, l.new_line])
            .flatten()
            .max()
            .unwrap_or(1)
            .to_string()
            .len()
            .max(4);
        let mut previous = (0, 0);
        let styled = syntax.file(file, theme);
        if file.lines.is_empty() {
            let start = rows.len();
            prose(&mut rows, &file.coverage.explanation(), width);
            for row in &mut rows[start..] {
                row.file = Some(index);
            }
        }
        let mut i = 0;
        while i < file.lines.len() {
            let line = &file.lines[i];
            if line.kind == LineKind::Hunk {
                if let Some((gap, band)) = hunk_gap(&line.text, &mut previous) {
                    let mut row = DocRow::prose(Line::raw(gap));
                    row.band = Some(band);
                    row.file = Some(index);
                    rows.push(row);
                }
                let mut row = diff_row(pr, index, i, &styled[i]);
                row.text = safe_text(&line.text);
                rows.push(row);
                i += 1;
                continue;
            }
            if prefs.layout == DiffLayout::Split
                && matches!(line.kind, LineKind::Removed | LineKind::Added)
            {
                let mut left = Vec::new();
                let mut right = Vec::new();
                while i < file.lines.len()
                    && matches!(file.lines[i].kind, LineKind::Removed | LineKind::Added)
                {
                    let l = &file.lines[i];
                    if l.kind == LineKind::Removed {
                        left.push(i);
                    } else {
                        right.push(i);
                    }
                    i += 1;
                }
                for n in 0..left.len().max(right.len()) {
                    let source = *right.get(n).or(left.get(n)).unwrap();
                    let mut row = diff_row(pr, index, source, &styled[source]);
                    row.left = left.get(n).and_then(|&i| {
                        cell(
                            pr,
                            &file.path,
                            &file.lines[i],
                            i,
                            Side::Left,
                            styled[i].left.as_ref(),
                        )
                    });
                    row.right = right.get(n).and_then(|&i| {
                        cell(
                            pr,
                            &file.path,
                            &file.lines[i],
                            i,
                            Side::Right,
                            styled[i].right.as_ref(),
                        )
                    });
                    row.text = format!(
                        "{} {}",
                        row.left.as_ref().map_or("", |c| &c.text),
                        row.right.as_ref().map_or("", |c| &c.text)
                    );
                    rows.push(row);
                }
            } else {
                rows.push(diff_row(pr, index, i, &styled[i]));
                i += 1;
            }
        }
        for row in &mut rows[file_start..] {
            row.gutter_digits = digits;
        }
        if let Some(destinations) = threads.get(file.path.as_str()) {
            let source_rows = rows.split_off(file_start + 1);
            for row in source_rows {
                let comments: Vec<_> = [row.left.as_ref(), row.right.as_ref()]
                    .into_iter()
                    .flatten()
                    .filter_map(|cell| destinations.get(&(cell.anchor.side(), cell.anchor.line())))
                    .flatten()
                    .copied()
                    .collect();
                rows.push(row);
                for group in comments {
                    let thread_start = rows.len();
                    activity_thread(
                        &mut rows,
                        group,
                        pr,
                        theme,
                        thread_width,
                        prefs.markdown,
                        ThreadPresentation::Source,
                    );
                    for row in &mut rows[thread_start..] {
                        row.placement = RowPlacement::SplitRight { file: index };
                    }
                }
            }
        }
    }
    if pr.files.is_empty() {
        prose(&mut rows, "No changed files loaded yet.", width);
    }
    rows.push(DocRow::divider(
        "ACTIVITY · comments, reviews & inline discussion".into(),
        None,
        Band::Section(Section::Discussion),
    ));
    prose(
        &mut rows,
        match pr.discussion_state {
            DiscussionState::Loading if !pr.discussion.is_empty() => {
                "Refreshing activity… Showing previous entries until the update arrives."
            }
            DiscussionState::Loading => "Loading activity… Available entries appear below.",
            DiscussionState::Partial => "PARTIAL activity · some feeds are unavailable or limited.",
            DiscussionState::Complete => {
                "Local time · reviews and inline reply threads · not the complete GitHub event timeline."
            }
        },
        width,
    );
    for warning in pr.warnings.iter().filter(|w| w.contains("discussion")) {
        prose(&mut rows, &format!("! {warning}"), width);
    }
    if pr.discussion.is_empty() && pr.discussion_state == DiscussionState::Complete {
        prose(
            &mut rows,
            "No comments or reviews in the available feeds.",
            width,
        );
    }
    for block in crate::activity::blocks(&pr.discussion, pr.discussion_state) {
        if let crate::activity::Block::Thread(thread) = &block {
            rows.push(DocRow::prose(Line::raw("")));
            activity_thread(
                &mut rows,
                thread,
                pr,
                theme,
                width,
                prefs.markdown,
                ThreadPresentation::Standalone,
            );
            continue;
        }
        let (index, threads) = match &block {
            crate::activity::Block::Activity(index) => (*index, &[][..]),
            crate::activity::Block::Review { entry, threads } => (*entry, threads.as_slice()),
            crate::activity::Block::Thread(_) => unreachable!(),
        };
        let entry = &pr.discussion[index];
        rows.push(DocRow::prose(Line::raw("")));
        let header = activity_heading(entry, theme);
        let mut band = DocRow::divider(header.to_string(), None, Band::Activity(entry.key(index)));
        band.rich = Some(header);
        rows.push(band);
        let body_start = rows.len();
        let body_width = if threads.is_empty() {
            width
        } else {
            width.saturating_sub(3)
        };
        if !entry.body.trim().is_empty() || threads.is_empty() {
            activity_body(
                &mut rows,
                entry,
                pr,
                theme,
                body_width,
                prefs.markdown,
                false,
            );
        } else {
            activity_actions(&mut rows, entry, pr, theme, body_width);
        }
        for thread in threads {
            rows.push(DocRow::prose(Line::raw("")));
            activity_thread(
                &mut rows,
                thread,
                pr,
                theme,
                body_width,
                prefs.markdown,
                ThreadPresentation::Review,
            );
        }
        if !threads.is_empty() {
            for row in &mut rows[body_start..] {
                row.review_rail = ReviewRail::Body;
            }
            let mut end = DocRow::prose(Line::raw(""));
            end.review_rail = ReviewRail::End;
            rows.push(end);
        }
    }
    rows
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThreadPresentation {
    Review,
    Standalone,
    Source,
}
fn activity_thread(
    rows: &mut Vec<DocRow>,
    thread: &crate::activity::Thread,
    pr: &PullRequest,
    theme: &Theme,
    width: usize,
    rich: bool,
    presentation: ThreadPresentation,
) {
    for (position, index) in thread.indices().enumerate() {
        let entry = &pr.discussion[index];
        let reply = position > 0;
        let DiscussionKind::Inline(location) = &entry.kind else {
            unreachable!()
        };
        let header = if reply {
            Line::from(vec![
                Span::styled(
                    format!("↳ @{} · Reply", crate::activity::label(&entry.author)),
                    Style::default()
                        .fg(rgb(theme.fg))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(
                        " · {}{}",
                        crate::activity::date(entry),
                        entry.id.map_or_else(String::new, |id| format!(" · #{id}"))
                    ),
                    Style::default().fg(rgb(theme.muted)),
                ),
            ])
        } else if presentation == ThreadPresentation::Review {
            let mut header = Line::from(vec![
                Span::styled(
                    crate::activity::inline_location(location, false),
                    Style::default()
                        .fg(rgb(theme.fg))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" · @{}", crate::activity::label(&entry.author)),
                    Style::default().fg(rgb(theme.muted)),
                ),
            ]);
            if let Some(info) = &location.thread {
                header.spans.push(Span::styled(
                    match info.resolved {
                        Some(true) => " · Resolved",
                        Some(false) => " · Unresolved",
                        None => " · Resolution unknown",
                    },
                    Style::default().fg(rgb(theme.muted)),
                ));
            }
            header
        } else {
            activity_heading(entry, theme)
        };
        let band = if presentation == ThreadPresentation::Source {
            Band::Thread(entry.key(index))
        } else {
            Band::Activity(entry.key(index))
        };
        let mut row = DocRow::divider(header.to_string(), None, band);
        row.rich = Some(header);
        rows.push(row);
        if !reply && location.in_reply_to.is_some() {
            prose(
                rows,
                "Thread link unavailable or ambiguous; showing this reply separately.",
                width,
            );
        }
        activity_body(
            rows,
            entry,
            pr,
            theme,
            width,
            rich,
            !reply && presentation != ThreadPresentation::Source,
        );
        rows.push(DocRow::prose(Line::raw("")));
    }
}

fn activity_body(
    rows: &mut Vec<DocRow>,
    entry: &DiscussionEntry,
    pr: &PullRequest,
    theme: &Theme,
    width: usize,
    rich: bool,
    context: bool,
) {
    if context && let DiscussionKind::Inline(location) = &entry.kind {
        recorded_context(rows, location, theme, width);
    }
    if entry.body.trim().is_empty() {
        rows.push(DocRow::prose(Line::styled(
            "(No message)",
            Style::default()
                .fg(rgb(theme.muted))
                .add_modifier(Modifier::ITALIC),
        )));
    } else if rich {
        markdown(rows, &entry.body, width, theme);
    } else {
        prose(rows, &entry.body, width);
    }
    activity_actions(rows, entry, pr, theme, width);
}

fn activity_actions(
    rows: &mut Vec<DocRow>,
    entry: &DiscussionEntry,
    pr: &PullRequest,
    theme: &Theme,
    width: usize,
) {
    let mut line = Line::default();
    let mut action = |key, label| {
        if !line.spans.is_empty() {
            line.spans.push(Span::raw(" · "));
        }
        line.spans.push(crate::shortcuts::key(theme, key));
        line.spans.push(Span::raw(label));
    };
    match &entry.kind {
        DiscussionKind::Inline(location) => {
            if location
                .thread
                .as_ref()
                .map(|t| t.root_id)
                .or(location.in_reply_to)
                .or(entry.id)
                .is_some_and(|id| id > 0)
            {
                action("R", " Reply");
            }
            if let Some(thread) = &location.thread {
                match thread.resolved {
                    Some(false) if thread.can_resolve == Some(true) => action("U", " Resolve"),
                    Some(true) if thread.can_unresolve == Some(true) => action("U", " Unresolve"),
                    _ => {}
                }
                if thread.anchor(pr).is_some() {
                    action("e", " Source");
                }
            }
        }
        _ => action("R", " Reply to PR"),
    }
    if let DiscussionKind::Inline(location) = &entry.kind {
        let mut reason = |text| {
            if !line.spans.is_empty() {
                line.spans.push(Span::raw(" · "));
            }
            line.spans
                .push(Span::styled(text, Style::default().fg(rgb(theme.muted))));
        };
        if !location
            .thread
            .as_ref()
            .map(|t| t.root_id)
            .or(location.in_reply_to)
            .or(entry.id)
            .is_some_and(|id| id > 0)
        {
            reason("Reply identity unavailable");
        }
        if let Some(thread) = &location.thread {
            let permission = match thread.resolved {
                Some(true) => thread.can_unresolve,
                Some(false) => thread.can_resolve,
                None => None,
            };
            if thread.resolved.is_none() {
                reason("Resolution state unknown");
            } else if permission == Some(false) {
                reason("Resolution not permitted");
            } else if permission.is_none() {
                reason("Resolution permission unknown");
            }
            if thread.anchor(pr).is_none() {
                reason(if thread.outdated == Some(true) {
                    "Source outdated"
                } else {
                    "Source not in loaded diff"
                });
            }
        } else {
            reason("Thread/source metadata unavailable");
        }
    }
    if !line.spans.is_empty() {
        rows.extend(wrap_line(line, width).into_iter().map(|mut row| {
            row.activity_role = ActivityRow::Controls;
            row
        }));
        let mut notice = DocRow::prose(Line::default());
        notice.activity_role = ActivityRow::Notice;
        rows.push(notice);
    }
}

pub fn ci_rows(ci: &crate::ci::Summary, width: usize, theme: &Theme) -> Vec<DocRow> {
    let mut rows = vec![DocRow::divider(
        ci.label(),
        None,
        Band::Section(Section::Ci),
    )];
    prose(
        &mut rows,
        "w opens CI Summary / jobs · failed checks are not failed test cases",
        width,
    );
    for check in ci
        .checks
        .iter()
        .filter(|c| c.status == crate::ci::Status::Failed)
        .take(8)
    {
        rows.push(DocRow::prose(Line::styled(
            format!("  {} · {}", check.status.label(), check.name),
            Style::default().fg(rgb(theme.removed)),
        )));
    }
    if ci.failed() > 8 {
        prose(&mut rows, "More failed checks in CI view.", width);
    }
    if let Some(warning) = ci.warnings.first() {
        prose(
            &mut rows,
            &format!(
                "CI: {} notices · {} · w details",
                ci.warnings.len(),
                warning.chars().take(160).collect::<String>()
            ),
            width,
        );
    }
    rows
}
fn activity_heading(entry: &DiscussionEntry, theme: &Theme) -> Line<'static> {
    let (label, color) = crate::activity::appearance(entry, theme);
    Line::from(vec![
        Span::styled(
            format!("{label}  "),
            Style::default().fg(rgb(color)).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("@{}", crate::activity::label(&entry.author)),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" · {}", crate::activity::metadata(entry)),
            Style::default()
                .fg(rgb(theme.muted))
                .remove_modifier(Modifier::BOLD),
        ),
    ])
}
fn recorded_context(
    rows: &mut Vec<DocRow>,
    location: &InlineLocation,
    theme: &Theme,
    width: usize,
) {
    let note = |text: &str| {
        wrap_line(
            Line::styled(text.to_owned(), Style::default().fg(rgb(theme.muted))),
            width,
        )
    };
    let Some(patch) = location
        .diff_hunk
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        rows.extend(note("Recorded diff context unavailable."));
        return;
    };
    // Reject before parsing/allocation; an oversized historical hunk is not
    // permission to silently substitute the current file's source.
    if patch.len() > 64 * 1024 || patch.lines().take(4097).count() > 4096 {
        rows.extend(note("Recorded diff context exceeds preview limits."));
        return;
    }
    let Ok((lines, complete)) = parse_recorded_patch(patch) else {
        rows.extend(note("Recorded diff context unavailable: malformed hunk."));
        return;
    };
    let source: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.old_line.is_some() || line.new_line.is_some())
        .collect();
    if source.is_empty() {
        rows.extend(note("Recorded diff context unavailable: no source lines."));
        return;
    }
    let target = location.original_line.or(location.line).and_then(|line| {
        source.iter().position(|(_, r)| match location.side {
            Some(Side::Left) => r.old_line == Some(line),
            Some(Side::Right) => r.new_line == Some(line),
            None => false,
        })
    });
    let center = target.unwrap_or(source.len() - 1);
    let end = (center + 4).min(source.len());
    let start = end.saturating_sub(9);
    rows.extend(note(&format!(
        "Recorded comment diff · old → new{}{}",
        if location.line.is_none() {
            " · current line unavailable"
        } else {
            ""
        },
        if complete { "" } else { " · partial hunk" },
    )));
    if start > 0 {
        rows.extend(note(&format!("… {start} earlier context lines omitted")));
    }
    let mut previous_hunk = None;
    for (i, (line_index, line)) in source.iter().enumerate().take(end).skip(start) {
        if let Some((hunk_index, hunk)) = lines[..*line_index]
            .iter()
            .enumerate()
            .rev()
            .find(|(_, r)| r.kind == LineKind::Hunk)
            && previous_hunk != Some(hunk_index)
        {
            let mut caption = DocRow::prose(Line::styled(
                safe_text(&hunk.text),
                Style::default().fg(rgb(theme.muted)),
            ));
            caption.kind = LineKind::Hunk;
            rows.push(caption);
            previous_hunk = Some(hunk_index);
        }
        let (color, background) = match line.kind {
            LineKind::Added => (theme.added, theme.added_bg),
            LineKind::Removed => (theme.removed, theme.removed_bg),
            _ => (theme.muted, theme.bg),
        };
        let label = format!(
            "{} {:>5} {:>5} ",
            if target == Some(i) { "▶" } else { " " },
            line.old_line.map_or_else(String::new, |n| n.to_string()),
            line.new_line.map_or_else(String::new, |n| n.to_string()),
        );
        let mut row = DocRow::prose(Line::from(vec![
            Span::styled(label, Style::default().fg(rgb(color))),
            Span::styled(
                safe_text(&line.text).replace('\t', "    "),
                Style::default().fg(rgb(theme.fg)).bg(rgb(background)),
            ),
        ]));
        // Diff-colored presentation only: no anchors/cells/file/band.
        row.kind = line.kind;
        rows.push(row);
    }
    if end < source.len() {
        rows.extend(note(&format!(
            "… {} later context lines omitted",
            source.len() - end
        )));
    }
    rows.extend(note(""));
}
/// Color completion changes only presentation. Keep source, layout, prose,
/// selection and viewport intact instead of rebuilding the whole document.
pub fn recolor(rows: &mut [DocRow], pr: &PullRequest, syntax: &Syntax) {
    for row in rows {
        let Some(file) = row.file.and_then(|i| pr.files.get(i)) else {
            continue;
        };
        let Some(styled) = syntax.cached(&file.path) else {
            continue;
        };
        for cell in row.left.iter_mut().chain(row.right.iter_mut()) {
            let Some(line) = styled.get(cell.source_index) else {
                continue;
            };
            let rich = match cell.anchor.side() {
                Side::Left => &line.left,
                Side::Right => &line.right,
            };
            if let Some(rich) = rich {
                cell.rich = rich.clone();
            }
        }
    }
}
#[cfg(test)]
#[path = "../tests/unit/document_tables.rs"]
mod table_tests;
#[cfg(test)]
#[path = "../tests/unit/document.rs"]
mod tests;
