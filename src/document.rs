//! One source-aware projection for both layouts and both file scopes.
use crate::{
    domain::*,
    preferences::{DiffLayout, Preferences},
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
}
pub struct DocRow {
    pub text: String,
    pub kind: LineKind,
    pub anchor: Option<LineAnchor>,
    pub left: Option<Cell>,
    pub right: Option<Cell>,
    pub rich: Option<Line<'static>>,
    pub file: Option<usize>,
}
impl DocRow {
    fn prose(line: Line<'static>) -> Self {
        Self {
            text: line.to_string(),
            kind: LineKind::Meta,
            anchor: None,
            left: None,
            right: None,
            rich: Some(line),
            file: None,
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
    // Tables already perform cell-aware wrapping inside the Markdown library.
    if text.starts_with(['│', '┌', '├', '└']) {
        return vec![DocRow::prose(line)];
    }
    let mut offset = 0;
    let mut out = Vec::new();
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
        out.push(DocRow::prose(Line::from(spans)));
        offset = end;
    }
    out
}
fn prose(rows: &mut Vec<DocRow>, text: &str, width: usize) {
    for line in safe_text(text).lines() {
        rows.extend(wrap_line(Line::raw(line.to_string()), width));
    }
}
fn markdown(rows: &mut Vec<DocRow>, text: &str, width: usize, theme: &Theme) {
    let input = safe_text(text);
    let options = tui_markdown::Options::default().table_width(width.min(u16::MAX as usize) as u16);
    let rendered = tui_markdown::from_str_with_options(&input, &options);
    for line in rendered.lines {
        let spans = line
            .spans
            .into_iter()
            .map(|span| {
                let source = line.style.patch(span.style);
                // Adapter between the Markdown library's ratatui-core and our pinned
                // textarea-compatible Ratatui. Keep decorations, use our RGB palette.
                let mut style = Style::default()
                    .add_modifier(Modifier::from_bits_truncate(source.add_modifier.bits()))
                    .remove_modifier(Modifier::from_bits_truncate(source.sub_modifier.bits()));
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
                Span::styled(span.content.into_owned(), style)
            })
            .collect::<Vec<_>>();
        rows.extend(wrap_line(Line::from(spans), width));
    }
}
fn cell(pr: &PullRequest, path: &str, line: &DiffLine, side: Side) -> Option<Cell> {
    let anchor = line_anchor_on_side(&pr.summary.head_sha, &pr.base_sha, path, line, side)?;
    let text = safe_text(line.text.get(1..).unwrap_or("")).replace('\t', "    ");
    Some(Cell {
        text,
        kind: line.kind,
        anchor,
    })
}
fn diff_row(pr: &PullRequest, index: usize, line: &DiffLine) -> DocRow {
    let path = &pr.files[index].path;
    let old = line.old_line.map(|n| n.to_string()).unwrap_or_default();
    let new = line.new_line.map(|n| n.to_string()).unwrap_or_default();
    DocRow {
        text: format!(
            "{old:>5} {new:>5} │ {}",
            safe_text(&line.text).replace('\t', "    ")
        ),
        kind: line.kind,
        anchor: line_anchor(&pr.summary.head_sha, &pr.base_sha, path, line),
        left: cell(pr, path, line, Side::Left),
        right: cell(pr, path, line, Side::Right),
        rich: None,
        file: Some(index),
    }
}
pub fn build(
    pr: &PullRequest,
    selected: usize,
    prefs: &Preferences,
    width: usize,
    theme: &Theme,
) -> Vec<DocRow> {
    let mut rows = Vec::new();
    prose(
        &mut rows,
        &format!(
            "#{}  {}\nby @{} · head {}\n{}\n\nDESCRIPTION",
            pr.summary.number,
            pr.summary.title,
            pr.summary.author,
            pr.summary.head_sha.chars().take(12).collect::<String>(),
            pr.summary.url
        ),
        width,
    );
    if prefs.markdown {
        markdown(&mut rows, &pr.summary.body, width, theme);
    } else {
        prose(&mut rows, &pr.summary.body, width);
    }
    for warning in &pr.warnings {
        prose(&mut rows, &format!("NOTICE: {warning}"), width);
    }
    // Put secondary discussion after changes: arriving comments cannot push the
    // diff away from the cursor, and the initial reading path stays short.
    prose(
        &mut rows,
        &format!(
            "\nCHANGES · {} · {:?}",
            if prefs.all_files {
                "all files"
            } else {
                "selected file"
            },
            prefs.layout
        ),
        width,
    );
    let indices = if prefs.all_files {
        if prefs.tree {
            crate::sidebar::entries(&pr.files, true, &Default::default())
                .iter()
                .filter_map(|e| e.file)
                .collect()
        } else {
            (0..pr.files.len()).collect::<Vec<_>>()
        }
    } else {
        vec![selected]
    };
    for index in indices {
        let Some(file) = pr.files.get(index) else {
            continue;
        };
        let start = rows.len();
        prose(
            &mut rows,
            &format!(
                "\n{} · {} · +{} -{}",
                file.path, file.status, file.additions, file.deletions
            ),
            width,
        );
        for row in &mut rows[start..] {
            row.file = Some(index);
        }
        if file.lines.is_empty() {
            prose(
                &mut rows,
                "Patch unavailable or incomplete; inline commenting disabled.",
                width,
            );
        }
        let mut i = 0;
        while i < file.lines.len() {
            let line = &file.lines[i];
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
                        left.push(l);
                    } else {
                        right.push(l);
                    }
                    i += 1;
                }
                for n in 0..left.len().max(right.len()) {
                    let mut row = diff_row(pr, index, right.get(n).or(left.get(n)).unwrap());
                    row.left = left
                        .get(n)
                        .and_then(|l| cell(pr, &file.path, l, Side::Left));
                    row.right = right
                        .get(n)
                        .and_then(|l| cell(pr, &file.path, l, Side::Right));
                    row.text = format!(
                        "{} {}",
                        row.left.as_ref().map_or("", |c| &c.text),
                        row.right.as_ref().map_or("", |c| &c.text)
                    );
                    rows.push(row);
                }
            } else {
                rows.push(diff_row(pr, index, line));
                i += 1;
            }
        }
    }
    if pr.files.is_empty() {
        prose(&mut rows, "No changed files loaded yet.", width);
    }
    prose(
        &mut rows,
        "\nDISCUSSION (conversation, reviews, inline; not chronological)",
        width,
    );
    for entry in &pr.discussion {
        prose(
            &mut rows,
            &format!("\n@{} · {}", entry.author, entry.kind),
            width,
        );
        if prefs.markdown {
            markdown(&mut rows, &entry.body, width, theme);
        } else {
            prose(&mut rows, &entry.body, width);
        }
    }
    rows
}
#[cfg(test)]
#[path = "../tests/unit/document.rs"]
mod tests;
