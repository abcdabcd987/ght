use super::*;
use crate::ci::Status;
use crate::ci::{GroupId, OutputId, Read};

#[derive(Default)]
pub(crate) struct Cache {
    context: Option<crate::ci::Context>,
    revision: u64,
    theme: usize,
    rows: Vec<Line<'static>>,
    width: usize,
    job: Option<crate::ci::JobKey>,
    log_rows: Vec<(crate::ci::GroupId, usize)>,
}

pub(super) fn status_color(status: Status, theme: &Theme, background: [u8; 3]) -> Color {
    let color = match status {
        Status::Queued | Status::Running => {
            if theme.appearance == "light" {
                [144, 104, 0]
            } else {
                [210, 153, 34]
            }
        }
        Status::Passed => theme.added,
        Status::Failed => theme.removed,
        Status::Unknown | Status::Skipped | Status::Cancelled => theme.muted,
    };
    // Status labels are text, not syntax. Correct against the actual painted
    // surface (including selection), while retaining the palette hue if possible.
    for step in 0..=10 {
        let candidate = crate::theme::blend(color, theme.fg, step * 10);
        if crate::theme::contrast(candidate, background) >= 4.5 {
            return rgb(candidate);
        }
    }
    rgb(if crate::theme::contrast([0; 3], background) >= 4.5 {
        [0; 3]
    } else {
        [255; 3]
    })
}
fn status_line(status: Status, text: impl Into<String>, theme: &Theme) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("{:<12} ", status.label()),
            Style::default().fg(status_color(status, theme, theme.bg)),
        ),
        Span::raw(text.into()),
    ])
}
fn timestamp(value: &str) -> String {
    crate::activity::format_date(value.parse().ok())
}
struct OutputLabel {
    output: OutputId,
    title: String,
    status: Status,
}
fn output_lines(
    app: &App,
    theme: &Theme,
    label: OutputLabel,
    lines: &mut Vec<Line<'static>>,
    group_rows: &mut Vec<(GroupId, usize)>,
    log_rows: &mut Vec<(GroupId, usize)>,
) {
    let OutputLabel {
        output,
        title,
        status,
    } = label;
    let view = app.ci.view.as_ref().unwrap();
    let group = output.group();
    let open = view
        .groups
        .get(&group)
        .copied()
        .unwrap_or(view.groups_default_open);
    group_rows.push((group, lines.len()));
    log_rows.push((group, lines.len()));
    lines.push(Line::from(vec![
        key(theme, if open { " − " } else { " + " }),
        Span::styled(
            format!(" {} ", status.label()),
            Style::default().fg(status_color(status, theme, theme.bg)),
        ),
        Span::styled(title, Style::default().add_modifier(Modifier::BOLD)),
        Span::styled(
            if open {
                " · click to fold"
            } else {
                " · click / Space to load"
            },
            Style::default().fg(rgb(theme.muted)),
        ),
    ]));
    if !open {
        return;
    }
    let pending = app
        .ci
        .pending
        .as_ref()
        .map(|r| r.read)
        .or(app.ci.next)
        .is_some_and(|r| matches!(r,Read::Output(p) if p.output==output && Some(p.job)==view.job));
    if let Some(error) = view.output_errors.get(&output) {
        lines.push(Line::styled(
            format!("  Unavailable: {error}"),
            Style::default().fg(rgb(theme.removed)),
        ));
        lines.push(Line::raw(if view.output_pages.contains_key(&output) {
            "  Previous window retained · ,/. choose or retry a window"
        } else {
            "  Close/reopen to retry · whole-job paging is separate below"
        }));
    }
    let page = view.output_pages.get(&output);
    let legacy = (output == OutputId::Job)
        .then_some(app.ci.log.as_ref())
        .flatten();
    if pending {
        lines.push(Line::raw(if page.is_some() {
            "  Loading next window… retaining previous output"
        } else {
            "  Loading output… (bounded download / decode)"
        }));
    }
    let log = page.map(|p| &p.log).or_else(|| legacy.map(|(_, l)| l));
    let Some(log) = log else {
        if !pending && !view.output_errors.contains_key(&output) {
            lines.push(Line::raw(if status.active() {
                "  Status is polled; console output waits for job completion."
            } else if status == Status::Skipped {
                "  Skipped / neutral step · no output requested."
            } else {
                "  Output not loaded · close/reopen to request."
            }));
        }
        return;
    };
    if let Some(page) = page {
        lines.push(Line::raw(format!(
            "  {} · decoded byte window {} / {}",
            page.source, page.start, page.total
        )));
        let mut spans = vec![
            Span::raw("  "),
            key(theme, ","),
            Span::raw(" previous · "),
            key(theme, "."),
            Span::raw(if page.next.is_some() {
                " next window"
            } else {
                " end of loaded output"
            }),
        ];
        if page.log.truncated {
            spans.push(Span::raw(" · TRUNCATED line/window"));
        }
        lines.push(Line::from(std::mem::take(&mut spans)));
    }
    if log.truncated {
        lines.push(Line::raw(
            "  TRUNCATED · bounded line/window; next window preserves remaining bytes",
        ));
    }
    if log.lines.is_empty() {
        lines.push(Line::raw("  (Empty returned output window)"));
    }
    let base = page.map_or(0, |p| p.start as usize);
    let overrides = log
        .groups
        .iter()
        .filter_map(|g| {
            view.groups
                .get(&output.line(base + g.start))
                .map(|open| (g.id, *open))
        })
        .collect();
    let groups: std::collections::BTreeMap<_, _> =
        log.groups.iter().map(|g| (g.start, g)).collect();
    for i in log.visible(&overrides, view.groups_default_open) {
        let id = output.line(base + i);
        log_rows.push((id, lines.len()));
        let mut spans = vec![Span::styled(
            format!("  {:>6} ", i + 1),
            Style::default().fg(rgb(theme.muted)),
        )];
        if let Some(Some(elapsed)) = log.elapsed.get(i) {
            spans.push(Span::styled(
                crate::ci::elapsed_label(*elapsed),
                Style::default()
                    .fg(rgb(theme.fg))
                    .bg(rgb(theme.active_panel())),
            ));
            spans.push(Span::raw(" "));
        }
        if let Some(group) = groups.get(&i) {
            group_rows.push((id, lines.len()));
            let open = view
                .groups
                .get(&id)
                .copied()
                .unwrap_or(view.groups_default_open);
            spans.push(Span::raw("  ".repeat(group.depth.min(20))));
            spans.push(key(theme, if open { " − " } else { " + " }));
            spans.push(Span::styled(
                format!(
                    " {}{}",
                    group.title,
                    if group.complete {
                        ""
                    } else {
                        " · incomplete in window"
                    }
                ),
                Style::default().add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::raw(log.lines[i].clone()));
        }
        lines.push(Line::from(spans));
    }
}
fn lines(
    app: &App,
    theme: &Theme,
    group_rows: &mut Vec<(crate::ci::GroupId, usize)>,
    log_rows: &mut Vec<(crate::ci::GroupId, usize)>,
) -> Vec<Line<'static>> {
    let state = &app.ci;
    let view = state.view.as_ref().unwrap();
    let mut lines = Vec::new();
    if let Some((_, error)) = &state.error {
        lines.push(Line::styled(
            format!("Unavailable: {error}"),
            Style::default().fg(rgb(theme.removed)),
        ));
        lines.push(Line::raw("r retries · previous data below may be stale"));
    }
    let detail = state
        .detail
        .as_ref()
        .filter(|d| Some(d.run.key) == view.run);
    if let Some(job) = view
        .job
        .and_then(|key| detail?.jobs.iter().find(|j| j.key == key))
    {
        lines.push(status_line(job.status, job.name.clone(), theme));
        lines.push(Line::raw(format!(
            "Runner: {} · started {}",
            job.runner,
            timestamp(&job.started)
        )));
        if !job.completed.is_empty() {
            lines.push(Line::raw(format!(
                "Completed: {}",
                timestamp(&job.completed)
            )));
        }
        lines.push(Line::default());
        lines.push(Line::styled(
            "STEPS · click a [+] row to load · n/N selects · Space toggles",
            Style::default().add_modifier(Modifier::BOLD),
        ));
        for (position, step) in job.steps.iter().enumerate() {
            output_lines(
                app,
                theme,
                OutputLabel {
                    output: OutputId::Step {
                        number: step.number,
                        position,
                    },
                    title: format!("{}  {}", step.number, step.name),
                    status: step.status,
                },
                &mut lines,
                group_rows,
                log_rows,
            );
        }
        if job.steps.is_empty() {
            lines.push(Line::raw("(No step metadata returned for this job)"));
        }
        lines.push(Line::default());
        output_lines(
            app,
            theme,
            OutputLabel {
                output: OutputId::Job,
                title: "Whole job (paged) · not step-attributed".into(),
                status: job.status,
            },
            &mut lines,
            group_rows,
            log_rows,
        );
    } else if let Some(detail) = detail {
        let run = &detail.run;
        lines.push(status_line(
            run.status,
            format!("{} #{} · attempt {}", run.name, run.number, run.key.attempt),
            theme,
        ));
        lines.push(Line::raw(run.title.clone()));
        lines.push(Line::raw(format!(
            "Triggered by {} · commit {}",
            run.event,
            run.head.chars().take(12).collect::<String>()
        )));
        lines.push(Line::raw(format!(
            "Started {} · updated {}",
            timestamp(&run.started),
            timestamp(&run.updated)
        )));
        let failed = detail
            .jobs
            .iter()
            .filter(|j| j.status == Status::Failed)
            .count();
        lines.push(Line::raw(format!(
            "{} loaded jobs · {failed} failed jobs · failed test count not reported",
            detail.jobs.len()
        )));
        lines.push(Line::default());
        lines.push(Line::styled(
            "JOBS",
            Style::default().add_modifier(Modifier::BOLD),
        ));
        for job in &detail.jobs {
            lines.push(status_line(job.status, job.name.clone(), theme));
        }
        lines.push(Line::default());
        for warning in &detail.warnings {
            lines.push(Line::raw(format!("PARTIAL: {warning}")));
        }
        lines.push(Line::raw(
            "Status and steps refresh while running. Select a job for steps and logs.",
        ));
        lines.push(Line::raw(
            "Runtime job summaries (GitHub's Markdown reports) are not yet loaded in this view.",
        ));
        if let Some(summary) = app.ci_summary() {
            for warning in &summary.warnings {
                lines.push(Line::raw(format!("CURRENT HEAD NOTICE: {warning}")));
            }
            for check in summary
                .checks
                .iter()
                .filter(|c| c.run == Some(run.key) && !c.output.is_empty())
            {
                lines.push(Line::default());
                lines.push(Line::styled(
                    format!("CHECK OUTPUT · {}", check.name),
                    Style::default().add_modifier(Modifier::BOLD),
                ));
                lines.extend(check.output.lines().map(|s| Line::raw(s.to_string())));
            }
        }
    } else if let Some(run) = view.run {
        lines.push(Line::raw(format!(
            "Run {} · attempt {}",
            run.id, run.attempt
        )));
        lines.push(Line::raw(if state.error.is_some() {
            "Run/jobs unavailable · r retries"
        } else if state
            .pending
            .as_ref()
            .is_some_and(|p| p.read == Read::Detail(run))
            || state.next == Some(Read::Detail(run))
        {
            "Loading run and jobs…"
        } else {
            "Run/jobs not loaded · r to request"
        }));
    } else if let Some(check) = view
        .check
        .and_then(|id| app.ci_summary()?.checks.iter().find(|c| c.id == id))
    {
        lines.push(status_line(check.status, check.name.clone(), theme));
        lines.push(Line::raw(
            "External check · no verified Actions run/job mapping",
        ));
        lines.push(Line::raw(check.url.clone()));
        lines.push(Line::default());
        lines.extend(check.output.lines().map(|s| Line::raw(s.to_string())));
    } else {
        lines.push(Line::raw("CI Summary · current loaded head"));
        if let Some(summary) = app.ci_summary() {
            lines.push(Line::raw(summary.label()));
            for check in &summary.checks {
                lines.push(status_line(check.status, check.name.clone(), theme));
            }
            for warning in &summary.warnings {
                lines.push(Line::raw(format!("NOTICE: {warning}")));
            }
            if !summary.loaded {
                lines.push(Line::raw(if state.error.is_some() {
                    "CI checks/runs unavailable · r retries"
                } else {
                    "Loading CI checks and runs…"
                }));
            }
            if summary.loaded && summary.runs.is_empty() && summary.warnings.is_empty() {
                lines.push(Line::raw(
                    "No Actions runs loaded for this head. External checks may still be listed.",
                ));
            }
        } else {
            lines.push(Line::raw(if state.error.is_some() {
                "CI unavailable · r retries"
            } else {
                "Loading CI…"
            }));
        }
    }
    lines
}
pub(super) fn draw(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    geometry: &mut Geometry,
    theme: &Theme,
) {
    let title = app.ci.view.as_ref().and_then(|v| v.run).map_or_else(
        || " CI · current-head checks ".into(),
        |key| {
            let total = app
                .ci_summary()
                .filter(|s| s.loaded)
                .and_then(|s| s.runs.iter().find(|r| r.key.id == key.id))
                .map_or("?".into(), |r| r.key.attempt.to_string());
            if area.width < 90 {
                format!(" CI · attempt {}/{} ", key.attempt, total)
            } else {
                format!(" CI · attempt {}/{} · run {} ", key.attempt, total, key.id)
            }
        },
    );
    let title = if app.ci.error.is_some()
        || app
            .ci
            .view
            .as_ref()
            .is_some_and(|v| !v.output_errors.is_empty())
    {
        format!(" READ ERROR · {title}")
    } else if app
        .ci
        .detail
        .as_ref()
        .is_some_and(|d| !d.warnings.is_empty())
        || app.ci_summary().is_some_and(|s| !s.warnings.is_empty())
    {
        format!(" PARTIAL · {title}")
    } else {
        title
    };
    let truncated = app.ci.log.as_ref().is_some_and(|(_, l)| l.truncated)
        || app
            .ci
            .view
            .as_ref()
            .is_some_and(|v| v.output_pages.values().any(|p| p.log.truncated));
    let mut title = Line::raw(if truncated {
        format!(" TRUNCATED · {title}")
    } else {
        title
    });
    title
        .spans
        .extend(hints(theme, " · `{` / `}` attempts · `w` runs").spans);
    let outer = block(title, true, theme);
    let inner = outer.inner(area);
    app.ci.view.as_mut().unwrap().sidebar_limit = inner.width.saturating_sub(20);
    frame.render_widget(outer, area);
    let columns = Layout::horizontal([
        Constraint::Length(
            app.prefs
                .sidebar_width
                .min(inner.width.saturating_sub(20))
                .max(16.min(inner.width)),
        ),
        Constraint::Min(20),
    ])
    .split(inner);
    let tree_focus = app.ci.view.as_ref().unwrap().tree_focus;
    let pending = app.ci.pending.as_ref().map(|r| r.read);
    let tree = block(
        if matches!(pending, Some(Read::Detail(_))) {
            " Jobs · loading… "
        } else {
            " Jobs "
        },
        tree_focus,
        theme,
    );
    let tree_area = tree.inner(columns[0]);
    frame.render_widget(tree, columns[0]);
    geometry.ci_tree = tree_area;
    let detail = app
        .ci
        .detail
        .as_ref()
        .filter(|d| Some(d.run.key) == app.ci.view.as_ref().unwrap().run);
    let jobs = detail.map_or(&[][..], |d| &d.jobs);
    let selected = app
        .ci
        .view
        .as_ref()
        .unwrap()
        .job
        .and_then(|key| jobs.iter().position(|j| j.key == key))
        .map_or(0, |i| i + 1);
    let view = app.ci.view.as_mut().unwrap();
    view.tree_scroll
        .resize(tree_area.height as usize, jobs.len() + 1);
    for i in
        view.tree_scroll.top..(view.tree_scroll.top + tree_area.height as usize).min(jobs.len() + 1)
    {
        let y = tree_area.y + (i - view.tree_scroll.top) as u16;
        let background = if i == selected {
            theme.active_panel()
        } else {
            theme.bg
        };
        let line = if i == 0 {
            Line::raw("Summary")
        } else {
            Line::from(vec![
                Span::styled(
                    format!("{} ", jobs[i - 1].status.label()),
                    Style::default().fg(status_color(jobs[i - 1].status, theme, background)),
                ),
                Span::raw(jobs[i - 1].name.clone()),
            ])
        };
        let style = Style::default().fg(rgb(theme.fg)).bg(rgb(background));
        frame.render_widget(
            Paragraph::new(viewport::window(&line, 0, tree_area.width as usize, style))
                .style(style),
            Rect::new(tree_area.x, y, tree_area.width, 1),
        );
    }
    let name = if let Some(key) = view.job {
        let name = jobs
            .iter()
            .find(|j| j.key == key)
            .map_or("Job", |j| j.name.as_str());
        format!(
            " {} · {name} ",
            if view.follow { "FOLLOW" } else { "PAUSED" }
        )
    } else {
        " Summary ".into()
    };
    let content = block(name, !tree_focus, theme).title_bottom(if view.job.is_some() {
        hints(theme, "`n/N` group · `Space` toggle · `,/.` output")
    } else {
        Line::default()
    });
    let content_area = content.inner(columns[1]);
    frame.render_widget(content, columns[1]);
    geometry.ci_content = content_area;
    if app.ci_cache.context != app.ci.context
        || app.ci_cache.revision != app.ci.revision
        || app.ci_cache.theme != app.theme_index
        || app.ci_cache.rows.is_empty()
    {
        let view = app.ci.view.as_ref().unwrap();
        let landmark = if !view.follow
            && app.ci_cache.context == app.ci.context
            && app.ci_cache.job == view.job
        {
            app.ci_cache
                .log_rows
                .binary_search_by_key(&view.scroll.top, |(_, row)| *row)
                .ok()
                .map(|i| app.ci_cache.log_rows[i].0)
        } else {
            None
        };
        let mut groups = Vec::new();
        let mut log_rows = Vec::new();
        let rows = lines(app, theme, &mut groups, &mut log_rows);
        let width = rows.iter().map(Line::width).max().unwrap_or(0);
        let view = app.ci.view.as_mut().unwrap();
        if let Some(id) = landmark
            && let Some((_, row)) = log_rows.iter().find(|(key, _)| *key == id)
        {
            view.scroll.top = *row;
        }
        view.group_rows = groups;
        if let Some(id) = view.reveal_output.take()
            && let Some((_, row)) = view.group_rows.iter().find(|(g, _)| *g == id)
        {
            view.scroll.top = *row;
        }
        app.ci_cache = Cache {
            context: app.ci.context.clone(),
            revision: app.ci.revision,
            theme: app.theme_index,
            rows,
            width,
            job: view.job,
            log_rows,
        };
    }
    let rows = &app.ci_cache.rows;
    let view = app.ci.view.as_mut().unwrap();
    view.len = rows.len();
    view.scroll.resize(content_area.height as usize, view.len);
    if view.job.is_some() && view.follow {
        if let Some(output) = view.follow_output
            && let Some((_, last)) =
                app.ci_cache
                    .log_rows
                    .iter()
                    .rev()
                    .find(|(id, _)| match (output, id) {
                        (OutputId::Job, GroupId::Line(_)) => true,
                        (OutputId::Step { number, .. }, GroupId::StepLine(n, _)) => number == *n,
                        _ => false,
                    })
        {
            view.scroll.top = (last + 1).saturating_sub(view.scroll.height);
        } else if app.ci.log.is_some() {
            view.scroll.scroll(isize::MAX, view.len);
        }
    }
    view.horizontal_limit = app
        .ci_cache
        .width
        .saturating_sub(content_area.width.saturating_sub(2) as usize);
    view.horizontal = view.horizontal.min(view.horizontal_limit);
    for (i, line) in rows
        .iter()
        .skip(view.scroll.top)
        .take(content_area.height as usize)
        .enumerate()
    {
        frame.render_widget(
            Paragraph::new(viewport::window(
                line,
                view.horizontal,
                content_area.width as usize,
                Style::default().fg(rgb(theme.muted)),
            ))
            .style(
                Style::default().bg(rgb(
                    if view
                        .group_rows
                        .binary_search_by_key(&(view.scroll.top + i), |(_, row)| *row)
                        .ok()
                        .is_some_and(|n| Some(view.group_rows[n].0) == view.selected_group)
                    {
                        theme.panel
                    } else {
                        theme.bg
                    },
                )),
            ),
            Rect::new(
                content_area.x,
                content_area.y + i as u16,
                content_area.width,
                1,
            ),
        );
    }
    draw_picker(frame, app, area, geometry, theme);
}
fn draw_picker(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    geometry: &mut Geometry,
    theme: &Theme,
) {
    if !app.ci.view.as_ref().is_some_and(|v| v.run_picker.is_some()) {
        return;
    }
    let runs = app.ci_summary().map(|s| s.runs.clone()).unwrap_or_default();
    let loaded = app.ci_summary().is_some_and(|s| s.loaded);
    let head = app
        .ci_context()
        .map(|c| c.head.chars().take(12).collect::<String>())
        .unwrap_or_default();
    let rect = area;
    frame.render_widget(Clear, rect);
    let picker = block(
        format!(" Runs for loaded head {head} · all workflows "),
        true,
        theme,
    )
    .title_bottom(hints(theme, "`↑↓` choose · `Enter` select · `Esc` cancel"));
    let inner = picker.inner(rect);
    frame.render_widget(picker, rect);
    let mut rows = if inner.height > 4 {
        vec![Line::raw(
            "Same commit · all workflows/events, not PR run history.",
        )]
    } else {
        vec![]
    };
    if !loaded {
        rows.push(Line::raw("Loading run list…"));
    }
    if loaded && runs.is_empty() {
        rows.push(Line::raw("No runs in the available current-head results."));
    }
    let state = app.ci.view.as_mut().unwrap().run_picker.as_mut().unwrap();
    state.scroll.resize(
        inner.height.saturating_sub(rows.len() as u16) as usize,
        runs.len(),
    );
    if state.reveal {
        if let Some(i) = runs.iter().position(|r| Some(r.key.id) == state.selected) {
            state.scroll.reveal(i, runs.len());
        }
        state.reveal = false;
    }
    geometry.ci_picker = Rect::new(
        inner.x,
        inner.y + rows.len() as u16,
        inner.width,
        state.scroll.height as u16,
    );
    for run in runs.iter().skip(state.scroll.top).take(state.scroll.height) {
        let mut row = status_line(
            run.status,
            format!(
                "#{} · run {} · {} · {} attempts",
                run.number, run.key.id, run.name, run.key.attempt
            ),
            theme,
        );
        if Some(run.key.id) == state.selected {
            row = row.style(Style::default().bg(rgb(theme.active_panel())));
        }
        rows.push(row);
    }
    frame.render_widget(
        Paragraph::new(rows).style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.bg))),
        inner,
    );
}
pub(super) fn mouse(app: &mut App, geometry: Geometry, mouse: crossterm::event::MouseEvent) {
    use crossterm::event::{MouseButton, MouseEventKind};
    if app.input_suspended {
        return;
    }
    let point = (mouse.column, mouse.row).into();
    if app.ci.view.as_ref().is_some_and(|v| v.run_picker.is_some()) {
        if geometry.ci_picker.contains(point)
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        {
            let top = app
                .ci
                .view
                .as_ref()
                .unwrap()
                .run_picker
                .as_ref()
                .unwrap()
                .scroll
                .top;
            let i = top + (mouse.row - geometry.ci_picker.y) as usize;
            let selected = app
                .ci_summary()
                .and_then(|s| s.runs.get(i))
                .map(|r| r.key.id);
            app.ci
                .view
                .as_mut()
                .unwrap()
                .run_picker
                .as_mut()
                .unwrap()
                .selected = selected;
        }
        return;
    }
    if geometry.ci_tree.contains(point) {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let top = app.ci.view.as_ref().unwrap().tree_scroll.top;
                let i = top + (mouse.row - geometry.ci_tree.y) as usize;
                let detail = app.ci.detail.as_ref();
                if i <= detail.map_or(0, |d| d.jobs.len()) {
                    let job = i
                        .checked_sub(1)
                        .and_then(|i| detail?.jobs.get(i))
                        .map(|j| j.key);
                    app.ci.select_job(job);
                    app.ci.view.as_mut().unwrap().tree_focus = true;
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let len = app.ci.detail.as_ref().map_or(1, |d| d.jobs.len() + 1);
                app.ci.view.as_mut().unwrap().tree_scroll.scroll(
                    if mouse.kind == MouseEventKind::ScrollDown {
                        3
                    } else {
                        -3
                    },
                    len,
                );
            }
            _ => {}
        }
    } else if geometry.ci_content.contains(point) {
        match mouse.kind {
            MouseEventKind::ScrollUp => app.ci.scroll(-3),
            MouseEventKind::ScrollDown => app.ci.scroll(3),
            MouseEventKind::Down(MouseButton::Left) => {
                let view = app.ci.view.as_mut().unwrap();
                view.tree_focus = false;
                let row = view.scroll.top + (mouse.row - geometry.ci_content.y) as usize;
                if let Some((group, _)) = view.group_rows.iter().find(|(_, y)| *y == row) {
                    let group = *group;
                    app.ci.toggle_group(group);
                } else if let Some((id, _)) = app.ci_cache.log_rows.iter().find(|(_, y)| *y == row)
                {
                    view.selected_group = Some(match *id {
                        GroupId::Line(_) => GroupId::Output,
                        GroupId::StepLine(n, _) => GroupId::Step(n),
                        id => id,
                    });
                    view.page_reveal_pending = false;
                    view.follow = false;
                }
            }
            _ => {}
        }
    }
}
