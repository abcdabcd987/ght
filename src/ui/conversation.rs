use super::*;
use crate::conversation::Action;

pub(super) fn draw_editor(
    frame: &mut Frame,
    app: &mut App,
    geometry: &mut Geometry,
    theme: &Theme,
) {
    let area = geometry.conversation;
    let detached = app.reply_position().is_none_or(|(_, _, detached)| detached);
    let state = &mut app.conversation;
    let Some(editor) = &mut state.editor else {
        return;
    };
    let target = state
        .book
        .as_ref()
        .and_then(|b| b.drafts.iter().find(|d| d.id == editor.id))
        .map_or_else(|| "Reply target unavailable".into(), |d| d.target.label());
    let title = format!(
        " {}{} · {} ",
        if detached {
            "DETACHED · original context unavailable · "
        } else {
            ""
        },
        target,
        if state.unsaved {
            "UNSAVED"
        } else {
            "saved locally"
        }
    );
    let controls = if state.unsaved {
        if area.width >= 44 {
            "`Ctrl+x` export · `Ctrl+r` reload"
        } else {
            "`^X` export · `^R` reload"
        }
    } else if area.width >= 48 {
        "`Esc` save · `Ctrl+s` preview"
    } else {
        "`Esc` save · `^S` preview"
    };
    let panel = overlays::block(
        viewport::window(
            &Line::raw(title),
            0,
            area.width.saturating_sub(2) as usize,
            Style::default().fg(rgb(theme.accent)),
        ),
        theme,
    )
    .title_bottom(hints(theme, controls));
    editor.text.set_block(panel);
    editor
        .text
        .set_style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel)));
    editor
        .text
        .set_cursor_line_style(Style::default().bg(rgb(theme.active_panel())));
    // This is reserved document space, never an overlay/dimmed surface.
    frame.render_widget(&editor.text, area);
    pointer::shortcuts(
        frame,
        app,
        geometry,
        &hints(theme, controls),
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

pub(super) fn draw(frame: &mut Frame, app: &mut App, bounds: Rect, theme: &Theme) -> Rect {
    let style = Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel));
    let max_area = overlays::area(bounds, 88, 24);
    let mut lines = preview_lines(app, max_area.width.saturating_sub(4).max(1) as usize, style);
    let area = overlays::area(
        bounds,
        88,
        if app.conversation.dialog.is_some() {
            lines.len().saturating_add(2).min(24) as u16
        } else {
            24
        },
    );
    overlays::surface(frame, bounds, area, theme, true);
    let state = &mut app.conversation;
    let title = if state.dialog.is_some() {
        " Confirm conversation action "
    } else {
        " Saved replies · independent of staged review "
    };
    let controls = if state.unsaved {
        "`Ctrl+x` export · `Ctrl+r` reload exported"
    } else if state.sending(app.busy) {
        "Awaiting outcome · no automatic retry"
    } else if state.uncertain() {
        "Inspect GitHub · `Ctrl+x` export journal · `Esc` back"
    } else if state.dialog.is_some() {
        "`y` confirm · `↑↓` scroll · `Esc` cancel"
    } else {
        "`↑↓` select · `Enter` edit · `Ctrl+x` export · `Esc` back"
    };
    let panel = overlays::block(title, theme).title_bottom(hints(theme, controls));
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let width = inner.width.saturating_sub(2).max(1) as usize;
    if state.dialog.is_some() {
        state.scroll = state
            .scroll
            .min(lines.len().saturating_sub(inner.height as usize));
        frame.render_widget(
            Paragraph::new(lines.into_iter().skip(state.scroll).collect::<Vec<_>>()).style(style),
            inner,
        );
    } else if let Some(book) = &state.book {
        if book.drafts.is_empty() {
            review::literal(
                &mut lines,
                "No saved replies. R replies to selected activity; T starts a PR conversation comment. These are separate from r / D review drafts.",
                width,
                style,
            );
            if book.uncertain() {
                review::literal(
                    &mut lines,
                    "UNCERTAIN conversation action: inspect GitHub and export this journal before archival.",
                    width,
                    style,
                );
            }
            frame.render_widget(Paragraph::new(lines).style(style), inner);
        } else {
            state.selected = state.selected.min(book.drafts.len() - 1);
            let items: Vec<_> = book
                .drafts
                .iter()
                .map(|draft| {
                    ListItem::new(vec![
                        Line::raw(safe_text(&draft.target.label())),
                        Line::styled(
                            crate::activity::preview(&draft.body),
                            style.fg(rgb(theme.muted)),
                        ),
                    ])
                })
                .collect();
            let mut selection = ListState::default().with_selected(Some(state.selected));
            frame.render_stateful_widget(
                List::new(items)
                    .style(style)
                    .highlight_symbol("› ")
                    .highlight_style(style.add_modifier(Modifier::BOLD).fg(rgb(theme.accent))),
                inner,
                &mut selection,
            );
        }
    } else {
        review::literal(
            &mut lines,
            state.error.as_deref().unwrap_or("No PR loaded"),
            width,
            style,
        );
        frame.render_widget(Paragraph::new(lines).style(style), inner);
    }
    area
}

fn preview_lines(app: &App, width: usize, style: Style) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let Some(operation) = &app.conversation.dialog else {
        return lines;
    };
    review::literal(
        &mut lines,
        &format!(
            "{} · PR #{}\nAccount: {}\nOperation #{}\n{}",
            operation.repo,
            operation.number,
            operation.account,
            operation.id,
            operation.action.label()
        ),
        width,
        style.add_modifier(Modifier::BOLD),
    );
    lines.push(Line::raw(""));
    match &operation.action {
        Action::Reply(draft) => {
            review::literal(&mut lines, "Exact message (literal text):", width, style);
            review::literal(&mut lines, &draft.body, width, style);
        }
        Action::Resolve { .. } => review::literal(
            &mut lines,
            "Marks this existing thread resolved. Does not submit your review or send any reply.",
            width,
            style,
        ),
        Action::Unresolve { .. } => review::literal(
            &mut lines,
            "Reopens this resolved thread. Does not submit your review or send any reply.",
            width,
            style,
        ),
    }
    lines.push(Line::raw(""));
    review::literal(
        &mut lines,
        if app.conversation.uncertain() {
            "UNCERTAIN · Intent saved. Inspect GitHub before archival; never retry automatically."
        } else if app.demo {
            "DEMO · publication disabled."
        } else {
            "Only y sends this exact action. Staged review and other reply drafts are excluded."
        },
        width,
        style,
    );
    lines
}
