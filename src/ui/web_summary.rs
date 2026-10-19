use super::*;
use crate::web_summary::Source;

fn section(label: &str, text: &str, width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let label_style = Style::default()
        .fg(rgb(theme.fg))
        .bg(rgb(crate::theme::blend(theme.panel, theme.fg, 16)))
        .add_modifier(Modifier::BOLD);
    textwrap::wrap(text, width.saturating_sub(8).max(1))
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            Line::from(vec![
                if i == 0 {
                    Span::styled(format!(" {label:<5} "), label_style)
                } else {
                    Span::raw("       ")
                },
                Span::raw(format!(" {}", text)),
            ])
        })
        .collect()
}

pub(super) fn draw(frame: &mut Frame, app: &mut App, geometry: &mut Geometry, theme: &Theme) {
    let Some(dialog) = app.web_summary.dialog.clone() else {
        return;
    };
    // A modal owns every authored control; no hidden controls remain live.
    geometry.shortcuts.fill(None);
    let size = frame.area();
    if size.width < 4 || size.height < 4 {
        app.web_summary.dialog.as_mut().unwrap().fits = false;
        return;
    }
    let width = size.width.saturating_sub(2).clamp(1, 98);
    let inner_width = width.saturating_sub(4).max(1) as usize;
    let mut rows = Vec::new();
    let identity = format!("@{} · {}", dialog.target.account, app.repo);
    rows.extend(textwrap::wrap(&identity, inner_width).into_iter().map(|s| {
        Line::styled(
            s.into_owned(),
            Style::default().add_modifier(Modifier::BOLD),
        )
    }));

    // All detected sources stay visible, wrapping as whole selectable chips.
    let mut source_row = Line::from(Span::styled(
        "Source ",
        Style::default().add_modifier(Modifier::BOLD),
    ));
    let mut source_hits = Vec::new();
    for (index, source) in dialog.sources.iter().enumerate() {
        let label = format!(
            "{}{} ",
            if index == dialog.source_index {
                "›"
            } else {
                " "
            },
            source.short_label()
        );
        let len = unicode_width::UnicodeWidthStr::width(label.as_str());
        if source_row.width() + len > inner_width {
            rows.push(source_row);
            source_row = Line::default();
        }
        source_hits.push((rows.len(), source_row.width(), len, index));
        let style = if index == dialog.source_index {
            Style::default()
                .fg(rgb(theme.bg))
                .bg(rgb(theme.fg))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(rgb(theme.fg))
                .bg(rgb(theme.active_panel()))
        };
        source_row.spans.push(Span::styled(label, style));
        source_row.spans.push(Span::raw(" "));
    }
    rows.push(source_row);
    let profile = if dialog.source().has_profile() {
        format!(
            "Profile: {}{} · run {} / attempt {}",
            dialog.profile,
            if dialog.editing_profile { "▏" } else { "" },
            dialog.target.run.id,
            dialog.target.run.attempt
        )
    } else if dialog.source() == Source::Safari {
        "Safari default profile only".into()
    } else if app.web_summary.environment_available {
        "GHT_GITHUB_USER_SESSION supplied · still requires approval".into()
    } else {
        "GHT_GITHUB_USER_SESSION not set · relaunch with it".into()
    };
    rows.extend(
        textwrap::wrap(&profile, inner_width)
            .into_iter()
            .map(|s| Line::raw(s.into_owned())),
    );
    rows.push(Line::default());

    let how = match dialog.source() {
        Source::Environment => {
            "Use the supplied value in memory; private pipe to the reader, never child environments. Released on exit."
        }
        Source::Safari => {
            "Read default cookies, no tabs/history. Full Disk Access may be needed. Private copies cleaned after reads; crashes can leave files."
        }
        _ => {
            "Read this profile + cookie DB via OS key (Keychain/keyring). Temporary whole-store copies deleted; crash leftovers possible."
        }
    };
    for (label, text) in [
        (
            "WHY",
            "GitHub has no documented API for runtime job summaries; read its web pages instead.",
        ),
        ("HOW", how),
        (
            "WHAT",
            "Import GitHub user_session only; login must match above. GitHub may update its session cookies.",
        ),
        (
            "USE",
            "Session/repo. y: on demand; Y: once per visited run (max 64). github.com HTTPS GETs; no writes, redirects or polling.",
        ),
        (
            "RISK",
            "Account-wide login, NOT read-only. OS may prompt and unlock other cookies. No credential cache.",
        ),
        (
            "ENV",
            "Manual: DevTools > Application/Storage > Cookies > github.com. Set raw user_session as GHT_GITHUB_USER_SESSION before launch; no history/.env.",
        ),
    ] {
        rows.extend(section(label, text, inner_width, theme));
    }
    let error_rows = dialog
        .error
        .as_deref()
        .filter(|e| *e != "Enlarge the terminal to see the full one-page disclosure.")
        .map(|error| {
            textwrap::wrap(error, inner_width)
                .into_iter()
                .map(|s| {
                    Line::styled(
                        s.into_owned(),
                        Style::default()
                            .fg(rgb(theme.removed))
                            .add_modifier(Modifier::BOLD),
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let controls = if dialog.editing_profile {
        [
            "Type profile · `Backspace` erase",
            "`Enter` finish · `Esc` finish",
        ]
    } else {
        [
            if dialog.source().has_profile() {
                "`←` `→` source · `p` profile"
            } else {
                "`←` `→` source"
            },
            if app.web_summary.grant.is_some() {
                "`y` on demand · `Y` + prefetch · `x` revoke · `Esc` cancel"
            } else {
                "`y` on demand · `Y` + prefetch · `Esc` cancel"
            },
        ]
    };
    let required = rows.len() + 4 + error_rows.len().max(1);
    let controls_width = controls
        .iter()
        .map(|text| hints(theme, text).width())
        .max()
        .unwrap_or(0);
    let fits = required <= size.height as usize && inner_width >= 45.max(controls_width);
    app.web_summary.dialog.as_mut().unwrap().fits = fits;
    if fits
        && dialog.error.as_deref()
            == Some("Enlarge the terminal to see the full one-page disclosure.")
    {
        app.web_summary.dialog.as_mut().unwrap().error = None;
    }
    let height = required.min(size.height as usize) as u16;
    let area = Rect::new(
        (size.width - width) / 2,
        (size.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    let title = if app
        .web_summary
        .grant
        .as_ref()
        .is_some_and(|g| g.mode == crate::web_summary::ReadMode::Prefetch)
    {
        " Allow GitHub web cookie? · prefetch ON "
    } else {
        " Allow GitHub web cookie? "
    };
    let panel = overlays::block(title, theme)
        .style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel)));
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let body = Rect::new(inner.x + 1, inner.y, inner_width as u16, inner.height);
    if !fits {
        // No scrolling or approval over hidden disclosure. Ordinary 80×24+
        // layouts fit; smaller/long-identity layouts ask for sufficient space.
        let text = format!(
            "One-page permission needs more room.\nEnlarge to at least {} columns × {} rows.\n{}",
            size.width.max((controls_width + 6) as u16).max(51),
            required,
            dialog
                .error
                .as_deref()
                .unwrap_or("No new cookie access has been approved here.")
        );
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), body);
        let line = hints(theme, "`Esc` cancel");
        let rect = Rect::new(body.x, inner.bottom().saturating_sub(1), body.width, 1);
        frame.render_widget(Paragraph::new(line.clone()), rect);
        pointer::shortcuts(frame, app, geometry, &line, rect, 0, None);
        return;
    }
    frame.render_widget(Paragraph::new(rows), body);
    if !dialog.editing_profile {
        for (row, x, len, index) in source_hits {
            let rect = Rect::new(body.x + x as u16, body.y + row as u16, len as u16, 1);
            geometry.web_summary_sources[index] = Some(rect);
            if index != dialog.source_index && pointer::over(app, rect) {
                // Hover is distinct from the inverse selected chip and its ›.
                for x in rect.x..rect.right() {
                    if let Some(cell) = frame.buffer_mut().cell_mut((x, rect.y)) {
                        cell.set_style(
                            Style::default()
                                .fg(rgb(theme.fg))
                                .bg(rgb(theme.cursor(theme.panel))),
                        );
                    }
                }
            }
        }
    }
    if !error_rows.is_empty() {
        let count = error_rows.len() as u16;
        frame.render_widget(
            Paragraph::new(error_rows),
            Rect::new(body.x, inner.bottom() - 2 - count, body.width, count),
        );
    }
    for (i, text) in controls.into_iter().enumerate() {
        let line = hints(theme, text);
        let rect = Rect::new(body.x, inner.bottom() - 2 + i as u16, body.width, 1);
        frame.render_widget(Paragraph::new(line.clone()), rect);
        pointer::shortcuts(frame, app, geometry, &line, rect, 0, None);
    }
}

pub(super) fn lines(app: &App, theme: &Theme, width: usize) -> Vec<Line<'static>> {
    let Some(target) = app.web_summary_display_target() else {
        return vec![];
    };
    let state = &app.web_summary;
    let pending = state.pending.as_ref().is_some_and(|r| r.target == target);
    let error = state
        .error
        .as_ref()
        .filter(|(t, _)| t.matches_snapshot(&target));
    let mut lines = vec![
        Line::styled(
            "RUNTIME JOB SUMMARIES",
            Style::default().add_modifier(Modifier::BOLD),
        ),
        hints(theme, "`s` read summaries · `S` cookie access"),
    ];
    if let Some((_, summaries)) = state
        .result
        .as_ref()
        .filter(|(t, _)| t.matches_snapshot(&target))
    {
        lines.push(Line::raw(format!(
            "Web snapshot · run {} / attempt {} · not live",
            target.run.id, target.run.attempt
        )));
        if summaries.is_empty() {
            lines.push(Line::raw("No runtime job summaries published in this snapshot. Running jobs may publish later."));
        }
        for summary in summaries {
            lines.push(Line::styled(
                summary.name.clone(),
                Style::default().add_modifier(Modifier::BOLD),
            ));
            if summary.markdown.is_empty() {
                lines.push(Line::raw("(Published summary is empty)"));
            } else {
                lines.extend(crate::document::prose_lines(
                    &summary.markdown,
                    width,
                    app.prefs.markdown,
                    theme,
                ));
            }
            lines.push(Line::default());
        }
    } else if !pending && error.is_none() {
        lines.push(Line::raw("Not read."));
    }
    // Status follows cached Markdown, never shifts the existing reader.
    if pending {
        lines.push(Line::raw("Reading with your permission… Ctrl+g cancels."));
    }
    if let Some((_, error)) = error {
        lines.extend(
            textwrap::wrap(error, width.max(1))
                .into_iter()
                .map(|l| Line::raw(l.into_owned())),
        );
    }
    lines.push(Line::default());
    lines
}
