//! One input owner for the overall message and review decision.
use super::*;
use crate::domain::ReviewDecision;

pub(super) fn draw(
    frame: &mut Frame,
    app: &mut App,
    bounds: Rect,
    geometry: &mut Geometry,
    theme: &Theme,
) {
    let bounds = if bounds.height < 10 {
        Rect::new(
            frame.area().x,
            frame.area().y,
            frame.area().width,
            frame.area().height.saturating_sub(3),
        )
    } else {
        bounds
    };
    let mut area = overlays::area(bounds, 78, 20);
    if area.height < 8 && bounds.height >= 8 {
        // Keep two message rows without hiding decisions/actions or the footer.
        area.y = bounds.y;
        area.height = 8;
    }
    geometry.review_composer = area;
    overlays::surface(frame, bounds, area, theme, true);
    let invalid = if app.unsaved {
        Some("Save/export conflicting text first".into())
    } else {
        app.draft
            .as_ref()
            .zip(app.pr.as_ref())
            .and_then(|(draft, pr)| {
                draft
                    .prepare(pr, app.editor.as_ref().unwrap().decision)
                    .err()
                    .map(|e| e.to_string())
            })
    };
    let counts = app.draft.as_ref().map_or(String::new(), |d| {
        format!(
            "{} inline comments included · {} left in drafts",
            d.comments.iter().filter(|c| c.staged).count(),
            d.comments.iter().filter(|c| !c.staged).count()
        )
    });
    let pointer = app.pointer;
    let editor = app.editor.as_mut().unwrap();
    let controls = if app.unsaved {
        "`^X` export · `^R` reload"
    } else if invalid.is_some() {
        "`Tab` next · `Esc` save"
    } else if area.width < 60 {
        "`Tab` next · `^S` preview · `Esc` save"
    } else {
        "`Tab` next · `↑↓` decision · `Ctrl+s` preview · `Esc` save"
    };
    let panel = overlays::block(
        if app.unsaved {
            " Finish your review · UNSAVED "
        } else {
            " Finish your review "
        },
        theme,
    )
    .title_bottom(hints(theme, controls));
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let compact = inner.height < 10;
    let text_height = inner
        .height
        .saturating_sub(if compact { 4 } else { 6 })
        .max(1);
    let body = Rect::new(
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        text_height,
    );
    geometry.editor = body;
    let focused = editor.review_focus == ReviewFocus::Message;
    editor.text.set_block(if text_height >= 4 {
        block(" Overall message ", focused, theme)
    } else {
        Block::default()
    });
    editor
        .text
        .set_style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel)));
    editor
        .text
        .set_cursor_line_style(Style::default().bg(rgb(if focused {
            theme.active_panel()
        } else {
            theme.panel
        })));
    editor.text.set_cursor_style(if focused {
        Style::default().add_modifier(Modifier::REVERSED)
    } else {
        Style::default()
    });
    frame.render_widget(&editor.text, body);
    for (i, (decision, label)) in [
        (ReviewDecision::Comment, "Comment"),
        (ReviewDecision::Approve, "Approve"),
        (ReviewDecision::RequestChanges, "Request changes"),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(body.x, body.bottom() + i as u16, body.width, 1);
        if rect.y >= inner.bottom().saturating_sub(1) {
            continue;
        }
        geometry.review_choices[i] = rect;
        let chosen = editor.decision == decision;
        frame.render_widget(
            Paragraph::new(format!("{} {label}", if chosen { "(●)" } else { "( )" })).style(
                Style::default().fg(rgb(theme.fg)).bg(rgb(
                    if (chosen && editor.review_focus == ReviewFocus::Decision)
                        || pointer.is_some_and(|p| rect.contains(p.into()))
                    {
                        theme.active_panel()
                    } else {
                        theme.panel
                    },
                )),
            ),
            rect,
        );
    }
    if !compact {
        frame.render_widget(
            Paragraph::new(counts).style(Style::default().fg(rgb(theme.muted))),
            Rect::new(body.x, body.bottom() + 3, body.width, 1),
        );
        if let Some(reason) = &invalid {
            frame.render_widget(
                Paragraph::new(safe_text(reason)).style(Style::default().fg(rgb(theme.muted))),
                Rect::new(body.x, body.bottom() + 4, body.width, 1),
            );
        }
    }
    let y = inner.bottom().saturating_sub(1);
    geometry.review_cancel = Rect::new(body.x, y, 8.min(body.width), 1);
    let submit = Rect::new(body.right().saturating_sub(18), y, 18.min(body.width), 1);
    if invalid.is_none() {
        geometry.review_submit = submit;
    }
    for (rect, label, focus, enabled) in [
        (
            geometry.review_cancel,
            " Cancel ",
            ReviewFocus::Cancel,
            true,
        ),
        (
            submit,
            " Preview review → ",
            ReviewFocus::Preview,
            invalid.is_none(),
        ),
    ] {
        frame.render_widget(
            Paragraph::new(label).style(
                Style::default()
                    .fg(rgb(if enabled { theme.fg } else { theme.muted }))
                    .bg(rgb(
                        if enabled
                            && (editor.review_focus == focus
                                || pointer.is_some_and(|p| rect.contains(p.into())))
                        {
                            theme.active_panel()
                        } else {
                            theme.panel
                        },
                    ))
                    .add_modifier(if enabled {
                        Modifier::BOLD
                    } else {
                        Modifier::DIM
                    }),
            ),
            rect,
        );
    }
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
