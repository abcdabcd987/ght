//! Ratatui paints only visible document rows. Source mapping lives in App.
use crate::{
    app::*,
    domain::{LineKind, safe_text},
    drafts::SubmissionState,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

const BG: Color = Color::Rgb(18, 22, 29);
const FG: Color = Color::Rgb(218, 225, 234);
const MUTED: Color = Color::Rgb(141, 155, 173);
const ACCENT: Color = Color::Rgb(103, 210, 193);
const SELECT: Color = Color::Rgb(39, 55, 70);

#[derive(Default, Clone, Copy)]
pub struct Geometry {
    pub sidebar: Rect,
    pub content: Rect,
    pub content_start: usize,
    pub sidebar_start: usize,
}

fn block(title: &str, focused: bool) -> Block<'_> {
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(if focused {
            ACCENT
        } else {
            Color::Rgb(62, 76, 94)
        }))
}
pub fn draw(frame: &mut Frame, app: &mut App) -> Geometry {
    let size = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(BG).fg(FG)), size);
    let layout = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(3),
    ])
    .split(size);
    frame.render_widget(Paragraph::new(vec![
        Line::from(vec![Span::styled(" ght ",Style::default().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::raw(format!("  {}  ·  @{}{}",app.repo,app.account,if app.demo{"  DEMO"}else{""}))]),
        Line::from(Span::styled(if app.page==Page::List {" Enter open   j/k navigate   Ctrl+r refresh   ? help   q quit"}
            else {" Tab focus   d diff   c comment   r review   D drafts   s submit   A approve   ? help"},Style::default().fg(MUTED))),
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
        Line::from(Span::styled(safe_text(&app.status),Style::default().fg(if app.unsaved{Color::LightRed}else{ACCENT}))),
        Line::from(Span::styled(format!("{draft_state} · {staged} staged · {}",app.state_path()),Style::default().fg(MUTED))),
        Line::from(Span::styled(if app.busy {"Working… existing content remains usable; q quits."}
            else {"↑↓/j k move · PgUp/PgDn page · h/l horizontal · / search current page · Esc back · q quit"},Style::default().fg(MUTED))),
    ]),layout[2]);
    let mut geometry = Geometry::default();
    app.input_suspended = size.width < 55 || size.height < 12;
    if app.input_suspended {
        frame.render_widget(Paragraph::new("Terminal too small. Resize to at least 55 × 12. Editing/publication paused. q saves/quits; x exports drafts.")
            .wrap(Wrap{trim:false}),layout[1]);
        return geometry;
    }
    if app.page == Page::List {
        let pane = block(" Open pull requests · first 100 ", true);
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
                    .highlight_style(Style::default().bg(SELECT))
                    .highlight_symbol("› "),
                inner,
                &mut state,
            );
            geometry.content_start = state.offset();
        }
    } else {
        let columns = Layout::horizontal([
            Constraint::Length((size.width / 4).clamp(20, 34)),
            Constraint::Min(20),
        ])
        .split(layout[1]);
        let drafts = app.focus == Focus::Drafts;
        let side_block = block(
            if drafts {
                " Drafts · Enter edit · Space stage "
            } else {
                " Files · Tab focus "
            },
            app.focus != Focus::Content,
        );
        geometry.sidebar = side_block.inner(columns[0]);
        frame.render_widget(side_block, columns[0]);
        let (items, selected) = if drafts {
            let mut items = vec![ListItem::new(vec![
                Line::raw("Review message"),
                Line::styled("overall summary", Style::default().fg(MUTED)),
            ])];
            if let Some(draft) = &app.draft {
                for c in &draft.comments {
                    items.push(ListItem::new(vec![
                        Line::from(format!(
                            "{} #{} {}:{}",
                            if c.staged { "[✓]" } else { "[ ]" },
                            c.id,
                            c.anchor.path(),
                            c.anchor.line()
                        )),
                        Line::from(Span::styled(
                            safe_text(c.body.lines().next().unwrap_or("(empty)")),
                            Style::default().fg(MUTED),
                        )),
                    ]));
                }
            }
            (items, app.selected_draft)
        } else {
            (
                app.pr.as_ref().map_or_else(Vec::new, |pr| {
                    pr.files
                        .iter()
                        .map(|f| {
                            ListItem::new(format!(
                                "{} {}",
                                f.status.chars().next().unwrap_or('?').to_ascii_uppercase(),
                                safe_text(&f.path)
                            ))
                        })
                        .collect()
                }),
                app.file,
            )
        };
        let mut state = ListState::default().with_selected(Some(selected));
        frame.render_stateful_widget(
            List::new(items)
                .highlight_style(Style::default().bg(SELECT))
                .highlight_symbol("› "),
            geometry.sidebar,
            &mut state,
        );
        geometry.sidebar_start = state.offset();
        let content_block = block(
            " PR page · d jump to changes · / search ",
            app.focus == Focus::Content,
        );
        geometry.content = content_block.inner(columns[1]);
        app.set_prose_width(geometry.content.width as usize);
        frame.render_widget(content_block, columns[1]);
        let height = geometry.content.height as usize;
        let start = app
            .cursor
            .saturating_sub(height / 2)
            .min(app.rows.len().saturating_sub(height));
        geometry.content_start = start;
        let lines: Vec<_> = app
            .rows
            .iter()
            .enumerate()
            .skip(start)
            .take(height)
            .map(|(index, row)| {
                let color = match row.kind {
                    LineKind::Added => Color::Rgb(143, 216, 161),
                    LineKind::Removed => Color::Rgb(241, 153, 153),
                    LineKind::Hunk => Color::Rgb(137, 177, 232),
                    _ => FG,
                };
                let style = Style::default().fg(color).bg(
                    if index == app.cursor && app.focus == Focus::Content {
                        SELECT
                    } else {
                        BG
                    },
                );
                Line::styled(row.text.clone(), style)
            })
            .collect();
        frame.render_widget(
            Paragraph::new(lines).scroll((0, app.horizontal)),
            geometry.content,
        );
    }
    if let Some(query) = &app.search {
        frame.render_widget(Clear, layout[2]);
        frame.render_widget(
            Paragraph::new(format!(
                "/ {query}\nSearch current loaded PR page/file only · Enter search · Esc cancel"
            ))
            .style(Style::default().fg(ACCENT).bg(BG)),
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
        editor.text.set_block(block(title, true));
        editor.text.set_style(Style::default().fg(FG).bg(BG));
        editor
            .text
            .set_cursor_line_style(Style::default().bg(SELECT));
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
                .style(Style::default().fg(FG).bg(BG))
                .block(block(
                    " Review preview · y publish · Esc cancel · a/c/r decision · ↑↓ scroll ",
                    true,
                )),
            area,
        );
    }
    if app.help {
        let area = centered(layout[1], 90, 95);
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(
            "READ\nEnter opens PR · Esc back · Ctrl+r refresh · q quit\nj/k or arrows move · PgUp/PgDn page · g/G top/bottom\nTab cycles files → content → drafts · d jumps to diff\nh/l scroll horizontally · / search current page · n/N matches\nClick a file/source line; mouse wheel scrolls the pane.\n\nREVIEW\nr overall message · c comment on selected source line\nEditors: Enter newline · Esc save/back · Ctrl+s save & stage inline\nD drafts · Enter/e edit · Space stage/unstage selected comment\ns preview a comment review · A preview approval · a/c/r decision\nOnly y inside preview publishes. Demo never publishes.\nx export drafts · Ctrl+x export while editing\n\nSCOPE\nUnified per-file API patches; missing patches explicitly unavailable.\nNo thread replies, CI logs, Git clone, syntax highlighting, or browser yet.\nAny key closes help.")
            .wrap(Wrap{trim:false}).style(Style::default().fg(FG).bg(BG)).block(block(" Help ",true)),area);
    }
    geometry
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
        || !matches!(
            mouse.kind,
            MouseEventKind::ScrollDown
                | MouseEventKind::ScrollUp
                | MouseEventKind::Down(MouseButton::Left)
        )
    {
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
                    app.file = (geometry.sidebar_start + row).min(
                        app.pr
                            .as_ref()
                            .map_or(0, |p| p.files.len().saturating_sub(1)),
                    );
                    app.rebuild_rows();
                    app.jump_diff();
                }
            } else {
                app.cursor = (geometry.content_start + (mouse.row - geometry.content.y) as usize)
                    .min(app.rows.len().saturating_sub(1));
            }
        }
        _ => {}
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/ui.rs"]
mod tests;
