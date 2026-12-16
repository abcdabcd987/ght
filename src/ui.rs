//! Ratatui paints only visible document rows. Source mapping lives in App.
pub(crate) mod ci;
mod conversation;
mod navigation;
mod overlays;
mod pointer;
mod review;
mod review_composer;
mod selection;
mod theme_picker;
mod web_summary;
use crate::{
    app::*,
    domain::{LineKind, Side, safe_text},
    drafts::SubmissionState,
    preferences::DiffLayout,
    shortcuts::{hints, key},
    theme::{PaintColors, Theme, rgb},
    viewport,
};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub navigation: Rect,
    pub stack_items: [Option<(Rect, u64)>; 20],
    pub ci_tree: Rect,
    pub ci_content: Rect,
    pub sidebar: Rect,
    pub content: Rect,
    pub content_start: usize,
    pub sidebar_start: usize,
    pub divider: u16,
    pub max_sidebar_width: u16,
    pub menus: [Rect; 5],
    pub menu_popup: Rect,
    pub menu_start: usize,
    pub local: Rect,
    pub editor: Rect,
    pub theme_picker: Rect,
    pub theme_tabs: [Rect; 2],
    pub theme_items: [Option<(Rect, usize)>; 12],
    pub help: Rect,
    pub help_tabs: [Rect; 4],
    pub draft_overview: bool,
    pub review_preview: Rect,
    pub conversation: Rect,
    pub review_choices: [Rect; 3],
    pub review_submit: Rect,
    pub review_cancel: Rect,
    pub review_composer: Rect,
    pub web_summary_sources: [Option<Rect>; 10],
    pub(crate) shortcuts: [Option<pointer::ShortcutHit>; 32],
    pub add_comment: Option<(Rect, usize, Side)>,
    pub ci_revision: u64,
    pub ci_tree_start: usize,
    pub ci_content_start: usize,
    pub(crate) ci_progress_row: Option<usize>,
    pub(crate) ci_owner: Option<pointer::CiOwner>,
    pub projection_generation: u64,
}

fn block<'a>(title: impl Into<Line<'a>>, focused: bool, theme: &Theme) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.bg)))
        .title_style(Style::default().fg(rgb(if focused { theme.focus } else { theme.muted })))
        .border_style(Style::default().fg(rgb(if focused {
            theme.accent
        } else {
            theme.separator()
        })))
}
fn pane<'a>(title: impl Into<Line<'a>>, focused: bool, theme: &Theme, sidebar: bool) -> Block<'a> {
    let mut title = title.into();
    if focused {
        title.spans.insert(0, Span::raw("▌"));
    }
    block(title, focused, theme)
        .borders(if sidebar {
            Borders::TOP | Borders::RIGHT
        } else {
            Borders::TOP
        })
        .border_style(Style::default().fg(rgb(theme.separator())))
        .style(Style::default().bg(rgb(if sidebar { theme.panel } else { theme.bg })))
}
pub(crate) fn canonical_keys_available(app: &App) -> bool {
    app.ci.view.is_none()
        && app.navigation.dialog.is_none()
        && !app.stack.popup
        && !app.conversation.active()
        && app.editor.is_none()
        && app.review_dialog.is_none()
        && app.theme_picker.is_none()
        && app.search.is_none()
        && app.local.pane.is_none()
        && app.menu.is_none()
        && !app.help
        && app.diagnostics.is_none()
        && !app.input_suspended
}
fn status_line(app: &App, theme: &Theme) -> Line<'static> {
    // Only exact, application-authored instruction suffixes are keycapped.
    // The operational message (including remote errors and recovery paths)
    // remains literal and is never treated as hint markup.
    let suffixes = [
        (
            " · Ctrl+r retry · x export drafts",
            " · `Ctrl+r` retry · `x` export drafts",
        ),
        (" · ? controls", " · `?` controls"),
        (" · Enter opens", " · `Enter` opens"),
        (
            " · d changes · r review · s finish review",
            " · `d` changes · `r` review · `s` finish review",
        ),
        (
            " · D drafts · s finish review",
            " · `D` drafts · `s` finish review",
        ),
        (" · s finish review", " · `s` finish review"),
        (" · n/N next/previous", " · `n/N` next/previous"),
    ];
    let mut line = Line::raw(safe_text(&app.status));
    for (plain, styled) in suffixes {
        if let Some(message) = app.status.strip_suffix(plain) {
            line = Line::raw(safe_text(message));
            if canonical_keys_available(app) {
                line.spans.extend(hints(theme, styled).spans);
            }
            break;
        }
    }
    if app.view_error.is_some() {
        line.spans.extend(
            if canonical_keys_available(app) {
                hints(theme, " · View preferences warning · `i` details")
            } else {
                Line::raw(" · View preferences warning")
            }
            .spans,
        );
    }
    if app.progress_error.is_some() {
        line.spans.extend(
            if canonical_keys_available(app) {
                hints(theme, " · Local progress blocked · `i` details")
            } else {
                Line::raw(" · Local progress blocked")
            }
            .spans,
        );
    }
    line
}
fn activity_controls(row: &crate::document::DocRow, blocked: Option<&str>) -> Line<'static> {
    let mut line = row
        .rich
        .clone()
        .unwrap_or_else(|| Line::raw(row.text.clone()));
    if blocked.is_some() {
        for span in &mut line.spans {
            if span.style.bg.is_some() && matches!(span.content.trim(), "R" | "U") {
                span.content = "".into();
                span.style = Style::default().add_modifier(Modifier::DIM);
            }
        }
    }
    line
}
fn paint_gap_hint(
    frame: &mut Frame,
    row: &crate::document::DocRow,
    area: Rect,
    theme: &Theme,
    hint: &'static str,
    compact: &'static str,
) {
    let full = hints(theme, hint);
    let hint = if row.text.chars().count() + full.width() + 4 <= area.width as usize {
        full
    } else {
        hints(theme, compact)
    };
    let width = hint.width() as u16;
    if area.width > width + 5 {
        frame.render_widget(
            Paragraph::new(hint).style(Style::default().fg(rgb(theme.muted)).bg(rgb(theme.panel))),
            Rect::new(area.right() - width - 1, area.y, width, 1),
        );
    }
}
// Use the existing title row rather than covering a selectable source row.
// Keep the basename on small terminals and never parse the path as a keycap.
fn file_bar(
    file: &crate::domain::ChangedFile,
    width: usize,
    theme: &Theme,
    controls: Line<'static>,
) -> Line<'static> {
    let path = Line::raw(safe_text(&file.path).replace(['\n', '\t'], " "));
    let stats = Line::from(vec![
        Span::styled(
            format!(" +{}", file.additions),
            Style::default().fg(rgb(theme.added)),
        ),
        Span::styled(
            format!(" −{} ", file.deletions),
            Style::default().fg(rgb(theme.removed)),
        ),
    ]);
    let budget = width.saturating_sub(3);
    let label = budget.saturating_sub(controls.width()).max(budget.min(15));
    let counts = file.status != "source" && label >= stats.width() + path.width().min(20);
    let room = label - if counts { stats.width() } else { 0 };
    let mut title = Line::raw(" ");
    let offset = if path.width() > room {
        path.width() - room + 1
    } else {
        0
    };
    let visible = viewport::window(&path, offset, room, Style::default().fg(rgb(theme.muted)));
    title.push_span(Span::styled(
        visible.to_string(),
        Style::default()
            .fg(rgb(theme.fg))
            .add_modifier(Modifier::BOLD),
    ));
    if counts {
        title.spans.extend(stats.spans);
    } else {
        title.push_span(" ");
    }
    title.spans.extend(controls.spans);
    title
}

pub fn draw(frame: &mut Frame, app: &mut App) -> Geometry {
    let frozen = app.selection.active();
    if let Some(geometry) = app.selection.render(frame, &app.theme().clone()) {
        return geometry;
    }
    if frozen {
        app.status = "Selection cleared after resize; drag to select again".into();
    }
    app.selection.painting = Default::default();
    let geometry = draw_view(frame, app);
    if crate::selection::available(app) {
        selection::capture(frame, app, geometry);
    }
    geometry
}
fn draw_view(frame: &mut Frame, app: &mut App) -> Geometry {
    let size = frame.area();
    let theme = app.theme().clone();
    let (bg, fg, muted, accent, select) = (
        rgb(theme.bg),
        rgb(theme.fg),
        rgb(theme.muted),
        rgb(theme.focus),
        rgb(theme.active_panel()),
    );
    frame.render_widget(Block::default().style(Style::default().bg(bg).fg(fg)), size);
    app.input_suspended = size.width < 55 || size.height < 12;
    if app.input_suspended {
        frame.render_widget(Paragraph::new(hints(&theme, "Terminal too small. Resize to at least 55 × 12. Editing/publication paused. `q` saves/quits; `x` exports drafts.")).wrap(Wrap{trim:false}),size);
        return Geometry::default();
    }
    let mut colors = std::mem::take(&mut app.paint_colors);
    // Keep chrome and right-aligned counts off the terminal's physical edge.
    let size = Rect {
        width: size.width.saturating_sub(1),
        ..size
    };
    app.sidebar_width_limit = size.width.saturating_sub(30).clamp(16, 200);
    let layout = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(if app.local.enabled { 3 } else { 2 }),
    ])
    .split(size);
    let mut geometry = Geometry::default();
    draw_header(frame, app, layout[0], &mut geometry, &theme);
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
    let unavailable = app.pr.as_ref().map_or(0, |pr| pr.unavailable_files());
    let safety = format!(
        "{draft_state} · {staged} staged{}",
        if unavailable > 0 {
            format!(" · {unavailable} unavailable")
        } else {
            String::new()
        }
    );
    let conversation_safety = if app.conversation.unsaved {
        "REPLY UNSAVED"
    } else if app.conversation.error.is_some() {
        "REPLY ERROR"
    } else if app.conversation.uncertain() {
        "REPLY UNCERTAIN"
    } else {
        ""
    };
    let safety = if app.ci_standalone.is_some() && !app.unsaved && conversation_safety.is_empty() {
        "read-only Actions".into()
    } else if conversation_safety.is_empty() {
        safety
    } else {
        format!("{conversation_safety} · {safety}")
    };
    // Object-specific controls belong to cards/panes/dialogs, never this global bar.
    let controls =
        if app.conversation.sending(app.busy) || (app.busy && app.review_dialog.is_some()) {
            "Awaiting confirmed outcome"
        } else if (app.unsaved && app.editor.is_some())
            || (app.conversation.unsaved && app.conversation.active())
        {
            "Unsaved work · recovery controls in editor"
        } else if app.conversation.active()
            || app.navigation.dialog.is_some()
            || app.stack.popup
            || app.review_dialog.is_some()
            || app.editor.is_some()
            || app.theme_picker.is_some()
            || app.help
            || app.diagnostics.is_some()
            || app.menu.is_some()
            || app.search.is_some()
            || app.local.pane.is_some()
        {
            "`Esc` back"
        } else if app.ci.view.is_some() {
            if app.ci_standalone.is_some() {
                "`Esc` quit · `Tab` focus"
            } else {
                "`Esc` PR · `Tab` focus"
            }
        } else if app.page == Page::List {
            "`Ctrl+r` refresh · `Ctrl+p` menu · `q` quit"
        } else {
            "`Tab` focus · `p` description · `d` changes · `P` activity"
        };
    frame.render_widget(
        Paragraph::new(status_line(app, &theme)).style(Style::default().fg(
            if app.unsaved || app.draft_error.is_some() || app.conversation.unsaved {
                rgb(theme.removed)
            } else {
                muted
            },
        )),
        Rect::new(layout[2].x, layout[2].y, layout[2].width, 1),
    );
    let safety_width = Line::raw(&safety).width().min(size.width as usize) as u16;
    let controls_y = layout[2].bottom() - 1;
    let controls_area = Rect::new(
        0,
        controls_y,
        size.width.saturating_sub(safety_width + 2),
        1,
    );
    let mut controls_line = hints(&theme, controls);
    if crate::selection::available(app) {
        let selection = hints(&theme, "`Ctrl+y` select");
        if controls_line.width() + selection.width() + 3 <= controls_area.width as usize {
            controls_line.spans.push(Span::raw(" · "));
            controls_line.spans.extend(selection.spans);
        } else {
            controls_line = hints(&theme, "`Ctrl+y` select · `Tab` focus");
        }
    }
    frame.render_widget(
        Paragraph::new(controls_line.clone()).style(Style::default().fg(muted)),
        controls_area,
    );
    pointer::shortcuts(
        frame,
        app,
        &mut geometry,
        &controls_line,
        controls_area,
        0,
        None,
    );
    frame.render_widget(
        Paragraph::new(safety).style(Style::default().fg(
            if draft_state == "saved locally" && conversation_safety.is_empty() {
                muted
            } else {
                rgb(theme.removed)
            },
        )),
        Rect::new(size.width - safety_width, controls_y, safety_width, 1),
    );
    if app.local.enabled {
        frame.render_widget(
            Paragraph::new(viewport::window(
                &Line::raw(safe_text(if app.local.status.is_empty() {
                    "Git: awaiting PR snapshot"
                } else {
                    &app.local.status
                })),
                0,
                size.width as usize,
                Style::default().fg(muted),
            ))
            .style(Style::default().fg(if app.local.failed {
                rgb(theme.removed)
            } else {
                rgb(theme.accent)
            })),
            Rect::new(size.x, layout[2].y + 1, size.width, 1),
        );
    }
    if app.ci.view.is_some() {
        ci::draw(frame, app, layout[1], &mut geometry, &theme);
    } else if app.page == Page::List {
        let pane = block(" Open pull requests · first 100 ", true, &theme)
            .title_bottom(hints(&theme, "`↑↓` select · `Enter` open"));
        let inner = pane.inner(layout[1]);
        geometry.content = inner;
        frame.render_widget(pane, layout[1]);
        if app.prs.is_empty() {
            frame.render_widget(Paragraph::new(hints(&theme, if app.busy {"Loading pull requests…"}else{"No open pull requests loaded. `Ctrl+r` retries. You can also launch with --pr NUMBER."})).wrap(Wrap{trim:false}),inner);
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
            app.list_view.resize(inner.height as usize, app.prs.len());
            let mut state = ListState::default()
                .with_offset(app.list_view.top)
                .with_selected(
                    app.list_view
                        .contains(app.selected_pr)
                        .then_some(app.selected_pr),
                );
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
        let side_block = pane(
            hints(
                &theme,
                if !canonical_keys_available(app) {
                    " Files "
                } else if drafts {
                    " Drafts · `Enter` edit · `Space` stage "
                } else {
                    if app.prefs.tree {
                        " Files · `Enter` open/fold · `f` flat "
                    } else {
                        " Files · `Enter` open/fold · `f` tree "
                    }
                },
            ),
            app.focus != Focus::Content,
            &theme,
            true,
        );
        geometry.divider = columns[0].right().saturating_sub(1);
        geometry.max_sidebar_width = size.width.saturating_sub(30).min(200);
        geometry.sidebar = side_block.inner(columns[0]);
        frame.render_widget(side_block, columns[0]);
        geometry.sidebar_start = draw_sidebar(frame, app, geometry.sidebar, &theme);
        geometry.content =
            pane(Line::default(), app.focus == Focus::Content, &theme, false).inner(columns[1]);
        app.set_content_width(geometry.content.width as usize);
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
        let (reply_position, inline_row, editor_height) = if drafts {
            (None, None, 0)
        } else {
            let height = geometry.content.height as usize;
            let reply_position = app.reply_position();
            let inline_row = app
                .editor
                .as_ref()
                .and_then(|e| e.row)
                .or(reply_position.map(|p| p.0));
            let editor_height = if inline_row.is_some() {
                app.editor
                    .as_ref()
                    .map(|e| e.text.lines().len().clamp(2, 8) + 2)
                    .or_else(|| {
                        app.conversation
                            .editor
                            .as_ref()
                            .map(|e| e.text.lines().len().clamp(2, 8) + 3)
                    })
                    .unwrap_or(0)
                    .min(height.saturating_sub(1))
            } else {
                0
            };
            let first_frame = app.content_view.height == 0;
            app.content_view
                .resize(height.saturating_sub(editor_height), app.rows.len());
            if first_frame {
                app.content_view.reveal(app.cursor, app.rows.len());
            }
            // Opening/growing an editor reveals only the space it needs. Source
            // rows and scroll coordinates never include the inserted composer.
            if let Some(row) = inline_row {
                app.content_view.reveal(row, app.rows.len());
            }
            (reply_position, inline_row, editor_height)
        };
        let pinned = app
            .rows
            .get(app.content_view.top)
            .filter(|_| !drafts)
            .and_then(crate::document::DocRow::pinned_file);
        let mut content_title = if let Some(file) = pinned
            && let Some(change) = app.pr.as_ref().and_then(|pr| pr.files.get(file))
        {
            let width = geometry.content.width as usize;
            let mut controls = Line::default();
            let mut offer = |label| {
                let action = hints(&theme, label);
                if controls.width() + action.width() + 18 <= width {
                    controls.spans.extend(action.spans);
                }
            };
            if canonical_keys_available(app) {
                if app.focus == Focus::Content && !app.content_view.contains(app.cursor) {
                    offer(if width >= 40 {
                        "`z` cursor offscreen "
                    } else {
                        "`z` cursor "
                    });
                } else if app.action_file() == Some(file) {
                    if app.focus == Focus::Content && app.can_comment() {
                        offer("`c` Comment ");
                    }
                    offer("`F` fold ");
                    offer("`V` reviewed ");
                }
                offer("`/` search ");
                if app.focus == Focus::Content
                    && app.content_view.contains(app.cursor)
                    && app.action_file() == Some(file)
                    && let Some(anchor) = app.current_anchor()
                {
                    let location = format!(
                        "{}:{} ",
                        if anchor.side() == Side::Left {
                            "L"
                        } else {
                            "R"
                        },
                        anchor.line()
                    );
                    if controls.width() + location.len() + 35 <= width {
                        controls.spans.insert(0, Span::raw(location));
                    }
                }
            }
            file_bar(change, width, &theme, controls)
        } else if !canonical_keys_available(app) {
            Line::raw(" PR page ")
        } else if drafts {
            hints(&theme, " Review drafts · `s` finish review · `A` approve ")
        } else {
            app.current_anchor().map_or_else(
                || hints(&theme, " PR page · `d` changes · `/` search "),
                |anchor| {
                    let mut title =
                        Line::raw(format!(" Diff · {:?}:{}", anchor.side(), anchor.line()));
                    if !app.content_view.contains(app.cursor) {
                        title
                            .spans
                            .extend(hints(&theme, " (offscreen · `z`)").spans);
                    }
                    if canonical_keys_available(app) && app.can_comment() {
                        title.spans.extend(hints(&theme, " · `c` Comment").spans);
                    }
                    title.spans.extend(hints(&theme, " · `/` search ").spans);
                    title
                },
            )
        };
        if pinned.is_none() && canonical_keys_available(app) && app.action_file().is_some() {
            content_title
                .spans
                .extend(hints(&theme, " · `F` fold · `V` reviewed").spans);
        }
        let mut title_hits = content_title.clone();
        if app.focus == Focus::Content {
            title_hits.spans.insert(0, Span::raw("▌"));
        }
        let content_block = pane(content_title, app.focus == Focus::Content, &theme, false);
        frame.render_widget(content_block, columns[1]);
        pointer::shortcuts(
            frame,
            app,
            &mut geometry,
            &title_hits,
            Rect::new(columns[1].x, columns[1].y, columns[1].width, 1),
            0,
            None,
        );
        if drafts {
            geometry.draft_overview = true;
            let inner = geometry.content;
            let lines =
                review::overview(app, inner.width.saturating_sub(4).max(1) as usize, &theme);
            app.draft_preview_scroll = app
                .draft_preview_scroll
                .min(lines.len().saturating_sub(inner.height as usize));
            frame.render_widget(
                Paragraph::new(
                    lines
                        .into_iter()
                        .skip(app.draft_preview_scroll)
                        .take(inner.height as usize)
                        .collect::<Vec<_>>(),
                )
                .style(Style::default().fg(fg).bg(bg)),
                Rect::new(
                    inner.x + 2,
                    inner.y,
                    inner.width.saturating_sub(4),
                    inner.height,
                ),
            );
        } else {
            let start = app.content_view.top;
            geometry.content_start = start;
            let active_activity = app.active_activity_rows();
            for (index, row) in app
                .rows
                .iter()
                .enumerate()
                .skip(start)
                .take(app.content_view.height)
            {
                let insertion = if inline_row.is_some_and(|r| index > r) {
                    editor_height
                } else {
                    0
                };
                let rect = Rect::new(
                    geometry.content.x,
                    geometry.content.y + (index - start + insertion) as u16,
                    geometry.content.width,
                    1,
                );
                paint_row(
                    frame,
                    row,
                    rect,
                    index == app.cursor && app.focus == Focus::Content,
                    RowView {
                        layout: app.prefs.layout,
                        horizontal: app.horizontal,
                        side: app.side,
                        file_review: main_file_review(app, row),
                        actions_blocked: app.conversation_action_block(),
                        actions_active: canonical_keys_available(app)
                            && active_activity
                                .as_ref()
                                .is_some_and(|range| range.contains(&index)),
                    },
                    &theme,
                    &mut colors,
                );
                if canonical_keys_available(app) {
                    if active_activity
                        .as_ref()
                        .is_some_and(|range| range.contains(&index))
                        && row.activity_role == crate::document::ActivityRow::Controls
                    {
                        let line = activity_controls(row, app.conversation_action_block());
                        let mut area = if row.is_split_right(app.prefs.layout) {
                            right_pane(rect)
                        } else {
                            rect
                        };
                        if row.review_rail != crate::document::ReviewRail::None {
                            let indent = area.width.min(3);
                            area.x += indent;
                            area.width -= indent;
                        }
                        pointer::shortcuts(
                            frame,
                            app,
                            &mut geometry,
                            &line,
                            area,
                            app.horizontal,
                            Some(index),
                        );
                    }
                    pointer::diff_comment(frame, app, &mut geometry, index, rect);
                }
                if canonical_keys_available(app)
                    && app.horizontal == 0
                    && matches!(row.band, Some(crate::document::Band::Gap { .. }))
                {
                    let (hint, compact) = if !app.local.enabled {
                        ("`o` context · Git disabled", "Git off")
                    } else if app.local.paused {
                        ("Git paused · `Ctrl+g` resume", "Git paused")
                    } else if app.local.failed {
                        ("Git failed · `Ctrl+g` retry", "Git failed")
                    } else if app.local.qualified {
                        ("`o` +30 lines / full file", "`o` context")
                    } else {
                        ("`o` context · Git not ready", "Git waiting")
                    };
                    paint_gap_hint(frame, row, rect, &theme, hint, compact);
                }
            }
            if let Some(row) = inline_row {
                let space = Rect::new(
                    geometry.content.x,
                    geometry.content.y + (row - start + 1) as u16,
                    geometry.content.width,
                    editor_height as u16,
                );
                frame.render_widget(Block::default().style(Style::default().bg(bg)), space);
                let side = app
                    .editor
                    .as_ref()
                    .and_then(|e| e.anchor.as_ref())
                    .map(|anchor| anchor.side());
                let half = space.width.saturating_sub(1) / 2;
                let split = app.prefs.layout == DiffLayout::Split
                    && half >= 28
                    && (side.is_some()
                        || reply_position.is_some_and(|(_, placement, _)| {
                            matches!(placement, crate::document::RowPlacement::SplitRight { .. })
                        }));
                let area = if split {
                    if side == Some(Side::Left) {
                        Rect::new(space.x, space.y, half, space.height)
                    } else {
                        Rect::new(
                            space.x + half + 1,
                            space.y,
                            space.width - half - 1,
                            space.height,
                        )
                    }
                } else {
                    space // narrow terminals retain the anchor and a usable composer
                };
                if app.conversation.editor.is_some() {
                    geometry.conversation = area;
                } else {
                    geometry.editor = area;
                }
            }
        }
    }
    if let Some(query) = &app.search {
        frame.render_widget(Clear, layout[2]);
        frame.render_widget(
            Paragraph::new(vec![
                Line::raw(format!("/ {query}")),
                hints(
                    &theme,
                    "Loaded page/file only · `Enter` search · `Esc` cancel",
                ),
            ])
            .style(Style::default().fg(accent).bg(bg)),
            layout[2],
        );
    }
    if app
        .editor
        .as_ref()
        .is_some_and(|e| e.target == EditTarget::Review)
    {
        geometry.shortcuts = [None; 32];
        review_composer::draw(frame, app, layout[1], &mut geometry, &theme);
    } else if let Some(editor) = &mut app.editor {
        let attached = editor.row.is_some();
        let area = if attached {
            geometry.editor
        } else {
            overlays::area(
                layout[1],
                88,
                (editor.text.lines().len() + 6).clamp(12, 22) as u16,
            )
        };
        geometry.editor = area;
        if attached {
            frame.render_widget(Clear, area);
        } else {
            overlays::surface(frame, layout[1], area, &theme, true);
        }
        let title = if let Some(anchor) = &editor.anchor {
            format!(
                " {}{} · {}{} ",
                if anchor.side() == Side::Left {
                    "L"
                } else {
                    "R"
                },
                anchor.line(),
                if attached { "" } else { "DETACHED · " },
                safe_text(anchor.path())
            )
        } else {
            " Review message · always included ".into()
        };
        let title = viewport::window(
            &Line::raw(title),
            0,
            area.width.saturating_sub(2) as usize,
            Style::default().fg(accent),
        );
        let controls = if app.unsaved {
            if area.width >= 44 {
                "`Ctrl+x` export · `Ctrl+r` reload exported"
            } else {
                "`^X` export · `^R` reload"
            }
        } else if area.width >= 50 {
            if editor.anchor.is_some() {
                "`Esc` save · `Ctrl+s` stage · `Ctrl+x` export"
            } else {
                "`Esc` save · `Ctrl+s` save · `Ctrl+x` export"
            }
        } else {
            "`Esc` save · `^S` · `^X`"
        };
        let border = overlays::block("", &theme)
            .border_type(BorderType::Rounded)
            .title_top(title)
            .title_bottom(hints(&theme, controls))
            .style(Style::default().fg(fg).bg(rgb(theme.panel)));
        editor.text.set_block(border);
        editor
            .text
            .set_style(Style::default().fg(fg).bg(rgb(theme.panel)));
        editor
            .text
            .set_cursor_line_style(Style::default().bg(rgb(theme.active_panel())));
        frame.render_widget(&editor.text, area);
        pointer::shortcuts(
            frame,
            app,
            &mut geometry,
            &hints(&theme, controls),
            Rect::new(
                area.x + 1,
                area.bottom().saturating_sub(1),
                area.width.saturating_sub(2),
                1,
            ),
            0,
            None,
        );
    }
    if let Some(dialog) = &mut app.review_dialog {
        let area = overlays::area(layout[1], 94, 27);
        geometry.review_preview = area;
        overlays::surface(frame, layout[1], area, &theme, true);
        let request = &dialog.request;
        let mut title = Line::raw(if app.busy {
            " Sending review · "
        } else {
            " Review preview · "
        });
        title
            .spans
            .push(review::decision(request.decision(), &theme));
        if app.demo {
            title.spans.push(Span::raw(" · DEMO"));
        }
        let controls = if app.busy {
            "Awaiting outcome"
        } else if app.demo {
            "`a/c/r` decision · `↑↓` scroll · `Esc` back"
        } else {
            "`y` publish · `a/c/r` decision · `Esc` cancel"
        };
        let panel = overlays::block(title, &theme).title_bottom(hints(&theme, controls));
        let inner = panel.inner(area);
        frame.render_widget(panel, area);
        let body_area = Rect::new(
            inner.x + 1,
            inner.y,
            inner.width.saturating_sub(2),
            inner.height,
        );
        let mut lines = review::preview(
            request,
            &app.repo,
            dialog.excluded,
            body_area.width as usize,
            &theme,
        );
        if app.busy {
            lines.push(Line::raw(
                "Sending review. Await the outcome before further actions.",
            ));
        } else if !app.demo {
            lines.push(hints(&theme, "`y` CONFIRM AND PUBLISH"));
        }
        if !app.busy {
            lines.push(hints(
                &theme,
                "`a` approve · `c` comment · `r` request changes",
            ));
            lines.push(hints(&theme, "`↑↓` / `PgUp/PgDn` scroll · `Esc` cancel"));
        }
        dialog.scroll = dialog
            .scroll
            .min(lines.len().saturating_sub(body_area.height as usize));
        let visible: Vec<_> = lines
            .into_iter()
            .skip(dialog.scroll)
            .take(body_area.height as usize)
            .collect();
        frame.render_widget(
            Paragraph::new(visible).style(Style::default().fg(fg).bg(rgb(theme.panel))),
            body_area,
        );
    }
    theme_picker::draw(frame, app, layout[1], &mut geometry, &theme);
    navigation::draw(frame, app, layout[1], &mut geometry, &theme);
    if app.conversation.editor.is_some() {
        conversation::draw_editor(frame, app, &mut geometry, &theme);
    } else if app.conversation.active() {
        geometry.conversation = conversation::draw(frame, app, layout[1], &theme);
    }
    if app.help {
        let area = overlays::area(layout[1], 78, 23);
        geometry.help = area;
        overlays::surface(frame, layout[1], area, &theme, true);
        let panel = overlays::block(" Help ", &theme)
            .title_bottom(hints(&theme, "`↑↓` scroll · `←→` pages · `Esc` close"));
        let inner = panel.inner(area);
        frame.render_widget(panel, area);
        for (i, (name, _)) in overlays::HELP.iter().enumerate() {
            let x = inner.x + inner.width * i as u16 / 4;
            let end = inner.x + inner.width * (i + 1) as u16 / 4;
            let tab = Rect::new(x, inner.y, end - x, 1);
            geometry.help_tabs[i] = tab;
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    key(&theme, ["1", "2", "3", "4"][i]),
                    Span::raw(format!(" {name}")),
                ]))
                .style(
                    Style::default()
                        .fg(if i == app.help_page { fg } else { muted })
                        .bg(if i == app.help_page {
                            select
                        } else {
                            rgb(theme.panel)
                        })
                        .add_modifier(if i == app.help_page {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                tab,
            );
            pointer::highlight(frame, app, tab, true);
        }
        let body = Rect::new(
            inner.x + 1,
            inner.y + 1,
            inner.width.saturating_sub(2),
            inner.height.saturating_sub(1),
        );
        let lines = overlays::help_lines(app.help_page, body.width as usize, &theme);
        app.help_scroll = app
            .help_scroll
            .min(lines.len().saturating_sub(body.height as usize));
        frame.render_widget(
            Paragraph::new(
                lines
                    .into_iter()
                    .skip(app.help_scroll)
                    .take(body.height as usize)
                    .collect::<Vec<_>>(),
            )
            .style(Style::default().fg(fg).bg(rgb(theme.panel))),
            body,
        );
    }
    if let Some(mut scroll) = app.diagnostics {
        let area = overlays::area(layout[1], 100, 26);
        overlays::surface(frame, layout[1], area, &theme, true);
        let mut body = format!(
            "{}\n\nProfile: {}\nAccount: @{}\nTheme: {}\nComparison: {}\n{}",
            safe_text(&app.status),
            safe_text(&app.state_path()),
            safe_text(&app.account),
            theme.id,
            app.pr.as_ref().map_or_else(
                || "not loaded".into(),
                |pr| format!("{} → {}", pr.base_sha, pr.summary.head_sha)
            ),
            app.view_error
                .as_deref()
                .or(app.syntax_status())
                .unwrap_or("No view/syntax errors.")
        );
        if let Some(pr) = &app.pr {
            if let Some(summary) = pr.coverage_summary() {
                body.push_str(&format!("\n\n{summary}\n"));
            }
            for file in pr.files.iter().filter(|f| f.coverage.is_unavailable()) {
                body.push_str(&format!(
                    "\n! {}: {}\n",
                    safe_text(&file.path),
                    safe_text(&file.coverage.explanation())
                ));
            }
            for warning in &pr.warnings {
                body.push_str(&format!("\nNotice: {}\n", safe_text(warning)));
            }
        }
        if app.local.enabled {
            body.push_str(&format!(
                "\n\n{}\nLocal views are read-only; API anchors alone authorize inline reviews.\n",
                safe_text(&app.local.status)
            ));
            for detail in &app.local.details {
                body.push_str(&format!("\n{}\n", safe_text(detail)));
            }
        }
        if let Some(error) = &app.progress_error {
            body.push_str(&format!(
                "\nLocal review progress blocked: {}\n",
                safe_text(error)
            ));
        }
        let lines = textwrap::wrap(&body, area.width.saturating_sub(2).max(1) as usize)
            .into_iter()
            .map(|l| Line::raw(l.into_owned()))
            .collect::<Vec<_>>();
        scroll = scroll.min(
            lines
                .len()
                .saturating_sub(area.height.saturating_sub(2) as usize),
        );
        frame.render_widget(
            Paragraph::new(
                lines
                    .into_iter()
                    .skip(scroll)
                    .take(area.height as usize)
                    .collect::<Vec<_>>(),
            )
            .style(Style::default().fg(fg).bg(rgb(theme.panel)))
            .block(overlays::block(
                hints(&theme, " Diagnostics · `↑↓` scroll · `Esc` back "),
                &theme,
            )),
            area,
        );
        app.diagnostics = Some(scroll);
    }
    if let Some(menu) = app.menu {
        let items = crate::menu::items(menu.category);
        let width = 40.min(size.width);
        let height = (items.len() as u16 + 2).min(layout[2].y.saturating_sub(2));
        let area = Rect::new(
            geometry.menus[menu.category].x.min(size.right() - width),
            1,
            width,
            height,
        );
        let count = height.saturating_sub(2) as usize;
        let start = menu.item.saturating_sub(count.saturating_sub(1));
        geometry.menu_popup = area;
        geometry.menu_start = start;
        overlays::surface(
            frame,
            Rect::new(size.x, size.y, size.width, layout[2].y),
            area,
            &theme,
            false,
        );
        frame.render_widget(
            overlays::block(hints(&theme, " `↑↓` choose · `←→` menu "), &theme)
                .title_bottom(hints(&theme, "`Enter` open · `Esc` close"))
                .style(Style::default().fg(fg).bg(rgb(theme.panel))),
            area,
        );
        for (i, item) in items.iter().enumerate().skip(start).take(count) {
            let y = area.y + 1 + (i - start) as u16;
            let rect = Rect::new(area.x + 1, y, width - 2, 1);
            let style = Style::default()
                .fg(fg)
                .bg(if i == menu.item || pointer::over(app, rect) {
                    select
                } else {
                    rgb(theme.panel)
                });
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::raw(format!(
                        "{:<width$}",
                        item.label,
                        width = (width as usize).saturating_sub(item.shortcut.len() + 4)
                    )),
                    key(&theme, item.shortcut),
                ]))
                .style(style),
                rect,
            );
            pointer::highlight(frame, app, rect, true);
        }
    }
    if app.local.pane.is_some() {
        geometry.local = draw_local(frame, app, layout[1], &theme, &mut colors);
    }
    web_summary::draw(frame, app, &mut geometry, &theme);
    app.paint_colors = colors;
    geometry.projection_generation = app.projection_generation;
    geometry
}
fn draw_local(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    theme: &Theme,
    colors: &mut PaintColors,
) -> Rect {
    use crate::reading::Pane;
    let context_hint = app.local.context.as_ref().map(|(_, size)| {
        if *size == crate::local::ContextSize::Expanded {
            "`o` full file"
        } else {
            "`o` original diff"
        }
    });
    frame.render_widget(Clear, area);
    let pane = block(
        hints(
            theme,
            " Local Git · read-only · `Esc` back · `Ctrl+g` cancel ",
        ),
        true,
        theme,
    )
    .title_bottom(context_hint.map_or_else(Line::default, |text| hints(theme, text)))
    .style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.bg)));
    let inner = pane.inner(area);
    frame.render_widget(pane, area);
    match app.local.pane.as_mut().unwrap() {
        Pane::Query(query) => {
            frame.render_widget(
                Paragraph::new(vec![
                    Line::raw("Repository search at PR head (literal, case-sensitive)"),
                    Line::raw(format!("> {query}")),
                    hints(theme, "`Enter` search · `Esc` back"),
                    Line::raw("Search prepares missing blobs; binary files/submodules excluded."),
                ])
                .wrap(Wrap { trim: false }),
                inner,
            );
        }
        Pane::Waiting(message) | Pane::Error(message) => {
            frame.render_widget(
                Paragraph::new(safe_text(message)).wrap(Wrap { trim: false }),
                inner,
            );
        }
        Pane::Search(search) => {
            let title = format!(
                "{} matches{} for {:?}",
                search.result.hits.len(),
                if search.result.limited {
                    " (first 500; limited)"
                } else {
                    " in head text files"
                },
                search.result.query
            );
            let mut title = Line::raw(safe_text(&title));
            title
                .spans
                .extend(hints(theme, " · `Enter` opens · `/` new query").spans);
            frame.render_widget(
                Paragraph::new(title),
                Rect::new(inner.x, inner.y, inner.width, 1),
            );
            search.view.resize(
                inner.height.saturating_sub(1) as usize,
                search.result.hits.len(),
            );
            search
                .view
                .reveal(search.selected, search.result.hits.len());
            for (i, hit) in search
                .result
                .hits
                .iter()
                .enumerate()
                .skip(search.view.top)
                .take(search.view.height)
            {
                let label = Line::raw(format!(
                    "{} {}:{}  {}",
                    if i == search.selected { "›" } else { " " },
                    safe_text(&hit.path),
                    hit.line,
                    safe_text(&hit.text)
                ));
                frame.render_widget(
                    Paragraph::new(viewport::window(
                        &label,
                        0,
                        inner.width as usize,
                        Style::default(),
                    ))
                    .style(Style::default().bg(rgb(
                        if i == search.selected {
                            theme.active_panel()
                        } else {
                            theme.bg
                        },
                    ))),
                    Rect::new(
                        inner.x,
                        inner.y + 1 + (i - search.view.top) as u16,
                        inner.width,
                        1,
                    ),
                );
            }
        }
        Pane::Document(doc) => {
            let first = doc.view.height == 0;
            doc.view
                .resize(inner.height.saturating_sub(1) as usize, doc.rows.len());
            if first {
                doc.view.reveal(doc.cursor, doc.rows.len());
            }
            let mut title = Line::raw(safe_text(&doc.title));
            if let Some(file) = doc
                .rows
                .get(doc.view.top)
                .and_then(crate::document::DocRow::pinned_file)
                .and_then(|index| doc.pr.files.get(index))
            {
                let path = safe_text(&file.path);
                if let Some(rest) = doc.title.strip_prefix(&path)
                    && (rest.starts_with(" · ") || rest.starts_with(" @ "))
                {
                    title = Line::raw(safe_text(rest.trim_start()));
                }
                title = file_bar(file, inner.width as usize, theme, title);
            }
            frame.render_widget(
                Paragraph::new(viewport::window(
                    &title,
                    0,
                    inner.width as usize,
                    Style::default().fg(rgb(theme.muted)),
                )),
                Rect::new(inner.x, inner.y, inner.width, 1),
            );
            let code_width = if doc.layout == DiffLayout::Split {
                inner.width.saturating_sub(1) as usize / 2
            } else {
                inner.width as usize
            };
            doc.horizontal_limit = doc
                .source_width
                .saturating_sub(code_width)
                .max(doc.band_width.saturating_sub(inner.width as usize));
            if doc.horizontal_limit > 0 {
                doc.horizontal_limit += 2;
            }
            doc.horizontal = doc.horizontal.min(doc.horizontal_limit);
            if doc.rows.is_empty() {
                frame.render_widget(Paragraph::new("No textual differences between these heads. See the comparison title for base changes."), Rect::new(inner.x, inner.y+1, inner.width, inner.height.saturating_sub(1)));
            }
            for (i, row) in doc
                .rows
                .iter()
                .enumerate()
                .skip(doc.view.top)
                .take(doc.view.height)
            {
                paint_row(
                    frame,
                    row,
                    Rect::new(
                        inner.x,
                        inner.y + 1 + (i - doc.view.top) as u16,
                        inner.width,
                        1,
                    ),
                    i == doc.cursor,
                    RowView {
                        layout: doc.layout,
                        horizontal: doc.horizontal,
                        side: doc.side,
                        file_review: None,
                        actions_blocked: None,
                        actions_active: false,
                    },
                    theme,
                    colors,
                );
                if doc.horizontal == 0
                    && matches!(row.band, Some(crate::document::Band::Gap { .. }))
                    && let Some(hint) = context_hint
                {
                    paint_gap_hint(
                        frame,
                        row,
                        Rect::new(
                            inner.x,
                            inner.y + 1 + (i - doc.view.top) as u16,
                            inner.width,
                            1,
                        ),
                        theme,
                        hint,
                        "`o`",
                    );
                }
            }
        }
    }
    inner
}
fn draw_header(frame: &mut Frame, app: &App, area: Rect, geometry: &mut Geometry, theme: &Theme) {
    let muted = Style::default().fg(rgb(theme.muted));
    frame.render_widget(
        Paragraph::new(" ght ").style(
            Style::default()
                .fg(rgb(theme.bg))
                .bg(rgb(theme.focus))
                .add_modifier(Modifier::BOLD),
        ),
        Rect::new(area.x, area.y, 5, 1),
    );
    let mut x = area.x + 7;
    for (i, label) in crate::menu::CATEGORIES.iter().enumerate() {
        let rect = Rect::new(x, area.y, label.len() as u16 + 2, 1);
        geometry.menus[i] = rect;
        frame.render_widget(
            Paragraph::new(format!(" {label} ")).style(
                if app.menu.is_some_and(|m| m.category == i)
                    || ((canonical_keys_available(app) || app.menu.is_some())
                        && pointer::over(app, rect))
                {
                    muted.bg(rgb(theme.active_panel())).fg(rgb(theme.focus))
                } else {
                    muted
                },
            ),
            rect,
        );
        x += rect.width + 1;
    }
    if area.width > 85 && !crate::navigation::available(app) {
        let mut label = if canonical_keys_available(app) {
            hints(theme, "`Ctrl+p` menus · ")
        } else {
            Line::default()
        };
        label.spans.push(Span::raw(format!(
            "{}{}",
            theme.id,
            if app.demo { " · DEMO" } else { "" }
        )));
        frame.render_widget(
            Paragraph::new(label).style(muted),
            Rect::new(x + 2, area.y, area.width.saturating_sub(x + 2), 1),
        );
    }
    navigation::header(frame, app, area, geometry, theme, x);
    if let Some(entry) = &app.ci_standalone {
        let selected = app.ci.view.as_ref().and_then(|v| v.run);
        let run = app
            .ci
            .detail
            .as_ref()
            .filter(|d| Some(d.run.key) == selected)
            .map(|d| &d.run)
            .or_else(|| entry.summary.runs.iter().find(|r| Some(r.key) == selected));
        let title = run
            .map(|r| r.title.as_str())
            .unwrap_or("Loading selected run…");
        frame.render_widget(
            Paragraph::new(vec![
                Line::raw(format!(" {} · Actions · read-only", app.repo)),
                Line::raw(format!(
                    " {} · commit {} · no PR draft loaded",
                    title,
                    entry.run.head.chars().take(12).collect::<String>()
                )),
            ])
            .style(muted),
            Rect::new(area.x, area.y + 1, area.width, 2),
        );
    } else if let Some(pr) = &app.pr
        && app.page == Page::Review
    {
        let context = &pr.context;
        let total = context
            .changed_files
            .unwrap_or(pr.files.len() as u64)
            .max(pr.files.len() as u64);
        let reviewed = app.reviewed_count();
        let additions = context.additions.unwrap_or_else(|| {
            pr.files
                .iter()
                .fold(0u64, |s, f| s.saturating_add(f.additions))
        });
        let deletions = context.deletions.unwrap_or_else(|| {
            pr.files
                .iter()
                .fold(0u64, |s, f| s.saturating_add(f.deletions))
        });
        let mut totals = Line::from(vec![
            Span::raw(format!("{total} files ")),
            Span::styled(
                format!("+{additions}"),
                Style::default().fg(rgb(theme.added)),
            ),
            Span::raw(" "),
            Span::styled(
                format!("−{deletions}"),
                Style::default().fg(rgb(theme.removed)),
            ),
            Span::raw(" · "),
        ]);
        if area.width >= 100 {
            let filled = (reviewed as u128 * 6 / u128::from(total.max(1))).min(6) as usize;
            totals.spans.push(Span::styled(
                format!("{}{} ", "▰".repeat(filled), "▱".repeat(6 - filled)),
                Style::default().fg(rgb(theme.accent)),
            ));
        }
        totals
            .spans
            .push(Span::raw(format!("{reviewed}/{total} local")));
        if app.progress_error.is_some() {
            totals.spans.push(Span::raw(" !"));
        }
        if app.diff_pending
            && (context.changed_files.is_none()
                || context.additions.is_none()
                || context.deletions.is_none())
        {
            totals = Line::raw(if app.busy {
                "Loading diff… · local progress pending"
            } else {
                "Diff incomplete · Ctrl+r retry"
            });
        }
        let stats_width = (totals.width() as u16).min(area.width.saturating_sub(10));
        let state_color = match context.state {
            crate::domain::PrState::Open => theme.added,
            crate::domain::PrState::Closed => theme.removed,
            crate::domain::PrState::Merged => theme.focus,
            _ => theme.muted,
        };
        let title = Line::from(vec![
            Span::styled(
                format!(" {} ", context.state.label()),
                Style::default().fg(rgb(state_color)).bg(rgb(theme.panel)),
            ),
            Span::styled(
                format!(" #{}  {}", pr.summary.number, safe_text(&pr.summary.title)),
                Style::default().add_modifier(Modifier::BOLD),
            ),
        ]);
        frame.render_widget(
            Paragraph::new(viewport::window(
                &title,
                0,
                area.width.saturating_sub(stats_width + 2) as usize,
                muted,
            )),
            Rect::new(
                area.x,
                area.y + 1,
                area.width.saturating_sub(stats_width + 2),
                1,
            ),
        );
        frame.render_widget(
            Paragraph::new(totals).style(muted),
            Rect::new(area.right() - stats_width, area.y + 1, stats_width, 1),
        );
        // Auxiliary documents do not own the canonical layout shortcuts.
        let mut modes = if canonical_keys_available(app) {
            let mut line = hints(
                theme,
                if area.width < 90 {
                    "`1` U · `2` S"
                } else {
                    "`1` Unified · `2` Split"
                },
            );
            let active = if app.prefs.layout == DiffLayout::Unified {
                1
            } else {
                3
            };
            line.spans[active].style = line.spans[active]
                .style
                .fg(rgb(theme.accent))
                .add_modifier(Modifier::UNDERLINED);
            line
        } else {
            Line::raw(format!("{:?}", app.prefs.layout))
        };
        if area.width < 90 && canonical_keys_available(app) {
            let label = if app.stack.data.is_some() {
                app.stack.label(pr.summary.number)
            } else {
                "Stack".into()
            };
            modes.spans.extend(hints(theme, " · `Ctrl+k` ").spans);
            modes.spans.push(Span::raw(label));
        }
        if area.width >= 110 {
            modes.spans.push(Span::raw(format!(
                " · {} · {}",
                if app.prefs.all_files {
                    "all files"
                } else {
                    "per file"
                },
                if app.prefs.markdown {
                    "Markdown"
                } else {
                    "raw"
                }
            )));
        }
        let mode_width = (modes.width() as u16).min(area.width.saturating_sub(10));
        let branch = format!(
            " {}  ·  {} ← {}  ·  @{}",
            app.repo,
            context.base_branch.as_deref().unwrap_or("base"),
            context.head_branch.as_deref().unwrap_or("head"),
            pr.summary.author
        );
        frame.render_widget(
            Paragraph::new(viewport::window(
                &Line::raw(safe_text(&branch)),
                0,
                area.width.saturating_sub(mode_width + 2) as usize,
                muted,
            ))
            .style(muted),
            Rect::new(
                area.x,
                area.y + 2,
                area.width.saturating_sub(mode_width + 2),
                1,
            ),
        );
        let mode_area = Rect::new(area.right() - mode_width, area.y + 2, mode_width, 1);
        frame.render_widget(Paragraph::new(modes.clone()).style(muted), mode_area);
        pointer::shortcuts(frame, app, geometry, &modes, mode_area, 0, None);
    } else {
        frame.render_widget(
            Paragraph::new(vec![
                Line::raw(format!(" {} · Open pull requests", app.repo)),
                {
                    let mut line = Line::raw(format!(" @{}", safe_text(&app.account)));
                    line.spans
                        .extend(hints(theme, " · `Enter` opens a PR · `Ctrl+r` retries").spans);
                    line
                },
            ])
            .style(muted),
            Rect::new(area.x, area.y + 1, area.width, 2),
        );
    }
}
fn draw_sidebar(frame: &mut Frame, app: &mut App, area: Rect, theme: &Theme) -> usize {
    let drafts = app.focus == Focus::Drafts;
    let selected = if drafts {
        app.selected_draft
    } else {
        app.sidebar_cursor
    };
    let mut draft_lines = vec![vec![
        Line::raw("Review message"),
        Line::raw("Always included"),
    ]];
    if drafts && let Some(draft) = &app.draft {
        for c in &draft.comments {
            draft_lines.push(vec![
                Line::styled(
                    format!(
                        "{} #{} · {}{}",
                        if c.staged { "STAGED" } else { "UNSTAGED" },
                        c.id,
                        if c.anchor.side() == Side::Left {
                            "L"
                        } else {
                            "R"
                        },
                        c.anchor.line()
                    ),
                    Style::default()
                        .fg(rgb(if c.staged { theme.added } else { theme.muted }))
                        .add_modifier(Modifier::BOLD),
                ),
                Line::raw(safe_text(c.anchor.path())),
            ]);
        }
    }
    let row_height = if drafts { 2 } else { 1 };
    let len = if drafts {
        draft_lines.len()
    } else {
        crate::sidebar::row_count(&app.sidebar_entries)
    };
    let view = if drafts {
        &mut app.draft_view
    } else {
        &mut app.sidebar_view
    };
    view.resize(area.height as usize / row_height, len);
    let top = view.top;
    let stats_width = if drafts || area.width < 28 {
        0
    } else {
        app.pr
            .as_ref()
            .map_or(0, |pr| {
                pr.files
                    .iter()
                    .map(|f| format!("+{} −{}", f.additions, f.deletions).chars().count())
                    .max()
                    .unwrap_or(0)
            })
            .min(area.width as usize / 2)
    };
    let path_width = (area.width as usize).saturating_sub(if drafts { 2 } else { 5 + stats_width });
    app.sidebar_horizontal_limit = if drafts {
        draft_lines
            .iter()
            .flatten()
            .map(Line::width)
            .max()
            .unwrap_or(0)
            .saturating_sub(path_width.saturating_sub(2))
    } else {
        app.sidebar_entries
            .iter()
            .filter(|e| {
                e.file().is_some()
                    || e.directory().is_some()
                    || e.activity().is_some()
                    || matches!(e.target, crate::sidebar::Target::Ci(_))
            })
            .map(|e| {
                (e.lines()
                    .iter()
                    .map(|line| unicode_width::UnicodeWidthStr::width(line.as_str()))
                    .max()
                    .unwrap_or(0)
                    + unicode_width::UnicodeWidthStr::width(sidebar_prefix(app, e)))
                .saturating_sub(
                    if e.activity().is_some() || matches!(e.target, crate::sidebar::Target::Ci(_)) {
                        area.width.saturating_sub(6) as usize
                    } else {
                        path_width.saturating_sub(2)
                    },
                )
            })
            .max()
            .unwrap_or(0)
    };
    app.sidebar_horizontal = app.sidebar_horizontal.min(app.sidebar_horizontal_limit);
    let visible: Vec<_> = if drafts {
        (top..len.min(top + area.height as usize / row_height))
            .map(|i| (i, (i - top) * row_height, 0, row_height))
            .collect()
    } else {
        let mut start = 0;
        app.sidebar_entries
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let end = start + entry.height();
                let first = start.max(top);
                let last = end.min(top + area.height as usize);
                let visible = (first < last).then_some((
                    i,
                    first.saturating_sub(top),
                    first.saturating_sub(start),
                    last.saturating_sub(start),
                ));
                start = end;
                visible
            })
            .collect()
    };
    for (i, screen_row, first_line, end_line) in visible {
        let y = area.y + screen_row as u16;
        let background = if i == selected {
            theme.active_panel()
        } else if !drafts && app.sidebar_entries[i].activity().is_some() {
            crate::theme::blend(theme.panel, theme.fg, 4)
        } else {
            theme.panel
        };
        let base = Style::default().fg(rgb(theme.fg)).bg(rgb(background));
        frame.render_widget(
            Block::default().style(base),
            Rect::new(area.x, y, area.width, (end_line - first_line) as u16),
        );
        if i == selected {
            frame.render_widget(
                Paragraph::new("▌").style(base.fg(rgb(theme.accent))),
                Rect::new(area.x, y, 1, 1),
            );
        }
        if drafts {
            for (j, line) in draft_lines
                .get(i)
                .expect("visible draft row")
                .iter()
                .enumerate()
            {
                frame.render_widget(
                    Paragraph::new(viewport::window(
                        line,
                        app.sidebar_horizontal,
                        path_width,
                        base.fg(rgb(theme.muted)),
                    ))
                    .style(base),
                    Rect::new(area.x + 2, y + j as u16, path_width as u16, 1),
                );
            }
        } else {
            let entry = &app.sidebar_entries[i];
            if !entry.selectable() {
                let rule = Line::raw(if entry.label().is_empty() {
                    "─".repeat(area.width as usize)
                } else {
                    format!("─ {} {}", entry.label(), "─".repeat(area.width as usize))
                });
                frame.render_widget(
                    Paragraph::new(rule).style(base.fg(rgb(theme.separator()))),
                    Rect::new(area.x, y, area.width, 1),
                );
                continue;
            }
            if let Some(key) = entry.activity() {
                if let crate::sidebar::Content::Inline {
                    line,
                    location_bytes,
                    last_child,
                    reply_rail,
                } = &entry.content
                {
                    let cue = base.fg(rgb(if i == selected {
                        theme.accent
                    } else {
                        theme.separator()
                    }));
                    let indent = if reply_rail.is_some() { 2 } else { 0 };
                    if reply_rail == &Some(true) {
                        frame.render_widget(
                            Paragraph::new("│").style(cue),
                            Rect::new(area.x + 1, y, 1, 1),
                        );
                    }
                    frame.render_widget(
                        Paragraph::new(match last_child {
                            Some(true) => "└",
                            Some(false) => "├",
                            None => "·",
                        })
                        .style(cue),
                        Rect::new(area.x + 1 + indent, y, 1, 1),
                    );
                    let (location, preview) = line.split_at(*location_bytes);
                    let text = Line::from(vec![
                        Span::styled(location, base.add_modifier(Modifier::BOLD)),
                        Span::styled(preview, base),
                    ]);
                    frame.render_widget(
                        Paragraph::new(viewport::window(
                            &text,
                            app.sidebar_horizontal,
                            area.width.saturating_sub(4 + indent) as usize,
                            base,
                        ))
                        .style(base),
                        Rect::new(
                            area.x + 3 + indent,
                            y,
                            area.width.saturating_sub(4 + indent),
                            1,
                        ),
                    );
                    continue;
                }
                let color = app
                    .pr
                    .as_ref()
                    .and_then(|pr| {
                        pr.discussion
                            .iter()
                            .enumerate()
                            .find(|(i, event)| event.key(*i) == key)
                            .map(|(_, event)| crate::activity::appearance(event, theme).1)
                    })
                    .unwrap_or(theme.muted);
                for line_index in first_line..end_line {
                    let y = y + (line_index - first_line) as u16;
                    let has_children = matches!(
                        &entry.content,
                        crate::sidebar::Content::Activity {
                            has_children: true,
                            ..
                        }
                    );
                    let rail = if has_children {
                        ["╭", "│", "│"]
                    } else {
                        ["╭", "│", "╰"]
                    }[line_index];
                    let cue = base.fg(rgb(if i == selected {
                        theme.accent
                    } else {
                        theme.separator()
                    }));
                    frame.render_widget(
                        Paragraph::new(if i == selected { "▌" } else { " " }).style(cue),
                        Rect::new(area.x, y, 1, 1),
                    );
                    frame.render_widget(
                        Paragraph::new(rail).style(cue),
                        Rect::new(area.x + 1, y, 1, 1),
                    );
                    let style = match line_index {
                        0 => base.fg(rgb(color)).add_modifier(Modifier::BOLD),
                        1 => base.fg(rgb(theme.muted)),
                        _ => base,
                    };
                    let line = Line::raw(&entry.lines()[line_index]);
                    let width = area.width.saturating_sub(4) as usize;
                    let timestamp = line_index == 1;
                    // Keep fitting metadata pinned to the card's right edge
                    // while the user scrolls a longer commenter/preview line.
                    // Narrow cards retain a reachable timestamp with the same
                    // overflow cues, never scroll it past its own final cell.
                    let offset = if timestamp {
                        if line.width() <= width {
                            0
                        } else {
                            app.sidebar_horizontal
                                .min(line.width().saturating_sub(width.saturating_sub(1)))
                        }
                    } else {
                        app.sidebar_horizontal
                    };
                    frame.render_widget(
                        Paragraph::new(viewport::window(&line, offset, width, style))
                            .style(style)
                            .alignment(if timestamp {
                                Alignment::Right
                            } else {
                                Alignment::Left
                            }),
                        Rect::new(area.x + 3, y, area.width.saturating_sub(4), 1),
                    );
                }
                continue;
            }
            if let Some(section) = entry.section() {
                let shortcut = match section {
                    crate::document::Section::Description => "p",
                    crate::document::Section::Ci => "w",
                    _ => "P",
                };
                let base = if section == crate::document::Section::Ci {
                    base.fg(ci::status_color(
                        app.pr
                            .as_ref()
                            .and_then(|p| p.ci.as_ref())
                            .map_or(crate::ci::Status::Unknown, |c| c.status()),
                        theme,
                        background,
                    ))
                } else {
                    base
                };
                let cap = if canonical_keys_available(app) {
                    key(theme, shortcut)
                } else {
                    Span::raw("   ")
                };
                let label_width = area.width.saturating_sub(cap.width() as u16 + 3);
                frame.render_widget(
                    Paragraph::new(viewport::window(
                        &Line::raw(entry.label()),
                        0,
                        label_width as usize,
                        base,
                    ))
                    .style(base.add_modifier(Modifier::BOLD)),
                    Rect::new(area.x + 2, y, label_width, 1),
                );
                frame.render_widget(Paragraph::new(cap), Rect::new(area.right() - 4, y, 3, 1));
                continue;
            }
            if let crate::sidebar::Target::Ci(id) = entry.target {
                let check = app
                    .pr
                    .as_ref()
                    .and_then(|p| p.ci.as_ref())
                    .and_then(|c| c.checks.iter().find(|c| c.id == id));
                let status = check.map_or(crate::ci::Status::Unknown, |c| c.status);
                let line = Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        status.label(),
                        base.fg(ci::status_color(status, theme, background)),
                    ),
                    Span::raw(format!(
                        " · {}",
                        check.map_or("Unavailable", |c| c.name.as_str())
                    )),
                ]);
                frame.render_widget(
                    Paragraph::new(viewport::window(
                        &line,
                        app.sidebar_horizontal,
                        area.width.saturating_sub(4) as usize,
                        base,
                    ))
                    .style(base),
                    Rect::new(area.x + 2, y, area.width.saturating_sub(4), 1),
                );
                continue;
            }
            let file = entry
                .file()
                .and_then(|index| app.pr.as_ref()?.files.get(index));
            let x = area.x + 2;
            let label = Line::raw(format!(
                "{}{}",
                sidebar_prefix(app, entry),
                safe_text(entry.label())
            ));
            frame.render_widget(
                Paragraph::new(viewport::window(
                    &label,
                    app.sidebar_horizontal,
                    path_width,
                    base.fg(rgb(theme.muted)),
                ))
                .style(base),
                Rect::new(x, y, path_width as u16, 1),
            );
            if let Some(file) = file {
                app.selection.painting.path(
                    entry.file().unwrap(),
                    &file.path,
                    Rect::new(x, y, path_width as u16, 1),
                );
                if app.reviewed(&file.path) {
                    frame.render_widget(
                        Paragraph::new("✓")
                            .style(base.fg(rgb(theme.added)).add_modifier(Modifier::BOLD)),
                        Rect::new(area.right().saturating_sub(stats_width as u16 + 3), y, 1, 1),
                    );
                }
                if file.coverage.is_unavailable() {
                    frame.render_widget(
                        Paragraph::new("!").style(base.fg(rgb(theme.removed))),
                        Rect::new(area.x + 1, y, 1, 1),
                    );
                }
                let status = crate::sidebar::status(&file.status);
                let color = match status {
                    "A" => theme.added,
                    "D" => theme.removed,
                    _ => theme.focus,
                };
                frame.render_widget(
                    Paragraph::new(status).style(base.fg(rgb(color))),
                    Rect::new(area.right().saturating_sub(stats_width as u16 + 2), y, 1, 1),
                );
                if stats_width > 0 {
                    let stats = Line::from(vec![
                        Span::styled(format!("+{}", file.additions), base.fg(rgb(theme.added))),
                        Span::raw(" "),
                        Span::styled(format!("−{}", file.deletions), base.fg(rgb(theme.removed))),
                    ]);
                    frame.render_widget(
                        Paragraph::new(stats)
                            .alignment(ratatui::layout::Alignment::Right)
                            .style(base),
                        Rect::new(area.right() - stats_width as u16, y, stats_width as u16, 1),
                    );
                }
            }
        }
    }
    top
}
fn sidebar_prefix(app: &App, entry: &crate::sidebar::Entry) -> &'static str {
    if entry
        .file()
        .and_then(|i| app.pr.as_ref()?.files.get(i))
        .is_some_and(|f| app.folded.contains(&f.path))
    {
        "▸ "
    } else {
        ""
    }
}
fn row_colors(kind: LineKind, theme: &Theme) -> (Color, Color) {
    match kind {
        LineKind::Added => (rgb(theme.added), rgb(theme.added_bg)),
        LineKind::Removed => (rgb(theme.removed), rgb(theme.removed_bg)),
        LineKind::Hunk => (rgb(theme.accent), rgb(theme.bg)),
        _ => (rgb(theme.fg), rgb(theme.bg)),
    }
}
#[derive(Clone, Copy)]
enum FileReview {
    Reviewed,
    Unreviewed,
    Unavailable,
}
fn main_file_review(app: &App, row: &crate::document::DocRow) -> Option<FileReview> {
    if row.band != Some(crate::document::Band::File) {
        return None;
    }
    let file = app.pr.as_ref()?.files.get(row.file?)?;
    Some(if app.progress_error.is_some() || app.progress.is_none() {
        FileReview::Unavailable
    } else if app.reviewed(&file.path) {
        FileReview::Reviewed
    } else {
        FileReview::Unreviewed
    })
}
#[derive(Clone, Copy)]
struct RowView {
    layout: DiffLayout,
    horizontal: usize,
    side: Side,
    file_review: Option<FileReview>,
    actions_blocked: Option<&'static str>,
    actions_active: bool,
}
impl From<&App> for RowView {
    fn from(app: &App) -> Self {
        Self {
            layout: app.prefs.layout,
            horizontal: app.horizontal,
            side: app.side,
            // Alternate local snapshots must not inherit main-PR progress.
            file_review: None,
            actions_blocked: app.conversation_action_block(),
            actions_active: canonical_keys_available(app),
        }
    }
}
fn right_pane(area: Rect) -> Rect {
    let width = crate::document::split_right_width(area.width as usize) as u16;
    Rect::new(area.right() - width, area.y, width, area.height)
}
fn paint_row(
    frame: &mut Frame,
    row: &crate::document::DocRow,
    area: Rect,
    selected: bool,
    view: impl Into<RowView>,
    theme: &Theme,
    colors: &mut PaintColors,
) {
    let view = view.into();
    let area = if row.is_split_right(view.layout) {
        // Matching blank rows on the left keep the source columns aligned.
        // Do not create fake source cells or highlight the blank half.
        frame.render_widget(
            Block::default().style(Style::default().bg(rgb(theme.gap))),
            area,
        );
        let right = right_pane(area);
        frame.render_widget(
            Block::default().style(Style::default().bg(rgb(theme.bg))),
            Rect::new(right.x.saturating_sub(1), area.y, 1, area.height),
        );
        right
    } else {
        area
    };
    let area = if row.review_rail != crate::document::ReviewRail::None {
        let indent = area.width.min(3);
        frame.render_widget(
            Paragraph::new(if row.review_rail == crate::document::ReviewRail::End {
                " └─"
            } else {
                " │ "
            })
            .style(
                Style::default()
                    .fg(rgb(theme.separator()))
                    .bg(rgb(theme.bg)),
            ),
            Rect::new(area.x, area.y, indent, area.height),
        );
        Rect::new(area.x + indent, area.y, area.width - indent, area.height)
    } else {
        area
    };
    let (fg, normal_bg) = row_colors(row.kind, theme);
    let split_cells =
        view.layout == DiffLayout::Split && (row.left.is_some() || row.right.is_some());
    let bg = if split_cells {
        rgb(theme.bg)
    } else if selected {
        cursor_background(normal_bg, theme)
    } else {
        normal_bg
    };
    // Paint the full row first, including blank cells and a split divider.
    frame.render_widget(Block::default().style(Style::default().fg(fg).bg(bg)), area);
    if row.band.is_some() {
        let style = Style::default()
            .fg(rgb(if row.is_divider() {
                theme.fg
            } else {
                theme.muted
            }))
            .bg(if selected {
                rgb(theme.cursor(theme.panel))
            } else {
                rgb(theme.panel)
            });
        frame.render_widget(
            Paragraph::new(if row.is_divider() { "─" } else { " " }.repeat(area.width as usize))
                .style(style.fg(rgb(theme.separator()))),
            area,
        );
        // Reuse the existing two-cell divider prefix for a pinned local marker.
        // Its space already participates in DocRow::width, so filename tails
        // retain the same scroll budget without rebuilding source projections.
        let marker = view
            .file_review
            .filter(|_| row.band == Some(crate::document::Band::File));
        let area = if let Some(marker) = marker {
            let (symbol, color) = match marker {
                FileReview::Reviewed => ("✓ ", theme.added),
                FileReview::Unreviewed => ("○ ", theme.muted),
                FileReview::Unavailable => ("? ", theme.removed),
            };
            let width = area.width.min(2);
            frame.render_widget(
                Paragraph::new(symbol).style(style.fg(rgb(color)).add_modifier(Modifier::BOLD)),
                Rect::new(area.x, area.y, width, 1),
            );
            Rect::new(area.x + width, area.y, area.width - width, area.height)
        } else {
            area
        };
        let mut label = if matches!(
            row.band,
            Some(crate::document::Band::Activity(..) | crate::document::Band::Thread(..))
        ) {
            row.rich
                .clone()
                .unwrap_or_else(|| Line::raw(row.text.clone()))
        } else {
            Line::raw(row.text.clone())
        };
        if marker.is_none() {
            label
                .spans
                .insert(0, Span::raw(if row.is_divider() { "─ " } else { " " }));
        }
        label.spans.push(Span::raw(" "));
        label.style = if row.is_divider() {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        };
        let stats = row.statistics.map(|(a, d)| {
            Line::from(vec![
                Span::styled(format!("+{a}"), style.fg(rgb(theme.added))),
                Span::raw(" "),
                Span::styled(format!("−{d}"), style.fg(rgb(theme.removed))),
            ])
        });
        let stats_width = stats
            .as_ref()
            .map_or(0, Line::width)
            .min(area.width.saturating_sub(4) as usize) as u16;
        let label_width =
            area.width
                .saturating_sub(if stats_width > 0 { stats_width + 2 } else { 0 });
        let visible = viewport::window(&label, view.horizontal, label_width as usize, style);
        let visible_width = visible.width().min(area.width as usize) as u16;
        frame.render_widget(
            Paragraph::new(visible).style(style),
            Rect::new(area.x, area.y, visible_width, 1),
        );
        if let Some(stats) = stats {
            frame.render_widget(
                Paragraph::new(stats).style(style),
                Rect::new(area.right() - stats_width, area.y, stats_width, 1),
            );
        }
        return;
    }
    if split_cells {
        let left_width = area.width.saturating_sub(1) / 2;
        let right_x = area.x + left_width + 1;
        frame.render_widget(
            Paragraph::new(" ").style(Style::default().bg(rgb(theme.bg))),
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
                frame.render_widget(
                    Block::default().style(Style::default().bg(if selected {
                        rgb(theme.cursor(theme.gap))
                    } else {
                        rgb(theme.gap)
                    })),
                    rect,
                );
                paint_gutter(
                    frame,
                    " ".repeat(row.gutter_digits + 2),
                    rect,
                    selected,
                    selected && side == view.side,
                    theme.muted,
                    theme,
                );
                continue;
            };
            let (sign_color, normal_bg) = row_colors(cell.kind, theme);
            let style = Style::default().fg(rgb(theme.fg)).bg(if selected {
                cursor_background(normal_bg, theme)
            } else {
                normal_bg
            });
            frame.render_widget(Block::default().style(style), rect);
            let sign = match cell.kind {
                LineKind::Added => '+',
                LineKind::Removed => '-',
                _ => ' ',
            };
            let label = format!(
                "{:>digits$}{sign} ",
                cell.anchor.line(),
                digits = row.gutter_digits
            );
            let Color::Rgb(r, g, b) = sign_color else {
                unreachable!("RGB palette")
            };
            let gutter = paint_gutter(
                frame,
                label,
                rect,
                selected,
                selected && view.side == side,
                if cell.kind == LineKind::Context {
                    theme.muted
                } else {
                    [r, g, b]
                },
                theme,
            );
            frame.render_widget(
                Paragraph::new(source_window(
                    &cell.rich,
                    view.horizontal,
                    rect.width.saturating_sub(gutter) as usize,
                    style,
                    selected,
                    theme,
                    colors,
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
            if view.side == Side::Left {
                row.left.as_ref()
            } else {
                row.right.as_ref()
            }
        }
    } {
        let style = Style::default().fg(rgb(theme.fg)).bg(bg);
        let label = row.unified_gutter();
        let Color::Rgb(r, g, b) = fg else {
            unreachable!("RGB palette")
        };
        let gutter = paint_gutter(
            frame,
            label,
            area,
            selected,
            selected,
            if cell.kind == LineKind::Context {
                theme.muted
            } else {
                [r, g, b]
            },
            theme,
        );
        frame.render_widget(
            Paragraph::new(source_window(
                &cell.rich,
                view.horizontal,
                area.width.saturating_sub(gutter) as usize,
                style,
                selected,
                theme,
                colors,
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
        if row.activity_role == crate::document::ActivityRow::Notice {
            line = Line::styled(
                if view.actions_active {
                    view.actions_blocked.unwrap_or("")
                } else {
                    ""
                },
                Style::default().fg(rgb(theme.muted)),
            );
        } else if row.activity_role == crate::document::ActivityRow::Controls {
            line = if view.actions_active {
                activity_controls(row, view.actions_blocked)
            } else {
                Line::default()
            };
        }
        if selected {
            for span in &mut line.spans {
                if row.activity_role != crate::document::ActivityRow::Controls
                    || span.style.bg.is_none()
                {
                    span.style = span.style.bg(bg);
                }
            }
        }
        frame.render_widget(
            Paragraph::new(viewport::window(
                &line,
                view.horizontal,
                area.width as usize,
                Style::default().fg(fg),
            ))
            .style(Style::default().fg(fg).bg(bg)),
            area,
        );
    }
}
fn cursor_background(color: Color, theme: &Theme) -> Color {
    match color {
        Color::Rgb(r, g, b) => rgb(theme.cursor([r, g, b])),
        _ => rgb(theme.cursor(theme.bg)),
    }
}
fn source_window(
    line: &Line<'_>,
    offset: usize,
    width: usize,
    base: Style,
    selected: bool,
    theme: &Theme,
    colors: &mut PaintColors,
) -> Line<'static> {
    let mut visible = viewport::window(line, offset, width, Style::default().fg(rgb(theme.muted)));
    for span in &mut visible.spans {
        let background = span
            .style
            .bg
            .map(|bg| {
                if selected {
                    cursor_background(bg, theme)
                } else {
                    bg
                }
            })
            .unwrap_or(base.bg.unwrap_or(rgb(theme.bg)));
        let foreground = span.style.fg.unwrap_or(rgb(theme.fg));
        span.style = span
            .style
            .bg(background)
            .fg(colors.foreground(theme, foreground, background));
    }
    visible
}
fn paint_gutter(
    frame: &mut Frame,
    mut label: String,
    area: Rect,
    selected: bool,
    active: bool,
    sign_color: [u8; 3],
    theme: &Theme,
) -> u16 {
    let width = Line::raw(&label).width().min(area.width as usize) as u16;
    let style = Style::default().fg(rgb(theme.muted)).bg(rgb(if selected {
        theme.cursor(theme.bg)
    } else {
        theme.bg
    }));
    label.pop(); // final padding cell becomes the rail, without shifting source
    let sign = label.pop().unwrap_or(' ');
    let line = Line::from(vec![
        Span::styled(label, style),
        Span::styled(sign.to_string(), style.fg(rgb(sign_color))),
        Span::styled(
            "▌",
            style.fg(rgb(if active { theme.accent } else { sign_color })),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(line).style(style),
        Rect::new(area.x, area.y, width, 1),
    );
    width
}
/// Convert a deliberate mouse action using the geometry of the last painted frame.
pub fn mouse(
    app: &mut App,
    geometry: Geometry,
    mouse: crossterm::event::MouseEvent,
) -> Option<Effect> {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
    app.pointer = Some((mouse.column, mouse.row));
    if mouse.kind == MouseEventKind::Moved {
        return None;
    }
    if mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && !app.input_suspended
        && geometry.projection_generation == app.projection_generation
    {
        let point = (mouse.column, mouse.row).into();
        if let Some((rect, index, side)) = geometry.add_comment
            && rect.contains(point)
            && canonical_keys_available(app)
            && app.comment_anchor_at(index, side).is_ok()
        {
            app.focus = Focus::Content;
            app.select_content(index, Some(side));
            return app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        }
        if let Some(hit) = geometry
            .shortcuts
            .iter()
            .flatten()
            .find(|h| h.area.contains(point))
            && (!(app.navigation.dialog.is_some() || app.stack.popup)
                || geometry.navigation.contains(point))
            && hit.input == pointer::input_owner(app)
            && (hit.input != pointer::InputOwner::Ci || geometry.ci_owner == pointer::ci_owner(app))
            && hit
                .owner
                .is_none_or(|i| app.active_activity_rows().is_some_and(|r| r.contains(&i)))
        {
            return app.key(hit.key);
        }
    }
    if app.navigation.dialog.is_some() || app.stack.popup {
        return navigation::mouse(app, geometry, mouse);
    }
    if app.ci.view.is_some() && pointer::input_owner(app) == pointer::InputOwner::Ci {
        ci::mouse(app, geometry, mouse);
        return None;
    }
    if app.web_summary.dialog.is_some() {
        if mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && !app.input_suspended
            && geometry.projection_generation == app.projection_generation
            && let Some(index) = geometry
                .web_summary_sources
                .iter()
                .position(|r| r.is_some_and(|r| r.contains((mouse.column, mouse.row).into())))
        {
            app.select_web_summary_source(index);
        }
        return None;
    }
    if app.theme_picker.is_some() {
        let point = (mouse.column, mouse.row).into();
        if !app.input_suspended
            && geometry.projection_generation == app.projection_generation
            && geometry.theme_picker.contains(point)
        {
            match mouse.kind {
                MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                    return app.key(KeyEvent::new(
                        if mouse.kind == MouseEventKind::ScrollDown {
                            KeyCode::Down
                        } else {
                            KeyCode::Up
                        },
                        KeyModifiers::NONE,
                    ));
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    if let Some(tab) = geometry.theme_tabs.iter().position(|r| r.contains(point)) {
                        return app.key(KeyEvent::new(
                            if tab == 0 {
                                KeyCode::Left
                            } else {
                                KeyCode::Right
                            },
                            KeyModifiers::NONE,
                        ));
                    }
                    if let Some((_, index)) = geometry
                        .theme_items
                        .iter()
                        .flatten()
                        .find(|(r, _)| r.contains(point))
                    {
                        app.preview_theme(*index);
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    if app.conversation.active() {
        if !app.input_suspended
            && !app.conversation.sending(app.busy)
            && geometry
                .conversation
                .contains((mouse.column, mouse.row).into())
        {
            if let Some(editor) = &mut app.conversation.editor {
                if matches!(
                    mouse.kind,
                    MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                ) {
                    editor.text.input(mouse);
                }
            } else {
                match mouse.kind {
                    MouseEventKind::ScrollUp => {
                        return app.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
                    }
                    MouseEventKind::ScrollDown => {
                        return app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
                    }
                    _ => {}
                }
            }
        }
        return None;
    }
    // Editor owns input even though surrounding source remains visible.
    // Delegate scrolling inside it to the mature textarea, not source geometry.
    if !app.input_suspended
        && app
            .editor
            .as_ref()
            .is_some_and(|e| e.target == EditTarget::Review)
        && mouse.kind == MouseEventKind::Down(MouseButton::Left)
    {
        let point = (mouse.column, mouse.row).into();
        if let Some(index) = geometry
            .review_choices
            .iter()
            .position(|r| r.contains(point))
        {
            let editor = app.editor.as_mut().unwrap();
            editor.decision = [
                crate::domain::ReviewDecision::Comment,
                crate::domain::ReviewDecision::Approve,
                crate::domain::ReviewDecision::RequestChanges,
            ][index];
            editor.review_focus = ReviewFocus::Decision;
        } else if geometry.review_submit.contains(point) {
            return app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        } else if geometry.review_cancel.contains(point) {
            return app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        } else if geometry.editor.contains(point) {
            app.editor.as_mut().unwrap().review_focus = ReviewFocus::Message;
        }
        return None;
    }
    if !app.input_suspended
        && let Some(editor) = &mut app.editor
    {
        if geometry.editor.contains((mouse.column, mouse.row).into())
            && matches!(
                mouse.kind,
                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
            )
        {
            editor.text.input(mouse);
        }
        return None;
    }
    if app.help && !app.input_suspended {
        if geometry.help.contains((mouse.column, mouse.row).into()) {
            match mouse.kind {
                MouseEventKind::ScrollDown => app.help_scroll = app.help_scroll.saturating_add(3),
                MouseEventKind::ScrollUp => app.help_scroll = app.help_scroll.saturating_sub(3),
                MouseEventKind::Down(MouseButton::Left) => {
                    if let Some(page) = geometry
                        .help_tabs
                        .iter()
                        .position(|r| r.contains((mouse.column, mouse.row).into()))
                    {
                        app.help_page = page;
                        app.help_scroll = 0;
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    if let Some(dialog) = &mut app.review_dialog {
        if !app.input_suspended
            && !app.busy
            && geometry
                .review_preview
                .contains((mouse.column, mouse.row).into())
        {
            match mouse.kind {
                MouseEventKind::ScrollDown => dialog.scroll = dialog.scroll.saturating_add(3),
                MouseEventKind::ScrollUp => dialog.scroll = dialog.scroll.saturating_sub(3),
                _ => {}
            }
        }
        return None;
    }
    if !app.input_suspended
        && let Some(pane) = &mut app.local.pane
    {
        use crate::reading::Pane;
        if geometry.local.contains((mouse.column, mouse.row).into()) {
            match pane {
                Pane::Document(doc) => match mouse.kind {
                    MouseEventKind::ScrollDown => doc.view.scroll(3, doc.rows.len()),
                    MouseEventKind::ScrollUp => doc.view.scroll(-3, doc.rows.len()),
                    MouseEventKind::ScrollRight => {
                        doc.horizontal = (doc.horizontal + 4).min(doc.horizontal_limit)
                    }
                    MouseEventKind::ScrollLeft => doc.horizontal = doc.horizontal.saturating_sub(4),
                    MouseEventKind::Down(MouseButton::Left) if mouse.row > geometry.local.y => {
                        let row = doc.view.top + (mouse.row - geometry.local.y - 1) as usize;
                        if row < doc.rows.len() {
                            if doc.layout == DiffLayout::Split {
                                let divider =
                                    geometry.local.x + geometry.local.width.saturating_sub(1) / 2;
                                if mouse.column == divider {
                                    return None;
                                }
                                {
                                    doc.side = if mouse.column < divider {
                                        Side::Left
                                    } else {
                                        Side::Right
                                    };
                                }
                            }
                            doc.cursor = row;
                        }
                    }
                    _ => {}
                },
                Pane::Search(search) => match mouse.kind {
                    MouseEventKind::ScrollDown => {
                        search.selected =
                            (search.selected + 3).min(search.result.hits.len().saturating_sub(1));
                    }
                    MouseEventKind::ScrollUp => {
                        search.selected = search.selected.saturating_sub(3);
                    }
                    MouseEventKind::Down(MouseButton::Left) if mouse.row > geometry.local.y => {
                        let row = search.view.top + (mouse.row - geometry.local.y - 1) as usize;
                        if row < search.result.hits.len() {
                            search.selected = row;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        return None;
    }
    if app.input_suspended
        || app.editor.is_some()
        || app.review_dialog.is_some()
        || app.help
        || app.diagnostics.is_some()
        || app.search.is_some()
        || app.theme_picker.is_some()
    {
        return None;
    }
    let contains = |r: Rect| r.contains((mouse.column, mouse.row).into());
    if mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && let Some(category) = geometry.menus.iter().position(|r| contains(*r))
    {
        app.menu = Some(crate::menu::Menu { category, item: 0 });
        return None;
    }
    if app.menu.is_some() {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if contains(geometry.menu_popup)
                    && mouse.column > geometry.menu_popup.x
                    && mouse.column < geometry.menu_popup.right() - 1
                    && mouse.row > geometry.menu_popup.y
                    && mouse.row < geometry.menu_popup.bottom() - 1
                {
                    let menu = app.menu.as_mut().unwrap();
                    menu.item =
                        geometry.menu_start + (mouse.row - geometry.menu_popup.y - 1) as usize;
                    if menu.item < crate::menu::items(menu.category).len() {
                        return app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                    }
                }
                app.menu = None;
            }
            MouseEventKind::ScrollDown => {
                return app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
            }
            MouseEventKind::ScrollUp => {
                return app.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
            }
            _ => {}
        }
        return None;
    }
    if app.ci.view.is_some() {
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
    if side
        && app.page == Page::Review
        && app.focus != Focus::Drafts
        && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && app
            .sidebar_entries
            .get(
                crate::sidebar::entry_at_row(
                    &app.sidebar_entries,
                    geometry.sidebar_start + (mouse.row - geometry.sidebar.y) as usize,
                )
                .unwrap_or(usize::MAX),
            )
            .is_none_or(|entry| !entry.selectable())
    {
        return None;
    }
    if !side && !contains(geometry.content) {
        return None;
    }
    if geometry.draft_overview && !side {
        if app.focus == Focus::Drafts {
            match mouse.kind {
                MouseEventKind::ScrollDown => {
                    app.draft_preview_scroll = app.draft_preview_scroll.saturating_add(3)
                }
                MouseEventKind::ScrollUp => {
                    app.draft_preview_scroll = app.draft_preview_scroll.saturating_sub(3)
                }
                _ => {}
            }
        }
        return None;
    }
    if app.page == Page::Review
        && !side
        && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && app
            .rows
            .get(geometry.content_start + (mouse.row - geometry.content.y) as usize)
            .is_some_and(|row| row.is_split_right(app.prefs.layout))
        && mouse.column < right_pane(geometry.content).x
    {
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
        MouseEventKind::ScrollDown => app.scroll_vertical(3),
        MouseEventKind::ScrollUp => app.scroll_vertical(-3),
        MouseEventKind::Down(MouseButton::Left) => {
            if app.page == Page::List {
                let index = geometry.content_start + (mouse.row - geometry.content.y) as usize;
                if index >= app.prs.len() {
                    return None;
                }
                app.selected_pr = index;
                return app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            } else if side {
                let row = (mouse.row - geometry.sidebar.y) as usize;
                if app.focus == Focus::Drafts {
                    let index = geometry.sidebar_start + row / 2;
                    if row >= geometry.sidebar.height as usize / 2 * 2
                        || index >= app.draft.as_ref().map_or(1, |d| 1 + d.comments.len())
                    {
                        return None;
                    }
                    app.selected_draft = index;
                    app.draft_preview_scroll = 0;
                } else {
                    if let Some(index) = crate::sidebar::entry_at_row(
                        &app.sidebar_entries,
                        geometry.sidebar_start + row,
                    ) && app.select_sidebar(index)
                    {
                        app.toggle_directory();
                    }
                }
            } else {
                let divider = geometry.content.x + geometry.content.width.saturating_sub(1) / 2;
                let index = geometry.content_start + (mouse.row - geometry.content.y) as usize;
                let side = if app.prefs.layout == DiffLayout::Split
                    && app.rows.get(index).is_some_and(|r| r.file.is_some())
                {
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
                if index < app.rows.len() {
                    app.select_content(index, side);
                }
            }
        }
        _ => {}
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/activity_cards.rs"]
mod activity_cards_tests;
#[cfg(test)]
#[path = "../tests/unit/activity_navigation.rs"]
mod activity_navigation_tests;
#[cfg(test)]
#[path = "../tests/unit/activity_review.rs"]
mod activity_review_tests;
#[cfg(test)]
#[path = "../tests/unit/context_composition.rs"]
mod context_composition_tests;
#[cfg(test)]
#[path = "../tests/unit/discoverability.rs"]
mod discoverability_tests;
#[cfg(test)]
#[path = "../tests/unit/editor_wrap.rs"]
mod editor_wrap_tests;
#[cfg(test)]
#[path = "../tests/unit/inline_editor.rs"]
mod inline_editor_tests;
#[cfg(test)]
#[path = "../tests/unit/review_grouping.rs"]
mod review_grouping_tests;
#[cfg(test)]
#[path = "../tests/unit/ui.rs"]
mod tests;
#[cfg(test)]
#[path = "../tests/unit/theme_picker.rs"]
mod theme_picker_tests;
#[cfg(test)]
#[path = "../tests/unit/thread_grouping.rs"]
mod thread_grouping_tests;
