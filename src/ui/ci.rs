use super::*;
use crate::ci::Status;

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
            "STEPS",
            Style::default().add_modifier(Modifier::BOLD),
        ));
        for step in &job.steps {
            lines.push(status_line(
                step.status,
                format!("{}  {}", step.number, step.name),
                theme,
            ));
        }
        lines.push(Line::default());
        lines.push(Line::styled(
            "JOB LOG · downloaded snapshot, not a live console stream",
            Style::default().add_modifier(Modifier::BOLD),
        ));
        if let Some((_, log)) = state.log.as_ref().filter(|(key, _)| *key == job.key) {
            if log.truncated {
                lines.push(Line::styled(
                    "TRUNCATED · 4 MiB input / 30,000 lines / 8,192 characters per line",
                    Style::default().fg(rgb(theme.removed)),
                ));
            }
            if log.lines.is_empty() {
                lines.push(Line::raw("(Empty log)"));
            }
            let output_open = view
                .groups
                .get(&crate::ci::GroupId::Output)
                .copied()
                .unwrap_or(view.groups_default_open);
            group_rows.push((crate::ci::GroupId::Output, lines.len()));
            log_rows.push((crate::ci::GroupId::Output, lines.len()));
            lines.push(Line::styled(
                format!(
                    "{} Job output · {} lines · n/N groups · Space fold · z/Z all",
                    if output_open { "▾" } else { "▸" },
                    log.lines.len()
                ),
                Style::default()
                    .fg(rgb(theme.fg))
                    .add_modifier(Modifier::BOLD),
            ));
            let groups: std::collections::BTreeMap<_, _> =
                log.groups.iter().map(|g| (g.start, g)).collect();
            for i in if output_open {
                log.visible(&view.groups, view.groups_default_open)
            } else {
                Vec::new()
            } {
                log_rows.push((crate::ci::GroupId::Line(i), lines.len()));
                let mut spans = vec![Span::styled(
                    format!("{:>6}  ", i + 1),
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
                    group_rows.push((group.id, lines.len()));
                    let open = view
                        .groups
                        .get(&group.id)
                        .copied()
                        .unwrap_or(view.groups_default_open);
                    spans.push(Span::styled(
                        format!(
                            "{}{} {} · {} lines{}",
                            "  ".repeat(group.depth.min(20)),
                            if open { "▾" } else { "▸" },
                            group.title,
                            group
                                .end
                                .saturating_sub(i + 1 + usize::from(group.complete)),
                            if group.complete { "" } else { " · incomplete" }
                        ),
                        Style::default()
                            .fg(rgb(theme.fg))
                            .add_modifier(Modifier::BOLD),
                    ));
                } else {
                    spans.push(Span::raw(log.lines[i].clone()));
                }
                lines.push(Line::from(spans));
            }
        } else if job.status.active() {
            lines.push(Line::raw(
                "Live status / steps are polled. Console logs wait for job completion.",
            ));
        } else if job.status == Status::Skipped {
            lines.push(Line::raw(
                "Skipped / neutral job · no log download requested.",
            ));
        } else if job.status == Status::Unknown {
            lines.push(Line::raw(
                "Unknown job state · r refreshes metadata before reading logs.",
            ));
        } else {
            lines.push(Line::raw(
                "Loading job log… If unavailable, press r to retry.",
            ));
        }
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
            "Summary uses API metadata; GitHub-uploaded step summaries are not exposed.",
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
            if summary.runs.is_empty() {
                lines.push(Line::raw(
                    "No Actions runs loaded for this head. External checks may still be listed.",
                ));
            }
        } else {
            lines.push(Line::raw("Loading CI…"));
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
            format!(
                " CI · run {} · attempt {} · [ / ] runs · {{ / }} attempts ",
                key.id, key.attempt
            )
        },
    );
    let title = if app.ci.error.is_some() {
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
    let outer = block(title, true, theme);
    let inner = outer.inner(area);
    frame.render_widget(outer, area);
    let columns = Layout::horizontal([
        Constraint::Length(30.min(inner.width / 3).max(16)),
        Constraint::Min(20),
    ])
    .split(inner);
    let tree_focus = app.ci.view.as_ref().unwrap().tree_focus;
    let tree = block(" Jobs ", tree_focus, theme);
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
            " {}{} · {name} ",
            if app
                .ci
                .log
                .as_ref()
                .is_some_and(|(log_key, log)| *log_key == key && log.truncated)
            {
                "TRUNCATED · "
            } else {
                ""
            },
            if view.follow { "FOLLOW" } else { "PAUSED" }
        )
    } else {
        " Summary ".into()
    };
    let content = block(name, !tree_focus, theme);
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
    if view.job.is_some() && view.follow && app.ci.log.is_some() {
        view.scroll.scroll(isize::MAX, view.len);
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
}
pub(super) fn mouse(app: &mut App, geometry: Geometry, mouse: crossterm::event::MouseEvent) {
    use crossterm::event::{MouseButton, MouseEventKind};
    if app.input_suspended {
        return;
    }
    let point = (mouse.column, mouse.row).into();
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
                }
            }
            _ => {}
        }
    }
}
