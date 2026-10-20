//! Geometry for authored controls only. Remote Markdown never becomes a button.
use super::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShortcutHit {
    pub area: Rect,
    pub key: KeyEvent,
    pub owner: Option<usize>,
    pub input: InputOwner,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputOwner {
    Page,
    Ci,
    Editor(EditTarget),
    Reply(u64),
    Overlay,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct CiOwner {
    generation: u64,
    revision: u64,
    run: Option<crate::ci::RunKey>,
    job: Option<crate::ci::JobKey>,
    check: Option<crate::ci::CheckId>,
    group: Option<crate::ci::GroupId>,
    tree_focus: bool,
    tree_top: usize,
    content_top: usize,
}
pub(super) fn ci_owner(app: &App) -> Option<CiOwner> {
    let view = app.ci.view.as_ref()?;
    Some(CiOwner {
        generation: app.generation,
        revision: app.ci.revision,
        run: view.run,
        job: view.job,
        check: view.check,
        group: view.selected_group,
        tree_focus: view.tree_focus,
        tree_top: view.tree_scroll.top,
        content_top: view.scroll.top,
    })
}
pub(super) fn input_owner(app: &App) -> InputOwner {
    if let Some(editor) = &app.editor {
        InputOwner::Editor(editor.target)
    } else if let Some(editor) = &app.conversation.editor {
        InputOwner::Reply(editor.id)
    } else if app.review_dialog.is_some()
        || app.navigation.dialog.is_some()
        || app.stack.popup
        || app.web_summary.dialog.is_some()
        || app.theme_picker.is_some()
        || app.menu.is_some()
        || app.help
        || app.diagnostics.is_some()
        || app.search.is_some()
        || app.local.pane.is_some()
        || app.conversation.active()
        || app.input_suspended
    {
        InputOwner::Overlay
    } else if app.ci.view.is_some() {
        InputOwner::Ci
    } else if canonical_keys_available(app) {
        InputOwner::Page
    } else {
        InputOwner::Overlay
    }
}
pub(super) fn over(app: &App, area: Rect) -> bool {
    app.pointer.is_some_and(|p| area.contains(p.into()))
}
fn event(label: &str) -> Option<KeyEvent> {
    let label = label.trim();
    let control = label
        .strip_prefix("Ctrl+")
        .or_else(|| label.strip_prefix('^'));
    if let Some(letter) = control {
        let mut chars = letter.chars();
        let c = chars.next()?;
        return chars.next().is_none().then_some(KeyEvent::new(
            KeyCode::Char(c.to_ascii_lowercase()),
            KeyModifiers::CONTROL,
        ));
    }
    let key = match label {
        "Esc" => KeyCode::Esc,
        "Enter" => KeyCode::Enter,
        "Backspace" => KeyCode::Backspace,
        "Tab" => KeyCode::Tab,
        "Space" => KeyCode::Char(' '),
        "↑" => KeyCode::Up,
        "↓" => KeyCode::Down,
        "←" => KeyCode::Left,
        "→" => KeyCode::Right,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PgUp" => KeyCode::PageUp,
        "PgDn" => KeyCode::PageDown,
        _ => {
            let mut chars = label.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            KeyCode::Char(c)
        }
    };
    Some(KeyEvent::new(
        key,
        if matches!(key,KeyCode::Char(c) if c.is_ascii_uppercase()) {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        },
    ))
}
pub(super) fn shortcuts(
    frame: &mut Frame,
    app: &App,
    geometry: &mut Geometry,
    line: &Line<'_>,
    area: Rect,
    horizontal: usize,
    owner: Option<usize>,
) {
    let (left, capacity) = if owner.is_some() {
        viewport::window_cells(line.width(), horizontal, area.width as usize)
    } else {
        (0, area.width as usize)
    };
    let mut offset = 0;
    for span in &line.spans {
        let width = span.width();
        if span.style.bg.is_some()
            && span.style.add_modifier.contains(Modifier::BOLD)
            && offset >= horizontal
            && offset + width <= horizontal + capacity
            && let Some(key) = event(&span.content)
            && let Some(slot) = geometry.shortcuts.iter_mut().find(|s| s.is_none())
        {
            let rect = Rect::new(
                area.x + (left + offset - horizontal) as u16,
                area.y,
                width as u16,
                1,
            );
            *slot = Some(ShortcutHit {
                area: rect,
                key,
                owner,
                input: input_owner(app),
            });
            highlight(frame, app, rect, true);
        }
        offset += width;
    }
}
pub(super) fn highlight(frame: &mut Frame, app: &App, area: Rect, enabled: bool) {
    if enabled && over(app, area) {
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if let Some(cell) = frame.buffer_mut().cell_mut((x, y)) {
                    cell.set_style(
                        Style::default()
                            .fg(rgb(app.theme().bg))
                            .bg(rgb(app.theme().fg))
                            .add_modifier(Modifier::BOLD),
                    );
                }
            }
        }
    }
}
pub(super) fn diff_comment(
    frame: &mut Frame,
    app: &App,
    geometry: &mut Geometry,
    index: usize,
    area: Rect,
) {
    let Some(point) = app.pointer else { return };
    if !area.contains(point.into()) {
        return;
    }
    let (pane, side) = if app.prefs.layout == DiffLayout::Split {
        let half = area.width.saturating_sub(1) / 2;
        let divider = area.x + half;
        if point.0 == divider {
            return;
        }
        if point.0 < divider {
            (Rect::new(area.x, area.y, half, 1), Side::Left)
        } else {
            (
                Rect::new(divider + 1, area.y, area.width - half - 1, 1),
                Side::Right,
            )
        }
    } else {
        (area, app.side)
    };
    if pane.width < 3 || app.comment_anchor_at(index, side).is_err() {
        return;
    }
    let rect = Rect::new(pane.right() - 3, pane.y, 3, 1);
    frame.render_widget(
        Paragraph::new("[+]").style(
            Style::default()
                .fg(rgb(app.theme().fg))
                .bg(rgb(app.theme().active_panel()))
                .add_modifier(Modifier::BOLD),
        ),
        rect,
    );
    highlight(frame, app, rect, true);
    geometry.add_comment = Some((rect, index, side));
}
