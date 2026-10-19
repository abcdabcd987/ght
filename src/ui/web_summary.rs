use super::*;

pub(super) fn draw(frame: &mut Frame, app: &mut App, geometry: &mut Geometry, theme: &Theme) {
    let Some(dialog) = app.web_summary.dialog.as_mut() else {
        return;
    };
    let size = frame.area();
    let width = size.width.saturating_sub(2).min(86);
    let height = size.height.saturating_sub(2).min(29);
    let area = Rect::new(
        (size.width - width) / 2,
        (size.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    let panel = overlays::block(" Allow GitHub web cookie? ", theme)
        .style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel)));
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let text = [
        "WHY  GitHub has no documented API for runtime job-summary Markdown (GITHUB_STEP_SUMMARY). Checks output is a different source. ght reads GitHub's web pages instead; those routes can change.",
        "HOW  Only after you press y: read the chosen browser's profile metadata and cookie store, using its OS decryption key. macOS may prompt for Keychain access; Linux needs an unlocked Secret Service/KWallet. The library may copy the whole store to a private temporary snapshot. ght removes it after completion/cancel; a process/system crash can leave it behind. Safari imports its default profile only (no tabs database), is macOS-only, and may require broad Full Disk Access; you can decline and use the environment.",
        "WHAT  Keep only github.com's secure user_session cookie. No passwords, browsing history, or other site's cookies are sent. Your browser session must match the gh account shown above. Multiple profiles are never silently combined.",
        "USE  Send the cookie only to https://github.com with GET requests: validate login, read this exact run/attempt page, then its raw job-summary Markdown. No redirect following, writes, automatic polling, or other-run fetches. The cookie jar is dropped after this read; imported cookies are not reused. Environment input is held in process memory until exit, removed from child environments, and passed to this reader over a private pipe.",
        "RISK  user_session is an account-wide login credential, NOT a read-only token. OS access may unlock more than GitHub; approve only if you trust this program. Summary text is untrusted display data, never commands. Escape declines without cookie-store/keychain access or web requests.",
        "MANUAL  Sign in to github.com. Chrome/Comet: DevTools > Application > Cookies > https://github.com. Safari: Web Inspector > Storage > Cookies. Copy the raw user_session value (not its name, not URL-decoded). Set GHT_GITHUB_USER_SESSION for this launch; never save it in shell history, config, or a .env file. You still must confirm here.",
        "EXAMPLE (macOS, after copying; shell tracing OFF): GHT_GITHUB_USER_SESSION=\"$(pbpaste)\" ght OWNER/REPO. Linux: use your clipboard tool or a hidden shell read, then unset the variable. Clear the clipboard afterwards.",
    ];
    let body_width = inner.width.saturating_sub(2).max(1) as usize;
    let scope = format!(
        "SCOPE  {} · run {} / attempt {} · account {} · source {}{}",
        app.repo,
        dialog.target.run.id,
        dialog.target.run.attempt,
        dialog.target.account,
        dialog.source().label(),
        if dialog.source().has_profile() {
            format!(" · profile {}", dialog.profile)
        } else {
            String::new()
        }
    );
    let rows: Vec<Line<'static>> = std::iter::once(scope.as_str())
        .chain(text.iter().copied())
        .chain(
            dialog
                .error
                .as_deref()
                .filter(|message| *message != "Scroll to the end of the explanation first."),
        )
        .flat_map(|s| {
            textwrap::wrap(s, body_width)
                .into_iter()
                .map(|l| Line::raw(l.into_owned()))
                .chain(std::iter::once(Line::default()))
        })
        .collect();
    let body_height = inner.height.saturating_sub(6);
    dialog.scroll = dialog
        .scroll
        .min(rows.len().saturating_sub(body_height as usize));
    if body_height > 0 && dialog.scroll + body_height as usize >= rows.len() {
        dialog.read_to_end = true;
        if dialog.error.as_deref() == Some("Scroll to the end of the explanation first.") {
            dialog.error = None;
        }
    }
    let source = format!(
        "Source: {}{}   ·   {}",
        dialog.source().label(),
        if dialog.source() == crate::web_summary::Source::Environment {
            if app.web_summary.environment_available {
                " (provided)"
            } else {
                " (not set)"
            }
        } else {
            ""
        },
        if dialog.source().has_profile() {
            format!(
                "Profile: {}{}",
                dialog.profile,
                if dialog.editing_profile { " ▏" } else { "" }
            )
        } else {
            String::new()
        }
    );
    let account = format!("Account: {}", dialog.target.account);
    for (i, text) in [source, account].into_iter().enumerate() {
        let line = Line::raw(text);
        let offset = if i == 0 && dialog.editing_profile {
            line.width().saturating_sub(inner.width as usize)
        } else {
            0
        };
        frame.render_widget(
            Paragraph::new(viewport::window(
                &line,
                offset,
                inner.width as usize,
                Style::default(),
            )),
            Rect::new(inner.x, inner.y + i as u16, inner.width, 1),
        );
    }
    frame.render_widget(
        Paragraph::new(
            rows.iter()
                .skip(dialog.scroll)
                .take(body_height as usize)
                .cloned()
                .collect::<Vec<_>>(),
        ),
        Rect::new(inner.x + 1, inner.y + 2, body_width as u16, body_height),
    );
    let notice = dialog.error.clone().unwrap_or_else(|| {
        if dialog.read_to_end {
            "One read only · every new read asks again.".into()
        } else {
            "Read to the end before allowing access.".into()
        }
    });
    let editing = dialog.editing_profile;
    let ready = dialog.read_to_end;
    let has_profile = dialog.source().has_profile();
    let footer_y = inner.bottom().saturating_sub(4);
    frame.render_widget(
        Paragraph::new(notice).style(Style::default().fg(rgb(theme.focus))),
        Rect::new(inner.x, footer_y, inner.width, 1),
    );
    // Never leave hidden underlying action hit targets live behind a modal.
    geometry.shortcuts.fill(None);
    let controls: Vec<&'static str> = if editing {
        vec![
            "Type profile directory · `Backspace` erase",
            "`Enter` finish editing · `Esc` finish editing",
        ]
    } else {
        vec![
            if has_profile {
                "`←` / `→` source · `p` edit profile"
            } else {
                "`←` / `→` source"
            },
            if ready {
                "`y` allow this read · `Esc` cancel"
            } else {
                "`Esc` cancel · approval disabled until end"
            },
        ]
    };
    for (i, text) in controls.into_iter().enumerate() {
        let line = hints(theme, text);
        let rect = Rect::new(inner.x, footer_y + 1 + i as u16, inner.width, 1);
        frame.render_widget(Paragraph::new(line.clone()), rect);
        pointer::shortcuts(frame, app, geometry, &line, rect, 0, None);
    }
    let line = if editing {
        Line::raw("Profile directory only, e.g. Default or Profile 1")
    } else {
        hints(theme, "`↑` `↓` scroll · `PgUp` `PgDn` · `End` bottom")
    };
    let rect = Rect::new(inner.x, inner.bottom() - 1, inner.width, 1);
    frame.render_widget(Paragraph::new(line.clone()), rect);
    pointer::shortcuts(frame, app, geometry, &line, rect, 0, None);
}

pub(super) fn lines(app: &App, theme: &Theme, width: usize) -> Vec<Line<'static>> {
    let Some(target) = app.web_summary_target() else {
        return vec![];
    };
    let state = &app.web_summary;
    let pending = state.pending.as_ref().is_some_and(|r| r.target == target);
    let error = state.error.as_ref().filter(|(t, _)| *t == target);
    let mut lines = vec![Line::styled(
        "RUNTIME JOB SUMMARIES",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    if let Some((_, summaries)) = state.result.as_ref().filter(|(t, _)| *t == target) {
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
        lines.push(Line::raw(
            "Not read. Press s to choose a browser or environment cookie and review permission.",
        ));
    }
    // Refresh status follows retained Markdown, never inserted above the
    // reader's existing text. Compact chrome/status also exposes it offscreen.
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
