use super::*;
use crate::ci::Status;
use crate::ci::{GroupId, Log, OutputId, Read};
use crate::document;

#[derive(Default)]
pub(crate) struct Cache {
    context: Option<crate::ci::Context>,
    run: Option<crate::ci::RunKey>,
    revision: u64,
    theme: usize,
    rows: Vec<Line<'static>>,
    width: usize,
    prose_width: usize,
    markdown: bool,
    job: Option<crate::ci::JobKey>,
    pub(crate) log_rows: Vec<(crate::ci::GroupId, usize)>,
    summary_controls: Option<usize>,
    boundaries: std::collections::BTreeMap<(OutputId, bool), usize>,
}
fn top_landmark(rows: &[(GroupId, usize)], top: usize) -> Option<(GroupId, isize)> {
    let i = rows
        .partition_point(|(_, row)| *row <= top)
        .checked_sub(1)?;
    let (id, row) = rows[i];
    // A paused boundary denotes the edge reached, not the moving tail.
    let anchor = if let GroupId::Boundary(output, earlier) = id {
        let matches = |(key, _): &&(GroupId, usize)| match (output, key) {
            (OutputId::Job, GroupId::Line(_)) => true,
            (OutputId::Step { number, .. }, GroupId::StepLine(n, _)) => number == *n,
            _ => false,
        };
        if earlier {
            rows.iter().find(matches)
        } else {
            rows.iter().rev().find(matches)
        }
        .or_else(|| rows.iter().find(|(key, _)| *key == output.group()))
        .copied()
        .unwrap_or((id, row))
    } else {
        (id, row)
    };
    Some((anchor.0, top as isize - anchor.1 as isize))
}

pub(super) fn selection_rows(
    app: &App,
    area: Rect,
    hidden: Option<usize>,
    map: &mut crate::selection::Map,
) {
    let Some(view) = &app.ci.view else { return };
    let mut retained = std::collections::BTreeMap::<(OutputId, usize), std::sync::Arc<str>>::new();
    for (id, row) in &app.ci_cache.log_rows {
        if *row < view.scroll.top || *row >= view.scroll.top + area.height as usize {
            continue;
        }
        if hidden == Some(*row) {
            continue;
        }
        let (output, raw) = match id {
            GroupId::Line(n) => (OutputId::Job, *n),
            GroupId::StepLine(number, n) => {
                let Some(output) = view
                    .output_ranges
                    .iter()
                    .find(|(o, (start, end))| {
                        matches!(o,OutputId::Step{number: m,..} if m == number)
                            && row >= start
                            && row < end
                    })
                    .map(|(o, _)| o)
                else {
                    continue;
                };
                (*output, *n)
            }
            _ => continue,
        };
        let buffer = view.output_pages.get(&output);
        let (log, index) = if let Some(buffer) = buffer {
            let Some(index) = buffer.composed.1.iter().position(|n| *n == raw) else {
                continue;
            };
            (&buffer.composed.0, index)
        } else if let Some((_, log)) = &app.ci.log {
            (log, raw)
        } else {
            continue;
        };
        if index >= log.lines.len() {
            continue;
        }
        let mut prefix = String::from("  ");
        if let Some(Some(elapsed)) = log.elapsed.get(index) {
            prefix.push_str(&crate::ci::elapsed_label(*elapsed));
            prefix.push(' ');
        }
        if let Some(group) = log.groups.iter().find(|g| g.start == index) {
            prefix.push_str(&"  ".repeat(group.depth.min(20)));
            prefix.push_str(" −  ");
        }
        let part = |i: usize| {
            let text = log
                .groups
                .iter()
                .find(|g| g.start == i)
                .map_or_else(|| log.display_line(i), |g| g.title.as_str());
            if log.clipped_line(i) == Some(true) {
                text.strip_suffix(" … [line truncated]").unwrap_or(text)
            } else {
                text
            }
        };
        let raw_id = |i: usize| buffer.map_or(i, |b| b.composed.1[i]);
        let adjacent = |a: usize, b: usize| {
            log.clipped_line(a) == Some(false)
                && buffer.map_or(a.checked_add(1) == Some(b), |p| {
                    p.adjacent_lines(raw_id(a), raw_id(b))
                })
        };
        let mut first = index;
        while first > 0 && log.continuations.contains(&first) && adjacent(first - 1, first) {
            first -= 1;
        }
        let mut last = index + 1;
        while last < log.lines.len()
            && log.continuations.contains(&last)
            && adjacent(last - 1, last)
        {
            last += 1;
        }
        let rect = Rect::new(
            area.x,
            area.y + (*row - view.scroll.top) as u16,
            area.width,
            1,
        );
        let key = (output, raw_id(first));
        let logical = if let Some(text) = retained.get(&key) {
            text.clone()
        } else {
            let len = (first..last).map(|i| part(i).len()).sum();
            if !map.room(len, rect) {
                continue;
            }
            let text: std::sync::Arc<str> = (first..last).map(part).collect::<String>().into();
            retained.insert(key, text.clone());
            text
        };
        let start = (first..index).map(|i| part(i).len()).sum::<usize>();
        let fragment = start..start + part(index).len();
        if map.line(
            crate::selection::Owner::Log(output),
            raw_id(first),
            logical,
            fragment,
            &prefix,
            rect,
            view.horizontal,
            false,
            true,
        ) {
            let mut next = last;
            while next < log.lines.len()
                && log.group_ends.contains(&next)
                && adjacent(next - 1, next)
            {
                next += 1;
            }
            map.next_line(
                (next < log.lines.len() && adjacent(next - 1, next)).then(|| raw_id(next)),
            );
        }
    }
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
fn log_style(style: crate::ansi::Style, theme: &Theme) -> Style {
    use crate::ansi::Color;
    // ANSI's first sixteen colors are palette entries, not literal RGB. Use
    // readable light/dark inks; explicit indexed/RGB colors remain unchanged.
    let palette = if theme.appearance == "light" {
        [
            [36, 41, 47],
            [164, 14, 38],
            [17, 99, 41],
            [99, 57, 0],
            [9, 105, 218],
            [130, 80, 223],
            [27, 124, 131],
            [110, 119, 129],
            [87, 96, 106],
            [207, 34, 46],
            [26, 127, 55],
            [125, 78, 0],
            [5, 80, 174],
            [102, 57, 186],
            [15, 99, 111],
            [66, 74, 83],
        ]
    } else {
        [
            [110, 118, 129],
            [255, 123, 114],
            [63, 185, 80],
            [210, 153, 34],
            [88, 166, 255],
            [188, 140, 255],
            [57, 197, 207],
            [177, 186, 196],
            [139, 148, 158],
            [255, 161, 152],
            [86, 211, 100],
            [227, 179, 65],
            [121, 192, 255],
            [210, 168, 255],
            [86, 212, 221],
            [240, 246, 252],
        ]
    };
    let color = |c| match c {
        Color::Indexed(n @ 0..=15) => rgb(palette[n as usize]),
        Color::Indexed(n) => ratatui::style::Color::Indexed(n),
        Color::Rgb(r, g, b) => ratatui::style::Color::Rgb(r, g, b),
    };
    let mut out = Style::default();
    if let Some(c) = style.fg {
        out = out.fg(color(c));
    }
    if let Some(c) = style.bg {
        out = out.bg(color(c));
    }
    for (enabled, modifier) in [
        (style.bold, Modifier::BOLD),
        (style.dim, Modifier::DIM),
        (style.italic, Modifier::ITALIC),
        (style.underline, Modifier::UNDERLINED),
        (style.strike, Modifier::CROSSED_OUT),
    ] {
        if enabled {
            out = out.add_modifier(modifier);
        }
    }
    out
}
fn log_spans(log: &Log, index: usize, text: &str, theme: &Theme) -> Vec<Span<'static>> {
    let offset = log.lines[index].find(text).unwrap_or(0);
    let styles = crate::ansi::slice(&log.styles[index], offset, offset + text.len());
    let mut spans = Vec::new();
    let mut at = 0;
    for run in styles {
        if run.start > at {
            spans.push(Span::raw(text[at..run.start].to_owned()));
        }
        spans.push(Span::styled(
            text[run.start..run.end].to_owned(),
            log_style(run.style, theme),
        ));
        at = run.end;
    }
    if at < text.len() {
        spans.push(Span::raw(text[at..].to_owned()));
    }
    spans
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
        Span::raw(if open {
            " · click to fold"
        } else {
            " · Click to load"
        }),
    ]));
    if !open {
        return;
    }
    let pending_request = app
        .ci
        .pending
        .as_ref()
        .map(|r| r.read)
        .or(app.ci.next)
        .and_then(|r| {
            if let Read::Output(p) = r
                && p.output == output
                && Some(p.job) == view.job
            {
                Some(p)
            } else {
                None
            }
        });
    let pending = pending_request.is_some();
    let buffer = view.output_pages.get(&output);
    let earlier_pending =
        pending_request.is_some_and(|p| buffer.is_some_and(|b| p.start < b.first().start));
    let loading = "Loading output…";
    let legacy = (output == OutputId::Job)
        .then_some(app.ci.log.as_ref())
        .flatten();
    let composed = buffer.map(|b| &b.composed);
    let log = composed
        .as_ref()
        .map(|(l, _)| l)
        .or_else(|| legacy.map(|(_, l)| l));
    let Some(log) = log else {
        if let Some(cold) = view.output_cold.get(&output) {
            lines.push(Line::raw(if let Some(error) = &cold.error {
                format!("  {error}")
            } else if cold.restoring {
                "  Loading retained output…".into()
            } else {
                "  Output loads as you scroll".into()
            }));
        } else if let Some(error) = view.output_errors.get(&output) {
            lines.push(Line::styled(
                format!("  Unavailable: {error}"),
                Style::default().fg(rgb(theme.removed)),
            ));
            lines.push(Line::raw(
                if view.retry_output().is_some_and(|(o, _)| o == output) {
                    "  Retry this step from its controls below."
                } else {
                    "  Select this step to retry."
                },
            ));
        } else if pending {
            lines.push(Line::raw(format!("  {loading}")));
        } else {
            lines.push(Line::raw(if status.active() {
                "  Status is polled; console output waits for job completion."
            } else if status == Status::Skipped {
                "  Skipped / neutral step · no output requested."
            } else {
                "  Waiting to load output…"
            }));
        }
        log_rows.push((
            GroupId::Boundary(output, false),
            lines.len().saturating_sub(1),
        ));
        return;
    };
    if buffer.is_some_and(|b| b.first().source == crate::ci::OutputSource::Reconstructed) {
        lines.push(Line::styled(
            "  Reconstructed from job log · inferred step boundaries",
            Style::default().fg(rgb(theme.muted)),
        ));
    }
    if buffer.is_some_and(|b| b.previous().is_some()) {
        log_rows.push((GroupId::Boundary(output, true), lines.len()));
        if let Some(error) = view.output_errors.get(&output)
            && buffer.and_then(|b| b.previous()) == view.output_failed.get(&output).copied()
        {
            lines.push(Line::styled(
                format!("  Earlier output unavailable: {error}"),
                Style::default().fg(rgb(theme.removed)),
            ));
            lines.push(Line::raw(
                "  Retained output below · select this step to retry.",
            ));
        } else {
            lines.push(Line::raw(if earlier_pending {
                format!("  {loading}")
            } else {
                "  ↑ Earlier output loads as you scroll".into()
            }));
        }
    }
    if log.truncated {
        lines.push(Line::raw("  Some oversized lines were shortened."));
    }
    if log.lines.is_empty() {
        lines.push(Line::raw("  (No visible log text)"));
    }
    let line_id = |i: usize| composed.as_ref().map_or(i, |(_, ids)| ids[i]);
    let overrides = log
        .groups
        .iter()
        .filter_map(|g| {
            view.groups
                .get(&output.line(line_id(g.start)))
                .map(|open| (g.id, *open))
        })
        .collect();
    let groups: std::collections::BTreeMap<_, _> =
        log.groups.iter().map(|g| (g.start, g)).collect();
    for i in log.visible(&overrides, view.groups_default_open) {
        let id = output.line(line_id(i));
        log_rows.push((id, lines.len()));
        let mut spans = vec![Span::raw("  ")];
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
            spans.push(Span::raw(" "));
            spans.extend(
                log_spans(log, i, &group.title, theme)
                    .into_iter()
                    .map(|s| s.patch_style(Style::default().add_modifier(Modifier::BOLD))),
            );
            if !group.complete {
                spans.push(Span::raw(" · open group"));
            }
            if buffer.is_some_and(|b| line_id(i) < b.first().start as usize) {
                spans.push(Span::raw(if open {
                    if buffer.and_then(|b| b.seek).is_some_and(|(start, seek)| {
                        seek == id && pending_request.is_some_and(|p| p.start == start)
                    }) {
                        " · loading earlier body…"
                    } else {
                        " · earlier body omitted"
                    }
                } else {
                    " · expand for earlier body"
                }));
            }
        } else {
            spans.extend(log_spans(log, i, log.display_line(i), theme));
        }
        lines.push(Line::from(spans));
    }
    // Boundary state belongs after the retained content, where it can actually
    // be seen while reading forward. Buffer exhaustion is not EOF.
    if let Some(error) = view.output_errors.get(&output) {
        lines.push(Line::styled(
            format!("  Read stopped: {error}"),
            Style::default().fg(rgb(theme.removed)),
        ));
        lines.push(Line::raw(
            "  Retained output is unchanged · select this step to retry.",
        ));
    } else if let Some(buffer) = buffer {
        lines.push(Line::raw(
            if let Some(reason) = &buffer.stopped {
                reason.as_str()
            } else if buffer.next().is_none() {
                "  End of log"
            } else if buffer.prefetched.is_some() {
                "  ↓ More output ready"
            } else if pending && !earlier_pending {
                loading
            } else {
                "  ↓ More output loads as you scroll"
            }
            .to_string(),
        ));
    }
    log_rows.push((
        GroupId::Boundary(output, false),
        lines.len().saturating_sub(1),
    ));
}
fn lines(
    app: &App,
    theme: &Theme,
    prose_width: usize,
    group_rows: &mut Vec<(crate::ci::GroupId, usize)>,
    log_rows: &mut Vec<(crate::ci::GroupId, usize)>,
    summary_controls: &mut Option<usize>,
) -> Vec<Line<'static>> {
    let state = &app.ci;
    let view = state.view.as_ref().unwrap();
    let mut lines = Vec::new();
    if let Some(notice) = &view.output_notice {
        lines.push(Line::raw(notice.clone()));
    }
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
        if let Some(key) = app.ci_report_key() {
            lines.push(Line::styled(
                format!("CHECK REPORT · check {}", key.check),
                Style::default().add_modifier(Modifier::BOLD),
            ));
            let slot = state.reports.get(&key);
            if let Some(report) = slot.and_then(|s| s.value.as_ref()) {
                if report.title.is_empty() && report.summary.is_empty() && report.text.is_empty() {
                    lines.push(Line::raw(
                        "No Checks output returned. Runtime step summaries are a separate source.",
                    ));
                } else {
                    for body in [&report.title, &report.summary, &report.text]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                    {
                        lines.extend(document::prose_lines(
                            body,
                            prose_width,
                            app.prefs.markdown,
                            theme,
                        ));
                    }
                    if report.truncated {
                        lines.push(Line::raw(
                            "Check report truncated (16,384 characters per field).",
                        ));
                    }
                }
            } else if slot.and_then(|s| s.error.as_ref()).is_none() {
                lines.push(Line::raw("Loading exact job check report…"));
            }
            if let Some(error) = slot.and_then(|s| s.error.as_ref()) {
                lines.push(Line::raw(format!(
                    "Check report unavailable: {error} · r retry"
                )));
            }
            if slot.and_then(|s| s.value.as_ref()).is_some()
                && (slot.is_some_and(|s| s.stale)
                    || state
                        .pending
                        .as_ref()
                        .is_some_and(|r| r.read == Read::Report(key)))
            {
                lines.push(Line::raw("Refreshing check report…"));
            }
            lines.push(Line::default());
        }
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
        if let Some(summary) = app.ci_summary() {
            for warning in &summary.warnings {
                lines.push(Line::raw(format!("CURRENT HEAD NOTICE: {warning}")));
            }
            for check in summary
                .checks
                .iter()
                .filter(|c| matches!(c.id,crate::ci::CheckId::Check(id) if detail.jobs.iter().any(|j|j.check_id==Some(id))) && !c.output.is_empty())
            {
                lines.push(Line::default());
                lines.push(Line::styled(
                    format!("CHECK OUTPUT · {}", check.name),
                    Style::default().add_modifier(Modifier::BOLD),
                ));
                lines.extend(document::prose_lines(&check.output,prose_width,app.prefs.markdown,theme));
            }
        }
        // Append after existing Checks text: late web content must not move it.
        let summaries = super::web_summary::lines(app, theme, prose_width);
        if !summaries.is_empty() {
            *summary_controls = Some(lines.len() + 1);
            lines.extend(summaries);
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
        lines.extend(document::prose_lines(
            &check.output,
            prose_width,
            app.prefs.markdown,
            theme,
        ));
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
    app.ci_sync_tree();
    let controls_available = pointer::input_owner(app) == pointer::InputOwner::Ci;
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
        || app.ci.view.as_ref().is_some_and(|v| {
            v.output_pages
                .values()
                .any(|b| b.pages.iter().any(|p| p.log.truncated))
        });
    let mut title = Line::raw(if truncated {
        format!(" TRUNCATED · {title}")
    } else {
        title
    });
    let view = app.ci.view.as_ref().unwrap();
    let (previous, next) = view.run.map_or((false, false), |run| {
        let latest = app
            .ci_summary()
            .filter(|s| s.loaded)
            .and_then(|s| s.runs.iter().find(|r| r.key.id == run.id));
        (
            run.attempt > 1,
            latest.is_some_and(|r| run.attempt < r.key.attempt),
        )
    });
    for (enabled, text) in [
        (previous, " · `{` previous attempt"),
        (next, " · `}` next attempt"),
        (!view.tree_focus, " · `w` runs"),
    ] {
        if controls_available && enabled {
            title.spans.extend(hints(theme, text).spans);
        }
    }
    let outer = block(title.clone(), true, theme);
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
            " Runs / jobs · loading… "
        } else {
            " Runs / jobs "
        },
        tree_focus,
        theme,
    );
    let tree_area = tree.inner(columns[0]);
    frame.render_widget(tree, columns[0]);
    geometry.ci_tree = tree_area;
    let summary_target = app.web_summary_display_target();
    let selected = app.ci.tree.selected;
    let rows = &app.ci.tree.rows;
    let view = app.ci.view.as_mut().unwrap();
    view.tree_scroll
        .resize(tree_area.height as usize, rows.len());
    geometry.ci_revision = app.ci.revision;
    geometry.ci_tree_start = view.tree_scroll.top;
    for (i, item) in rows
        .iter()
        .enumerate()
        .skip(view.tree_scroll.top)
        .take(tree_area.height as usize)
    {
        let y = tree_area.y + (i - view.tree_scroll.top) as u16;
        let hovered = controls_available
            && item.target.is_some()
            && app
                .pointer
                .is_some_and(|(x, py)| py == y && x >= tree_area.x && x < tree_area.right());
        let background = if item.target == Some(selected) || hovered {
            theme.active_panel()
        } else {
            theme.bg
        };
        let mut line = Line::raw(format!(
            "{}{} ",
            "  ".repeat(item.depth),
            item.open.map_or(" ", |open| if open { "−" } else { "+" })
        ));
        if let Some(status) = item.status {
            line.spans.push(Span::styled(
                format!("{} ", status.label().split(' ').next().unwrap_or("?")),
                Style::default().fg(status_color(status, theme, background)),
            ));
        }
        line.spans.push(Span::raw(item.label.clone()));
        let style = Style::default().fg(rgb(theme.fg)).bg(rgb(background));
        frame.render_widget(
            Paragraph::new(viewport::window(&line, 0, tree_area.width as usize, style))
                .style(style),
            Rect::new(tree_area.x, y, tree_area.width, 1),
        );
    }
    let name = if let Some(key) = view.job {
        let name = app
            .ci
            .detail
            .as_ref()
            .and_then(|d| d.jobs.iter().find(|j| j.key == key))
            .map_or("Job", |j| j.name.as_str());
        format!(
            " {} · {name} ",
            if view.follow { "FOLLOW" } else { "PAUSED" }
        )
    } else {
        " Summary ".into()
    };
    let mut content_title = Line::raw(name.clone());
    if controls_available && view.job.is_some() && app.web_summary.grant.is_some() {
        let pending = app
            .web_summary
            .pending
            .as_ref()
            .is_some_and(|r| summary_target.as_ref() == Some(&r.target));
        let mut controls = hints(
            theme,
            if pending {
                " · `Ctrl+g` cancel · `S` access · "
            } else {
                " · `S` access · "
            },
        );
        content_title = Line::raw(format!(
            " {}",
            if view.follow { "FOLLOW" } else { "PAUSED" }
        ));
        content_title.spans.append(&mut controls.spans);
        content_title.spans.push(Span::raw(
            name.split_once('·').map_or("", |(_, job)| job).to_owned(),
        ));
    }
    if controls_available && view.run.is_some() && view.job.is_none() {
        let target = summary_target;
        let pending = app
            .web_summary
            .pending
            .as_ref()
            .is_some_and(|r| Some(&r.target) == target.as_ref());
        let failed = app.web_summary.error.as_ref().is_some_and(|(t, _)| {
            target
                .as_ref()
                .is_some_and(|current| t.matches_snapshot(current))
        });
        content_title = if pending {
            Line::raw(" Reading… ")
        } else if failed {
            hints(theme, " `s` retry summary ")
        } else {
            hints(theme, " `s` Summary ")
        };
        if pending {
            content_title
                .spans
                .extend(hints(theme, " · `Ctrl+g` cancel ").spans);
        } else {
            content_title
                .spans
                .extend(hints(theme, " · `S` cookie access ").spans);
        }
    }
    let content = block(content_title.clone(), !tree_focus, theme);
    let content_area = content.inner(columns[1]);
    frame.render_widget(content, columns[1]);
    if controls_available {
        pointer::shortcuts(
            frame,
            app,
            geometry,
            &content_title,
            Rect::new(
                columns[1].x + 1,
                columns[1].y,
                columns[1].width.saturating_sub(2),
                1,
            ),
            0,
            None,
        );
    }
    geometry.ci_content = content_area;
    if app.ci_cache.context != app.ci.context
        || app.ci_cache.revision != app.ci.revision
        || app.ci_cache.theme != app.theme_index
        || app.ci_cache.prose_width != content_area.width as usize
        || app.ci_cache.markdown != app.prefs.markdown
        || app.ci_cache.rows.is_empty()
    {
        let view = app.ci.view.as_ref().unwrap();
        // Run summaries have no log coordinates. Anchor a surviving rendered
        // line (including its duplicate occurrence) when refreshed Markdown
        // inserts/removes rows above the reader. Do not transfer across runs.
        let prose_anchor = if view.job.is_none()
            && app.ci_cache.job.is_none()
            && app.ci_cache.run == view.run
            && app.ci_cache.context == app.ci.context
            && view.scroll.top > 0
        {
            app.ci_cache
                .rows
                .iter()
                .skip(view.scroll.top)
                .take(4)
                .enumerate()
                .find(|(_, line)| !line.to_string().trim().is_empty())
                .map(|(offset, line)| {
                    let text = line.to_string();
                    let occurrence = app
                        .ci_cache
                        .rows
                        .iter()
                        .take(view.scroll.top + offset)
                        .filter(|l| l.to_string() == text)
                        .count();
                    (text, occurrence, offset)
                })
        } else {
            None
        };
        let saved_anchor = view
            .restore_anchor
            .filter(|(epoch, _)| *epoch == view.reading_epoch)
            .map(|(_, anchor)| anchor);
        let landmark = if saved_anchor.is_some() {
            saved_anchor
        } else if !view.follow
            && app.ci_cache.context == app.ci.context
            && app.ci_cache.job == view.job
        {
            top_landmark(&app.ci_cache.log_rows, view.scroll.top)
        } else {
            view.top_landmark.filter(|_| !view.follow)
        };
        let mut groups = Vec::new();
        let mut log_rows = Vec::new();
        let mut summary_controls = None;
        let rows = lines(
            app,
            theme,
            content_area.width as usize,
            &mut groups,
            &mut log_rows,
            &mut summary_controls,
        );
        let width = rows.iter().map(Line::width).max().unwrap_or(0);
        let view = app.ci.view.as_mut().unwrap();
        if let Some((text, occurrence, offset)) = prose_anchor
            && let Some((row, _)) = rows
                .iter()
                .enumerate()
                .filter(|(_, line)| line.to_string() == text)
                .nth(occurrence)
        {
            view.scroll.top = row.saturating_sub(offset);
        }
        view.restore_anchor = None;
        view.output_ranges.clear();
        let outputs = log_rows
            .iter()
            .filter_map(|(id, _)| {
                if let GroupId::Boundary(output, _) = id {
                    Some(*output)
                } else {
                    None
                }
            })
            .collect::<std::collections::BTreeSet<_>>();
        let steps: std::collections::BTreeMap<_, _> = outputs
            .iter()
            .filter_map(|o| {
                if let OutputId::Step { number, .. } = o {
                    Some((*number, *o))
                } else {
                    None
                }
            })
            .collect();
        for (id, row) in &log_rows {
            let output = match id {
                GroupId::Line(_) => Some(OutputId::Job),
                GroupId::StepLine(number, _) => steps.get(number).copied(),
                GroupId::Boundary(o, _) => Some(*o),
                _ => None,
            };
            if let Some(output) = output {
                view.output_ranges
                    .entry(output)
                    .and_modify(|r| r.1 = *row + 1)
                    .or_insert((*row, *row + 1));
            }
        }
        if let Some((id, offset)) = landmark
            && let Some((_, row)) = log_rows.iter().find(|(key, _)| *key == id)
        {
            view.scroll.top = row.saturating_add_signed(offset);
        }
        view.group_rows = groups;
        if let Some(id) = view.reveal_output.take()
            && let Some((_, row)) = view.group_rows.iter().find(|(g, _)| *g == id)
        {
            view.scroll.top = *row;
        }
        app.ci_cache = Cache {
            context: app.ci.context.clone(),
            run: view.run,
            revision: app.ci.revision,
            theme: app.theme_index,
            rows,
            width,
            prose_width: content_area.width as usize,
            markdown: app.prefs.markdown,
            job: view.job,
            boundaries: log_rows
                .iter()
                .filter_map(|(id, row)| {
                    if let GroupId::Boundary(o, earlier) = id {
                        Some(((*o, *earlier), *row))
                    } else {
                        None
                    }
                })
                .collect(),
            log_rows,
            summary_controls,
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
                        (o, GroupId::Boundary(b, false)) => o == *b,
                        _ => false,
                    })
        {
            view.scroll.top = (last + 1).saturating_sub(view.scroll.height);
        } else if app.ci.log.is_some() {
            view.scroll.scroll(isize::MAX, view.len);
        }
    }
    let width_limit = app
        .ci_cache
        .width
        .saturating_sub(content_area.width.saturating_sub(2) as usize);
    view.horizontal_limit = if view.output_cold.is_empty() {
        width_limit
    } else {
        width_limit.max(view.horizontal_limit)
    };
    view.horizontal = view.horizontal.min(view.horizontal_limit);
    view.visible_lines = app
        .ci_cache
        .log_rows
        .iter()
        .filter(|(_, row)| view.scroll.contains(*row))
        .map(|(id, _)| *id)
        .collect();
    view.top_landmark =
        top_landmark(&app.ci_cache.log_rows, view.scroll.top).filter(|_| !view.follow);
    view.geometry_revision = app.ci.revision;
    geometry.ci_content_start = view.scroll.top;
    let live = app.ci.pending.as_ref().and_then(|request| {
        let Read::Output(p) = request.read else {
            return None;
        };
        if Some(p.job) != view.job
            || !view
                .groups
                .get(&p.output.group())
                .copied()
                .unwrap_or(view.groups_default_open)
        {
            return None;
        }
        let progress = app
            .ci
            .progress
            .as_ref()
            .filter(|(owner, _)| owner == request)
            .map_or_default(|(_, progress)| *progress);
        let buffer = view.output_pages.get(&p.output);
        let earlier = buffer.is_some_and(|b| p.start < b.first().start);
        if let Some(row) = app.ci_cache.boundaries.get(&(p.output, earlier))
            && view.scroll.contains(*row)
        {
            return Some((*row, progress, false));
        }
        // If the explicit-open header is at the bottom edge, keep progress there
        // rather than scrolling the user's viewport just to reveal a placeholder.
        let anchor = buffer
            .and_then(|b| b.seek.map(|(_, id)| id))
            .unwrap_or(p.output.group());
        view.group_rows
            .iter()
            .find(|(id, row)| *id == anchor && view.scroll.contains(*row))
            .map(|(_, row)| (*row, progress, true))
    });
    for (i, line) in rows
        .iter()
        .skip(view.scroll.top)
        .take(content_area.height as usize)
        .enumerate()
    {
        // Progress is paint-only: no projection rebuild, changed source geometry,
        // or horizontal scrolling of the status alongside a long log line.
        let status =
            live.filter(|(row, _, _)| *row == view.scroll.top + i)
                .map(|(_, p, header)| {
                    let text = p.label();
                    let text = if !header && text.len() <= content_area.width as usize {
                        text
                    } else {
                        p.compact()
                    };
                    let mut status = if header {
                        viewport::window(
                            line,
                            0,
                            (content_area.width as usize).saturating_sub(text.len() + 1),
                            Style::default().fg(rgb(theme.muted)),
                        )
                    } else {
                        Line::default()
                    };
                    if header {
                        status.spans.push(Span::raw(" "));
                    }
                    status.spans.push(Span::raw(text));
                    status
                });
        if status.is_some() {
            geometry.ci_progress_row = Some(view.scroll.top + i);
        }
        frame.render_widget(
            Paragraph::new(viewport::window(
                status.as_ref().unwrap_or(line),
                if status.is_some() { 0 } else { view.horizontal },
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
    if controls_available
        && let Some(row) = app.ci_cache.summary_controls
        && let Some(view) = &app.ci.view
        && view.scroll.contains(row)
    {
        let rect = Rect::new(
            content_area.x,
            content_area.y + (row - view.scroll.top) as u16,
            content_area.width,
            1,
        );
        let visible = viewport::window(
            &app.ci_cache.rows[row],
            view.horizontal,
            rect.width as usize,
            Style::default(),
        );
        pointer::shortcuts(frame, app, geometry, &visible, rect, 0, None);
    }
    if controls_available
        && let Some((x, y)) = app.pointer
        && content_area.contains((x, y).into())
    {
        let row = app.ci.view.as_ref().unwrap().scroll.top + (y - content_area.y) as usize;
        if app
            .ci
            .view
            .as_ref()
            .unwrap()
            .group_rows
            .iter()
            .any(|(_, r)| *r == row)
        {
            pointer::highlight(
                frame,
                app,
                Rect::new(content_area.x, y, content_area.width, 1),
                true,
            );
        }
    }
    // Snapshot after projection/follow/reveal have finalized the painted state.
    // Register only authored chrome, never Markdown or arbitrary log text.
    geometry.ci_owner = controls_available.then(|| pointer::ci_owner(app)).flatten();
    if controls_available {
        pointer::shortcuts(
            frame,
            app,
            geometry,
            &title,
            Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), 1),
            0,
            None,
        );
        let view = app.ci.view.as_ref().unwrap();
        if view.job.is_some() && !view.tree_focus {
            let mut actions = Vec::new();
            let selected = view
                .group_rows
                .iter()
                .position(|(id, _)| Some(*id) == view.selected_group);
            if selected.is_some() {
                if view.retry_output().is_some() || app.ci.reading_cache_retry_available() {
                    actions.push("`r` retry");
                }
                actions.push("`Space` toggle");
            }
            if selected.is_some_and(|i| i > 0) {
                actions.push("`N` previous");
            }
            if !view.group_rows.is_empty() && selected.is_none_or(|i| i + 1 < view.group_rows.len())
            {
                actions.push("`n` next");
            }
            let mut footer = Line::default();
            for (i, text) in actions.into_iter().enumerate() {
                if i > 0 {
                    footer.spans.push(Span::raw(" · "));
                }
                footer.spans.extend(hints(theme, text).spans);
            }
            let rect = Rect::new(
                columns[1].x + 1,
                columns[1].bottom() - 1,
                columns[1].width.saturating_sub(2),
                1,
            );
            frame.render_widget(Paragraph::new(footer.clone()), rect);
            pointer::shortcuts(frame, app, geometry, &footer, rect, 0, None);
        }
    }
}
pub(super) fn mouse(app: &mut App, geometry: Geometry, mouse: crossterm::event::MouseEvent) {
    use crossterm::event::{MouseButton, MouseEventKind};
    if app.input_suspended
        || geometry.ci_revision != app.ci.revision
        || geometry.ci_owner != pointer::ci_owner(app)
    {
        return;
    }
    let point = (mouse.column, mouse.row).into();
    if geometry.ci_tree.contains(point) {
        if geometry.ci_tree_start != app.ci.view.as_ref().unwrap().tree_scroll.top {
            return;
        }
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let top = app.ci.view.as_ref().unwrap().tree_scroll.top;
                let i = top + (mouse.row - geometry.ci_tree.y) as usize;
                if let Some(row) = app.ci.tree.rows.get(i)
                    && let Some(target) = row.target
                {
                    let toggle = row.open.is_some()
                        && mouse.column == geometry.ci_tree.x + 2 * row.depth as u16;
                    if toggle {
                        app.ci_tree_toggle(target);
                    } else {
                        app.ci_tree_activate(target);
                    }
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let len = app.ci.tree.rows.len();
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
                if geometry.ci_content_start != view.scroll.top {
                    return;
                }
                view.tree_focus = false;
                view.reading_input();
                view.read_direction = 0;
                view.follow = false;
                view.requested_reveal = None;
                let row = view.scroll.top + (mouse.row - geometry.ci_content.y) as usize;
                if let Some((group, _)) = view.group_rows.iter().find(|(_, y)| *y == row) {
                    let group = *group;
                    app.ci.toggle_group(group);
                } else if let Some((id, _)) = app.ci_cache.log_rows.iter().find(|(_, y)| *y == row)
                {
                    view.selected_group = Some(match *id {
                        GroupId::Line(_) => GroupId::Output,
                        GroupId::StepLine(n, _) => GroupId::Step(n),
                        GroupId::Boundary(output, _) => output.group(),
                        id => id,
                    });
                    view.cache_demand = view
                        .output_cold
                        .keys()
                        .find(|o| view.selected_group.is_some_and(|g| o.owns(g)))
                        .copied();
                    view.requested_reveal = None;
                    view.follow = false;
                }
            }
            _ => {}
        }
    }
}
