//! Terminal-cell popup geometry and presentation, not input or workflow policy.
use crate::{
    shortcuts::key,
    theme::{Theme, blend, rgb},
};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear},
};

pub(super) fn area(bounds: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(bounds.width.saturating_sub(4)).max(1);
    let height = height.min(bounds.height.saturating_sub(2)).max(1);
    Rect::new(
        bounds.x + (bounds.width - width) / 2,
        bounds.y + (bounds.height - height) / 2,
        width,
        height,
    )
}

pub(super) fn surface(frame: &mut Frame, bounds: Rect, popup: Rect, theme: &Theme, dim: bool) {
    if dim {
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                let cell = &mut frame.buffer_mut()[(x, y)];
                let fade = |color, fallback| {
                    rgb(blend(
                        match color {
                            Color::Rgb(r, g, b) => [r, g, b],
                            _ => fallback,
                        },
                        theme.bg,
                        65,
                    ))
                };
                cell.fg = fade(cell.fg, theme.fg);
                cell.bg = fade(cell.bg, theme.bg);
                cell.modifier.remove(Modifier::BOLD | Modifier::UNDERLINED);
            }
        }
    }
    let shadow = Rect::new(
        popup.x.saturating_add(2),
        popup.y.saturating_add(1),
        popup.width,
        popup.height,
    )
    .intersection(bounds);
    frame.render_widget(Clear, shadow);
    frame.render_widget(
        Block::default().style(Style::default().bg(rgb(blend(theme.bg, [0, 0, 0], 55)))),
        shadow,
    );
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Block::default().style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel))),
        popup,
    );
}

pub(super) fn block<'a>(title: impl Into<Line<'a>>, theme: &Theme) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel)))
        .border_style(Style::default().fg(rgb(theme.accent)))
        .title_style(
            Style::default()
                .fg(rgb(theme.fg))
                .add_modifier(Modifier::BOLD),
        )
        .title(title)
}

pub(super) const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Read",
        &[
            (
                "Mouse drag · y",
                "Select logical text, then copy. Frozen until Esc; filenames copy the full path.",
            ),
            (
                "Ctrl+y",
                "Frozen screen selection, including chrome/physical newlines. Drag, y copy, Esc return.",
            ),
            ("j/k · ↑↓", "Move selection; scroll only at viewport edges."),
            ("PgUp/PgDn", "Move one page. g/G goes to the top/bottom."),
            ("Wheel", "Scroll the viewport without changing selection."),
            ("z", "Reveal the selected source line."),
            ("p / P", "Jump to PR description / activity."),
            (
                "e",
                "Jump a qualified current inline comment to its exact source side/line.",
            ),
            ("d", "Show the selected file's changes at the top."),
            ("J / K", "Next / previous file."),
            ("Tab", "Switch between files and diff."),
            ("/ · n/N", "Search this document; next / previous match."),
            (
                "h/l · 0",
                "Scroll horizontally / reset. Alt+arrows also scroll.",
            ),
            ("Ctrl+r", "Refresh the current PR or list."),
            ("Esc · q", "Back to the PR list / quit."),
        ],
    ),
    (
        "View",
        &[
            ("1 / 2", "Unified / split diff."),
            ("← / →", "Select the LEFT / RIGHT source side."),
            ("v", "Toggle all files / one file."),
            (
                "C",
                "Show / hide qualified loaded inline comments in the diff.",
            ),
            ("F", "Fold or unfold a file's diff."),
            (
                "V",
                "Toggle local reviewed progress for this exact revision.",
            ),
            ("f", "Tree / flat file sidebar."),
            ("Enter/Space", "Fold a directory in the file tree."),
            (
                "[ / ]",
                "Narrow / widen the sidebar. Drag its edge to resize.",
            ),
            ("m", "Rendered Markdown / raw prose."),
            ("t", "Preview themes; Enter saves, Esc restores."),
            (
                "Shift+wheel",
                "Horizontal scroll. ‹/› indicates hidden content.",
            ),
            (
                "Ctrl+o",
                "Open a PR, repository, Actions log URL, or browser URL.",
            ),
            (
                "Ctrl+k",
                "Native PR stack: status, ordered members, Enter opens.",
            ),
            (
                "Alt+Left",
                "Previous destination (not a viewport bookmark).",
            ),
            ("Ctrl+p", "Open the command menus."),
        ],
    ),
    (
        "Review",
        &[
            (
                "r",
                "Finish your review: overall message and review decision.",
            ),
            ("c", "Comment on a visible API-authorized source line."),
            ("D", "Open saved drafts and the staged-review overview."),
            (
                "R / T",
                "Reply to selected activity / new PR conversation comment (not nested).",
            ),
            (
                "I / U",
                "Saved reply drafts / preview resolving the selected thread.",
            ),
            (
                "Enter/e",
                "Edit the selected draft. Enter is a newline in an editor.",
            ),
            (
                "Space",
                "Stage / unstage an inline draft in the draft list.",
            ),
            ("Esc", "Save and close the editor; never publish."),
            (
                "Ctrl+s",
                "Save/stage inline comment; preview the overall review form.",
            ),
            (
                "s / A",
                "Open review form / preselect Approve; Preview freezes the request.",
            ),
            ("a/c/r", "In preview: approve / comment / request changes."),
            (
                "y",
                "Send only from an explicit non-demo review/action preview.",
            ),
            (
                "Reply Ctrl+s",
                "Save and preview the exact reply; y sends separately from review.",
            ),
            (
                "Ctrl+r",
                "After exporting an UNSAVED conflict, reload the latest saved composition.",
            ),
            (
                "x / Ctrl+x",
                "Export private drafts / export from an editor.",
            ),
            (
                "i",
                "Diagnostics and recovery details. Uncertain sends block retry.",
            ),
        ],
    ),
    (
        "Git",
        &[
            (
                "o",
                "Expand context, then full file, then return to the API view.",
            ),
            (
                "Ctrl+f",
                "Literal repository search at the prepared PR head.",
            ),
            (
                "Ctrl+g",
                "Pause / resume / retry background Git preparation.",
            ),
            ("B", "Save an explicit local reviewed-head checkpoint."),
            ("b", "Compare the checkpoint head with the current head."),
            ("j/k · Pg", "In a local document: move selection or page."),
            (
                "h/l · 0",
                "In a local document: scroll horizontally / reset.",
            ),
            ("← / →", "In a local split document: choose source side."),
            (
                "Esc",
                "Return from a local view; search hits return to results.",
            ),
            (
                "",
                "Local source is read-only. It cannot authorize publication.",
            ),
            (
                "",
                "Syntax may arrive later; oversized source can stay plain.",
            ),
            (
                "w",
                "CI run/job tree; [ ] width, { } attempts, Tab focus, r retry.",
            ),
            ("End", "CI log tail follow; scrolling pauses."),
        ],
    ),
];

pub(super) fn help_lines(page: usize, width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (row, &(shortcut, description)) in HELP[page.min(HELP.len() - 1)].1.iter().enumerate() {
        let key_width = 16.min(width / 2);
        for (i, part) in textwrap::wrap(description, width.saturating_sub(key_width).max(1))
            .into_iter()
            .enumerate()
        {
            let cap = if i == 0 && !shortcut.is_empty() {
                key(theme, shortcut)
            } else {
                Span::raw("")
            };
            let padding = key_width.saturating_sub(cap.width());
            lines.push(Line::from(vec![
                cap,
                Span::raw(" ".repeat(padding)),
                Span::raw(part.into_owned()),
            ]));
        }
        if row % 4 == 3 {
            lines.push(Line::raw(""));
        }
    }
    if lines.last().is_some_and(|line| line.width() == 0) {
        lines.pop();
    }
    lines
}
