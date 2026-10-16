//! Ratatui paints only visible document rows. Source mapping lives in App.
use crate::{
    app::*,
    domain::{LineKind, Side, safe_text},
    drafts::SubmissionState,
    preferences::DiffLayout,
    theme::{Theme, rgb},
    viewport,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

#[derive(Default, Clone, Copy)]
pub struct Geometry {
    pub sidebar: Rect,
    pub content: Rect,
    pub content_start: usize,
    pub sidebar_start: usize,
    pub divider: u16,
    pub max_sidebar_width: u16,
}

fn block<'a>(title: &'a str, focused: bool, theme: &Theme) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .title_style(Style::default().fg(rgb(if focused { theme.accent } else { theme.muted })))
        .border_style(Style::default().fg(if focused {
            rgb(theme.accent)
        } else {
            rgb(theme.border)
        }))
}
pub fn draw(frame: &mut Frame, app: &mut App) -> Geometry {
    let size = frame.area();
    let theme = app.theme().clone();
    let (bg, fg, muted, accent, select) = (
        rgb(theme.bg),
        rgb(theme.fg),
        rgb(theme.muted),
        rgb(theme.accent),
        rgb(theme.selection),
    );
    frame.render_widget(Block::default().style(Style::default().bg(bg).fg(fg)), size);
    let layout = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(3),
    ])
    .split(size);
    frame.render_widget(Paragraph::new(vec![
        Line::from(vec![Span::styled(" ght ",Style::default().fg(bg).bg(accent).add_modifier(Modifier::BOLD)),
            Span::raw(format!("  {}  ·  @{}{} · {} · {:?} · {} · {}",app.repo,app.account,if app.demo{"  DEMO"}else{""},
                theme.id,app.prefs.layout,if app.prefs.all_files{"all files"}else{"per file"},if app.prefs.markdown{"Markdown"}else{"raw"}))]),
        Line::from(Span::styled(if app.page==Page::List {" Enter open   j/k navigate   Ctrl+r refresh   ? help   q quit"}
            else {" Tab files↔diff · J/K next/prev file · c comment · r review · D drafts · 1/2 layout · v all/file · t themes · ?"},Style::default().fg(muted))),
    ]),layout[0]);
    let draft_state = if app.unsaved {
        "UNSAVED"
    } else if app.draft_error.is_some() {
        "DRAFT ERROR"
    } else if app
        .draft
        .as_ref()
        .is_some_and(|d| matches!(d.submission, SubmissionState::Uncertain { .. }))
    {
        "SEND UNCERTAIN"
    } else {
        "saved locally"
    };
    let staged = app
        .draft
        .as_ref()
        .map_or(0, |d| d.comments.iter().filter(|c| c.staged).count());
    frame.render_widget(Paragraph::new(vec![
        Line::from(Span::styled(safe_text(&app.status),Style::default().fg(if app.unsaved{rgb(theme.removed)}else{accent}))),
        Line::from(Span::styled(format!("{draft_state} · {staged} staged · {}",app.view_error.as_ref().map_or_else(||app.state_path(),|e|format!("View preferences: {e}"))),Style::default().fg(muted))),
        Line::from(Span::styled(if app.busy {"Working… existing content remains usable; q quits."}
            else {app.syntax_status().unwrap_or("h/l or Alt+←/→ scroll pane · 0 reset · ←/→ split side · f tree · [/] width · m Markdown · / search · q quit")},Style::default().fg(muted))),
    ]),layout[2]);
    let mut geometry = Geometry::default();
    app.input_suspended = size.width < 55 || size.height < 12;
    if app.input_suspended {
        frame.render_widget(Paragraph::new("Terminal too small. Resize to at least 55 × 12. Editing/publication paused. q saves/quits; x exports drafts.")
            .wrap(Wrap{trim:false}),layout[1]);
        return geometry;
    }
    if app.page == Page::List {
        let pane = block(" Open pull requests · first 100 ", true, &theme);
        let inner = pane.inner(layout[1]);
        geometry.content = inner;
        frame.render_widget(pane, layout[1]);
        if app.prs.is_empty() {
            frame.render_widget(Paragraph::new(if app.busy {"Loading pull requests…"}else{"No open pull requests loaded. Ctrl+r retries. You can also launch with --pr NUMBER."}).wrap(Wrap{trim:false}),inner);
        } else {
            let items: Vec<_> = app
                .prs
                .iter()
                .map(|pr| {
                    ListItem::new(format!(
                        "#{:<6} {}  @{}",
                        pr.number,
                        safe_text(&pr.title),
                        pr.author
                    ))
                })
                .collect();
            let mut state = ListState::default().with_selected(Some(app.selected_pr));
            frame.render_stateful_widget(
                List::new(items)
                    .highlight_style(Style::default().bg(select))
                    .highlight_symbol("› "),
                inner,
                &mut state,
            );
            geometry.content_start = state.offset();
        }
    } else {
        let columns = Layout::horizontal([
            Constraint::Length(
                app.prefs
                    .sidebar_width
                    .clamp(16, size.width.saturating_sub(30)),
            ),
            Constraint::Min(20),
        ])
        .split(layout[1]);
        let drafts = app.focus == Focus::Drafts;
        let side_block = block(
            if drafts {
                " Drafts · Enter edit · Space ± "
            } else {
                if app.prefs.tree {
                    " Files · tree · f flat "
                } else {
                    " Files · flat · f tree "
                }
            },
            app.focus != Focus::Content,
            &theme,
        );
        geometry.divider = columns[0].right().saturating_sub(1);
        geometry.max_sidebar_width = size.width.saturating_sub(30).min(200);
        geometry.sidebar = side_block.inner(columns[0]);
        frame.render_widget(side_block, columns[0]);
        let (items, selected) = if drafts {
            let mut items = vec![vec![
                Line::raw("Review message"),
                Line::styled("overall summary", Style::default().fg(muted)),
            ]];
            if let Some(draft) = &app.draft {
                for c in &draft.comments {
                    items.push(vec![
                        Line::from(format!(
                            "{} #{} {}:{}",
                            if c.staged { "[✓]" } else { "[ ]" },
                            c.id,
                            c.anchor.path(),
                            c.anchor.line()
                        )),
                        Line::from(Span::styled(
                            safe_text(c.body.lines().next().unwrap_or("(empty)")),
                            Style::default().fg(muted),
                        )),
                    ]);
                }
            }
            (items, app.selected_draft)
        } else {
            (
                app.sidebar_entries
                    .iter()
                    .map(|e| vec![Line::raw(safe_text(&e.label))])
                    .collect(),
                app.sidebar_cursor,
            )
        };
        let width = geometry.sidebar.width.saturating_sub(2) as usize; // list selection marker
        app.sidebar_horizontal_limit = items
            .iter()
            .flatten()
            .map(Line::width)
            .max()
            .unwrap_or(0)
            .saturating_sub(width.saturating_sub(2));
        app.sidebar_horizontal = app.sidebar_horizontal.min(app.sidebar_horizontal_limit);
        let items: Vec<_> = items
            .iter()
            .map(|lines| {
                ListItem::new(
                    lines
                        .iter()
                        .map(|line| {
                            viewport::window(
                                line,
                                app.sidebar_horizontal,
                                width,
                                Style::default().fg(muted),
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let mut state = ListState::default().with_selected(Some(selected));
        frame.render_stateful_widget(
            List::new(items)
                .highlight_style(Style::default().bg(select))
                .highlight_symbol("› "),
            geometry.sidebar,
            &mut state,
        );
        geometry.sidebar_start = state.offset();
        let content_title = app.current_anchor().map_or_else(
            || " PR page · d jump to changes · / search ".to_string(),
            |anchor| {
                format!(
                    " PR page · source {:?}:{} · / search ",
                    anchor.side(),
                    anchor.line()
                )
            },
        );
        let content_block = block(&content_title, app.focus == Focus::Content, &theme);
        geometry.content = content_block.inner(columns[1]);
        app.set_prose_width(geometry.content.width as usize);
        let code_width = if app.prefs.layout == DiffLayout::Split {
            geometry.content.width.saturating_sub(1) / 2
        } else {
            geometry.content.width
        };
        app.horizontal_limit = app
            .row_width
            .saturating_sub(code_width.saturating_sub(2) as usize)
            .max(
                app.full_row_width
                    .saturating_sub(geometry.content.width.saturating_sub(2) as usize),
            );
        app.horizontal = app.horizontal.min(app.horizontal_limit);
        frame.render_widget(content_block, columns[1]);
        let height = geometry.content.height as usize;
        let start = app
            .cursor
            .saturating_sub(height / 2)
            .min(app.rows.len().saturating_sub(height));
        geometry.content_start = start;
        for (index, row) in app.rows.iter().enumerate().skip(start).take(height) {
            let rect = Rect::new(
                geometry.content.x,
                geometry.content.y + (index - start) as u16,
                geometry.content.width,
                1,
            );
            paint_row(
                frame,
                row,
                rect,
                index == app.cursor && app.focus == Focus::Content,
                app,
                &theme,
            );
        }
    }
    if let Some(query) = &app.search {
        frame.render_widget(Clear, layout[2]);
        frame.render_widget(
            Paragraph::new(format!(
                "/ {query}\nSearch current loaded PR page/file only · Enter search · Esc cancel"
            ))
            .style(Style::default().fg(accent).bg(bg)),
            layout[2],
        );
    }
    if let Some(editor) = &mut app.editor {
        let area = centered(layout[1], 96, 85);
        frame.render_widget(Clear, area);
        let title = match editor.target {
            EditTarget::Review => " Review message · Esc save/back · Ctrl+s save · Ctrl+x export ",
            EditTarget::Inline(_) => {
                " Inline comment · Esc save draft · Ctrl+s stage · Ctrl+x export "
            }
        };
        editor.text.set_block(block(title, true, &theme));
        editor.text.set_style(Style::default().fg(fg).bg(bg));
        editor
            .text
            .set_cursor_line_style(Style::default().bg(select));
        frame.render_widget(&editor.text, area);
    }
    if let Some(dialog) = &mut app.review_dialog {
        let area = centered(layout[1], 96, 96);
        frame.render_widget(Clear, area);
        let request = &dialog.request;
        let mut body = format!(
            "Decision: {:?}   PR #{}   head {}\n{} staged inline comments\n\nREVIEW MESSAGE\n{}\n\n",
            request.decision(),
            request.number(),
            request.head_sha(),
            request.comments().len(),
            request.body()
        );
        for comment in request.comments() {
            body.push_str(&format!(
                "{} {:?}:{}\n{}\n\n",
                comment.path, comment.side, comment.line, comment.body
            ));
        }
        body.push_str(if app.demo {"DEMO: publishing is disabled."} else {"y CONFIRM AND PUBLISH · Esc cancel · a approve / c comment / r request changes\nUp/Down/PgUp/PgDn scroll this preview. No other drafts/replies are included."});
        let inner_width = area.width.saturating_sub(2).max(1) as usize;
        let lines: Vec<Line> = textwrap::wrap(&safe_text(&body), inner_width)
            .into_iter()
            .map(|s| Line::raw(s.into_owned()))
            .collect();
        dialog.scroll = dialog.scroll.min(
            lines
                .len()
                .saturating_sub(area.height.saturating_sub(2) as usize),
        );
        let visible: Vec<_> = lines
            .into_iter()
            .skip(dialog.scroll)
            .take(area.height as usize)
            .collect();
        frame.render_widget(
            Paragraph::new(visible)
                .style(Style::default().fg(fg).bg(bg))
                .block(block(
                    " Review preview · y publish · Esc cancel · a/c/r decision · ↑↓ scroll ",
                    true,
                    &theme,
                )),
            area,
        );
    }
    if let Some(picker) = &app.theme_picker {
        let area = centered(layout[1], 90, 95);
        frame.render_widget(Clear, area);
        let items: Vec<_> = app
            .themes
            .iter()
            .map(|t| ListItem::new(format!("{}  ({})", t.id, t.appearance)))
            .collect();
        let mut state = ListState::default().with_selected(Some(picker.selected));
        frame.render_stateful_widget(
            List::new(items)
                .block(block(
                    " Themes · j/k preview · Enter save · Esc cancel ",
                    true,
                    &theme,
                ))
                .style(Style::default().fg(fg).bg(bg))
                .highlight_style(Style::default().bg(select))
                .highlight_symbol("› "),
            area,
            &mut state,
        );
    }
    if app.help {
        let area = centered(layout[1], 90, 95);
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(
            "READ\nEnter opens PR · Esc back · Ctrl+r refresh · q quit\nj/k or ↑↓ move · PgUp/PgDn page · g/G top/bottom\nTab/Shift+Tab switch files ↔ diff · d jumps to selected file\nJ/K next/previous file, staying in diff · D opens drafts\nh/l or Alt+←/→ (also Shift+←/→) scroll focused pane\n0 resets horizontal · ‹/› indicate overflow · / search · n/N matches\n\nVIEW\n1 unified · 2 side-by-side · ←/→ choose source side\nv per-file/all-files · m Markdown/raw · t theme picker\nf tree/flat · Enter/Space fold folder · [/] sidebar width\nDrag divider; wheel moves rows; Shift+wheel scrolls horizontally.\n\nREVIEW\nr overall message · c comment on selected source cell\nEditors: Enter newline · Esc save/back · Ctrl+s save & stage inline\nD drafts · Enter/e edit · Space stage/unstage selected comment\ns preview comment review · A approval · a/c/r decision\nOnly y inside preview publishes. Demo never publishes.\nx export drafts · Ctrl+x export while editing\n\nPatch syntax context resets at hunk gaps; unknown/huge lines stay plain.\nNo thread replies, CI logs, clone, or browser yet. Any key closes help.")
            .wrap(Wrap{trim:false}).style(Style::default().fg(fg).bg(bg)).block(block(" Help ",true,&theme)),area);
    }
    geometry
}
fn row_colors(kind: LineKind, theme: &Theme) -> (Color, Color) {
    match kind {
        LineKind::Added => (rgb(theme.added), rgb(theme.added_bg)),
        LineKind::Removed => (rgb(theme.removed), rgb(theme.removed_bg)),
        LineKind::Hunk => (rgb(theme.accent), rgb(theme.bg)),
        _ => (rgb(theme.fg), rgb(theme.bg)),
    }
}
fn paint_row(
    frame: &mut Frame,
    row: &crate::document::DocRow,
    area: Rect,
    selected: bool,
    app: &App,
    theme: &Theme,
) {
    let (fg, normal_bg) = row_colors(row.kind, theme);
    let split_cells =
        app.prefs.layout == DiffLayout::Split && (row.left.is_some() || row.right.is_some());
    let bg = if selected {
        rgb(theme.selection)
    } else if split_cells {
        rgb(theme.bg)
    } else {
        normal_bg
    };
    // Paint the full row first, including blank cells and a split divider.
    frame.render_widget(Block::default().style(Style::default().fg(fg).bg(bg)), area);
    if row.divider {
        let style =
            Style::default()
                .fg(rgb(theme.muted))
                .bg(if selected { bg } else { rgb(theme.panel) });
        frame.render_widget(
            Paragraph::new("─".repeat(area.width as usize)).style(style),
            area,
        );
        let label = Line::styled(
            format!("─ {} ", row.text),
            style.add_modifier(Modifier::BOLD),
        );
        let visible = viewport::window(&label, app.horizontal, area.width as usize, style);
        let visible_width = visible.width().min(area.width as usize) as u16;
        frame.render_widget(
            Paragraph::new(visible).style(style),
            Rect::new(area.x, area.y, visible_width, 1),
        );
        return;
    }
    if split_cells {
        let left_width = area.width.saturating_sub(1) / 2;
        let right_x = area.x + left_width + 1;
        frame.render_widget(
            Paragraph::new("│").style(Style::default().fg(rgb(theme.border)).bg(bg)),
            Rect::new(area.x + left_width, area.y, 1, 1),
        );
        for (cell, side, rect) in [
            (
                &row.left,
                Side::Left,
                Rect::new(area.x, area.y, left_width, 1),
            ),
            (
                &row.right,
                Side::Right,
                Rect::new(right_x, area.y, area.right().saturating_sub(right_x), 1),
            ),
        ] {
            let Some(cell) = cell else {
                continue;
            };
            let (fg, normal_bg) = row_colors(cell.kind, theme);
            let style = Style::default()
                .fg(fg)
                .bg(if selected { bg } else { normal_bg });
            frame.render_widget(Block::default().style(style), rect);
            let sign = if selected && app.side == side {
                '›'
            } else {
                match cell.kind {
                    LineKind::Added => '+',
                    LineKind::Removed => '-',
                    _ => ' ',
                }
            };
            let label = format!("{:>5}{sign}  ", cell.anchor.line());
            let gutter = rect.width.min(Line::raw(label.clone()).width() as u16);
            frame.render_widget(
                Paragraph::new(label).style(style),
                Rect::new(rect.x, rect.y, gutter, 1),
            );
            frame.render_widget(
                Paragraph::new(viewport::window(
                    &cell.rich,
                    app.horizontal,
                    rect.width.saturating_sub(gutter) as usize,
                    style,
                ))
                .style(style),
                Rect::new(
                    rect.x + gutter,
                    rect.y,
                    rect.width.saturating_sub(gutter),
                    1,
                ),
            );
        }
    } else if let Some(cell) = match row.kind {
        LineKind::Removed => row.left.as_ref(),
        LineKind::Added => row.right.as_ref(),
        _ => {
            if app.side == Side::Left {
                row.left.as_ref()
            } else {
                row.right.as_ref()
            }
        }
    } {
        let style = Style::default().fg(fg).bg(bg);
        let label = row.unified_gutter();
        let gutter = (Line::raw(label.clone()).width() as u16).min(area.width);
        frame.render_widget(
            Paragraph::new(label).style(style),
            Rect::new(area.x, area.y, gutter, 1),
        );
        frame.render_widget(
            Paragraph::new(viewport::window(
                &cell.rich,
                app.horizontal,
                area.width.saturating_sub(gutter) as usize,
                style,
            ))
            .style(style),
            Rect::new(
                area.x + gutter,
                area.y,
                area.width.saturating_sub(gutter),
                1,
            ),
        );
    } else {
        let mut line = row
            .rich
            .clone()
            .unwrap_or_else(|| Line::raw(row.text.clone()));
        if selected {
            for span in &mut line.spans {
                span.style = span.style.bg(bg);
            }
        }
        frame.render_widget(
            Paragraph::new(viewport::window(
                &line,
                app.horizontal,
                area.width as usize,
                Style::default().fg(fg),
            ))
            .style(Style::default().fg(fg).bg(bg)),
            area,
        );
    }
}
fn centered(area: Rect, width_percent: u16, height_percent: u16) -> Rect {
    let width = area.width * width_percent / 100;
    let height = area.height * height_percent / 100;
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// Convert a deliberate mouse action using the geometry of the last painted frame.
pub fn mouse(
    app: &mut App,
    geometry: Geometry,
    mouse: crossterm::event::MouseEvent,
) -> Option<Effect> {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
    if app.input_suspended
        || app.editor.is_some()
        || app.review_dialog.is_some()
        || app.help
        || app.search.is_some()
        || app.theme_picker.is_some()
    {
        return None;
    }
    if app.resizing_sidebar {
        match mouse.kind {
            MouseEventKind::Drag(MouseButton::Left) => {
                app.set_sidebar_width(
                    mouse
                        .column
                        .saturating_add(1)
                        .clamp(16, geometry.max_sidebar_width.max(16)),
                );
            }
            MouseEventKind::Up(MouseButton::Left) => {
                app.resizing_sidebar = false;
                if let Err(e) = app.save_preferences() {
                    app.status = format!("Could not save view preferences: {e}");
                }
            }
            _ => {}
        }
        return None;
    }
    if app.page == Page::Review
        && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && mouse.column.abs_diff(geometry.divider) <= 1
        && mouse.row >= geometry.sidebar.y
        && mouse.row < geometry.sidebar.bottom()
    {
        app.resizing_sidebar = true;
        return None;
    }
    if !matches!(
        mouse.kind,
        MouseEventKind::ScrollDown
            | MouseEventKind::ScrollUp
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight
            | MouseEventKind::Down(MouseButton::Left)
    ) {
        return None;
    }
    let contains = |r: Rect| {
        mouse.column >= r.x
            && mouse.column < r.right()
            && mouse.row >= r.y
            && mouse.row < r.bottom()
    };
    let side = contains(geometry.sidebar);
    if !side && !contains(geometry.content) {
        return None;
    }
    if app.page == Page::Review {
        app.focus = if side && app.focus == Focus::Drafts {
            Focus::Drafts
        } else if side {
            Focus::Files
        } else {
            Focus::Content
        };
    }
    match mouse.kind {
        MouseEventKind::ScrollLeft => app.scroll_horizontal(-4),
        MouseEventKind::ScrollRight => app.scroll_horizontal(4),
        MouseEventKind::ScrollDown if mouse.modifiers.contains(KeyModifiers::SHIFT) => {
            app.scroll_horizontal(4)
        }
        MouseEventKind::ScrollUp if mouse.modifiers.contains(KeyModifiers::SHIFT) => {
            app.scroll_horizontal(-4)
        }
        MouseEventKind::ScrollDown => app.move_by(3),
        MouseEventKind::ScrollUp => app.move_by(-3),
        MouseEventKind::Down(MouseButton::Left) => {
            if app.page == Page::List {
                app.selected_pr = (geometry.content_start
                    + (mouse.row - geometry.content.y) as usize)
                    .min(app.prs.len().saturating_sub(1));
                return app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            } else if side {
                let row = (mouse.row - geometry.sidebar.y) as usize;
                if app.focus == Focus::Drafts {
                    app.selected_draft = (geometry.sidebar_start + row / 2)
                        .min(app.draft.as_ref().map_or(0, |d| d.comments.len()));
                } else {
                    let index = geometry.sidebar_start + row;
                    if index < app.sidebar_entries.len() {
                        app.select_sidebar(index);
                        app.toggle_directory();
                    }
                }
            } else {
                let divider = geometry.content.x + geometry.content.width.saturating_sub(1) / 2;
                let side = if app.prefs.layout == DiffLayout::Split {
                    if mouse.column == divider {
                        return None;
                    }
                    Some(if mouse.column < divider {
                        Side::Left
                    } else {
                        Side::Right
                    })
                } else {
                    None
                };
                app.select_content(
                    geometry.content_start + (mouse.row - geometry.content.y) as usize,
                    side,
                );
            }
        }
        _ => {}
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/ui.rs"]
mod tests;
