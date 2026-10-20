use super::*;

pub(super) fn header(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    geometry: &mut Geometry,
    theme: &Theme,
    x: u16,
) {
    if !crate::navigation::available(app) || app.navigation.dialog.is_some() || app.stack.popup {
        return;
    }
    let width = area.right().saturating_sub(x);
    let mut line = hints(theme, if width >= 15 { "`Ctrl+o` Open" } else { "`^o`" });
    if let Some(pr) = &app.pr
        && app.ci_standalone.is_none()
        && app.page == Page::Review
    {
        let stack = hints(theme, " · `Ctrl+k` Stack");
        if line.width() + stack.width() <= width as usize {
            line.spans.extend(stack.spans);
            let label = app.stack.label(pr.summary.number);
            if line.width() + label.len() + 3 <= width as usize {
                line.spans.push(Span::raw(format!(" · {label}")));
            }
        }
    }
    let rect = Rect::new(x, area.y, width, 1);
    frame.render_widget(
        Paragraph::new(line.clone()).style(Style::default().fg(rgb(theme.muted)).bg(rgb(theme.bg))),
        rect,
    );
    pointer::shortcuts(frame, app, geometry, &line, rect, 0, None);
}

pub(super) fn draw(
    frame: &mut Frame,
    app: &mut App,
    bounds: Rect,
    geometry: &mut Geometry,
    theme: &Theme,
) {
    if app.navigation.dialog.is_none() && !app.stack.popup {
        return;
    }
    geometry.shortcuts = [None; 32];
    let width = bounds.width.saturating_sub(2).min(86);
    let height = bounds.height.min(if app.stack.popup {
        app.stack.data.as_ref().map_or(8, |stack| {
            (stack.members.len().min(19) as u16 + 3 + u16::from(app.stack.error.is_some())).min(22)
        })
    } else {
        8
    });
    let area = Rect::new(
        bounds.x + (bounds.width - width) / 2,
        bounds.y + (bounds.height - height) / 2,
        width,
        height,
    );
    geometry.navigation = area;
    overlays::surface(frame, bounds, area, theme, true);
    let pending = app.navigation.pending.is_some();
    let title = if app.stack.popup {
        app.stack.data.as_ref().map_or_else(
            || " PR stack ".into(),
            |s| {
                format!(
                    " Stack #{} · {}{} ",
                    s.number,
                    app.stack
                        .label(app.pr.as_ref().map_or(0, |p| p.summary.number)),
                    if app.stack.error.is_some() {
                        " · cached"
                    } else if app.stack.loading {
                        " · refreshing"
                    } else {
                        ""
                    }
                )
            },
        )
    } else {
        " Open PR / log / URL ".into()
    };
    let panel = overlays::block(title, theme);
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let footer = Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1);
    let controls = if app.stack.popup && inner.width < 55 {
        if app.stack.error.is_some() {
            "`Ctrl+r` retry · `Esc` close"
        } else {
            "`↑↓` select · `Enter` open · `Esc`"
        }
    } else if app.stack.popup {
        "`↑↓` select · `Enter` open · `Ctrl+r` retry · `Esc`"
    } else if pending {
        "Opening… `Esc` cancel"
    } else {
        "`Enter` open · `Esc` cancel"
    };
    let controls = hints(theme, controls);
    frame.render_widget(Paragraph::new(controls.clone()), footer);
    pointer::shortcuts(frame, app, geometry, &controls, footer, 0, None);
    if let Some(dialog) = &mut app.navigation.dialog {
        let input = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), 1);
        dialog.text.set_style(
            Style::default()
                .fg(rgb(theme.fg))
                .bg(rgb(theme.active_panel())),
        );
        dialog.text.set_cursor_line_style(Style::default());
        frame.render_widget(&dialog.text, input);
        let label = if let Some(error) = &dialog.error {
            format!("Error: {}", safe_text(error))
        } else if let Some(target) = &app.navigation.pending {
            format!("Opening {}… current view retained until ready", target.repo)
        } else if dialog.text.lines()[0].is_empty() {
            format!(
                "#42 · owner/repo#42 · PR / Actions URL\nCurrent repo: {} · other URLs open in browser",
                app.repo
            )
        } else {
            crate::navigation::Destination::parse(&dialog.text.lines()[0], &app.repo)
                .map_or_else(|e| e.to_string(), |t| t.label())
        };
        frame.render_widget(
            Paragraph::new(label)
                .wrap(Wrap { trim: false })
                .style(Style::default().fg(rgb(if dialog.error.is_some() {
                    theme.removed
                } else {
                    theme.muted
                }))),
            Rect::new(
                inner.x + 1,
                inner.y + 1,
                inner.width.saturating_sub(2),
                inner.height.saturating_sub(2),
            ),
        );
        return;
    }
    let mut content = Rect::new(
        inner.x,
        inner.y,
        inner.width,
        inner.height.saturating_sub(1),
    );
    let Some(stack) = &app.stack.data else {
        let message = app
            .stack
            .error
            .as_ref()
            .map(|e| {
                format!(
                    "Stack unavailable: {}\nCtrl+r retries; no membership was inferred.",
                    safe_text(e)
                )
            })
            .unwrap_or_else(|| {
                if app.stack.loaded {
                    "This PR is not in a native GitHub stack.".into()
                } else {
                    "Loading native GitHub stack…".into()
                }
            });
        frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }), content);
        return;
    };
    if let Some(error) = &app.stack.error {
        frame.render_widget(
            Paragraph::new(format!("Refresh failed: {}", safe_text(error)))
                .style(Style::default().fg(rgb(theme.removed))),
            Rect::new(content.x, content.y, content.width, 1),
        );
        content.y += 1;
        content.height = content.height.saturating_sub(1);
    }
    let count = content.height as usize;
    app.stack.selected = app
        .stack
        .selected
        .min(stack.members.len().saturating_sub(1));
    if app.stack.selected < app.stack.offset {
        app.stack.offset = app.stack.selected;
    }
    if app.stack.selected >= app.stack.offset + count {
        app.stack.offset = app.stack.selected + 1 - count;
    }
    app.stack.offset = app
        .stack
        .offset
        .min(stack.members.len().saturating_sub(count));
    let current = app.pr.as_ref().map(|p| p.summary.number);
    for (row, (index, member)) in stack
        .members
        .iter()
        .enumerate()
        .skip(app.stack.offset)
        .take(count.min(geometry.stack_items.len()))
        .enumerate()
    {
        let rect = Rect::new(content.x, content.y + row as u16, content.width, 1);
        geometry.stack_items[row] = Some((rect, member.number));
        let selected = index == app.stack.selected;
        let background = if selected {
            theme.active_panel()
        } else {
            theme.panel
        };
        let state = match member.state {
            crate::domain::PrState::Open => ("OPEN", theme.added),
            crate::domain::PrState::Draft => ("DRAFT", theme.muted),
            crate::domain::PrState::Merged => ("MERGED", theme.accent),
            crate::domain::PrState::Closed => ("CLOSED", theme.removed),
            crate::domain::PrState::Unknown => ("UNKNOWN", theme.muted),
        };
        let title = Line::from(vec![
            Span::raw(format!(
                "{} #{:<6} ",
                if selected { "›" } else { " " },
                member.number
            )),
            Span::styled(
                format!("{:<7}", state.0),
                Style::default()
                    .fg(rgb(state.1))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(if current == Some(member.number) {
                " · current"
            } else {
                ""
            }),
            Span::raw(format!(" · {}", member.title)),
        ]);
        let line = viewport::window(
            &title,
            0,
            rect.width as usize,
            Style::default().fg(rgb(theme.muted)),
        );
        frame.render_widget(
            Paragraph::new(line).style(Style::default().fg(rgb(theme.fg)).bg(rgb(background))),
            rect,
        );
        pointer::highlight(frame, app, rect, true);
    }
}

pub(super) fn mouse(
    app: &mut App,
    geometry: Geometry,
    event: crossterm::event::MouseEvent,
) -> Option<Effect> {
    use crossterm::event::{MouseButton, MouseEventKind};
    if app.stack.popup {
        match event.kind {
            MouseEventKind::ScrollDown => {
                app.key(crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Down,
                    crossterm::event::KeyModifiers::NONE,
                ));
            }
            MouseEventKind::ScrollUp => {
                app.key(crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Up,
                    crossterm::event::KeyModifiers::NONE,
                ));
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some((_, number)) = geometry
                    .stack_items
                    .iter()
                    .flatten()
                    .find(|(r, _)| r.contains((event.column, event.row).into()))
                    && app
                        .stack
                        .data
                        .as_ref()
                        .is_some_and(|s| s.members.iter().any(|m| m.number == *number))
                {
                    return app
                        .open_target(crate::domain::Target {
                            repo: app.repo.clone(),
                            pr: Some(*number),
                            actions: None,
                        })
                        .unwrap_or_else(|e| {
                            app.status = e.to_string();
                            None
                        });
                }
            }
            _ => {}
        }
    }
    None
}
