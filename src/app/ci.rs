use super::*;
use crate::ci::{CheckId, Context as CiContext, Read, Reply, Request, Summary, View};
use std::time::{Duration, Instant};
#[path = "web_summary.rs"]
mod web_summary;

impl App {
    fn ci_clear_error(&mut self, read: Read) {
        if self
            .ci
            .error
            .as_ref()
            .is_some_and(|(owner, _)| *owner == read)
        {
            self.ci.error = None;
        }
    }
    pub fn ci_context(&self) -> Option<CiContext> {
        if let Some(entry) = &self.ci_standalone {
            return Some(CiContext {
                origin: crate::ci::Origin::Actions {
                    run: entry.run.key.id,
                },
                head: entry.run.head.clone(),
                generation: self.generation,
            });
        }
        let pr = self.pr.as_ref().filter(|_| self.page == Page::Review)?;
        Some(CiContext {
            origin: crate::ci::Origin::PullRequest {
                number: pr.summary.number,
                base: pr.base_sha.clone(),
            },
            head: pr.summary.head_sha.clone(),
            generation: self.generation,
        })
    }
    pub fn ci_summary(&self) -> Option<&Summary> {
        self.ci_standalone
            .as_ref()
            .map(|s| &s.summary)
            .or_else(|| self.pr.as_ref()?.ci.as_ref())
    }
    pub(crate) fn ci_report_key(&self) -> Option<crate::ci::ReportKey> {
        let job = self.ci.view.as_ref()?.job?;
        let detail = self.ci.detail.as_ref().filter(|d| d.run.key == job.run)?;
        let check = detail.jobs.iter().find(|j| j.key == job)?.check_id?;
        Some(crate::ci::ReportKey {
            job,
            check,
            suite: detail.run.suite,
        })
    }
    pub fn open_ci_entry(&mut self, run: crate::ci::Run, job: Option<crate::ci::JobKey>) {
        self.local.enabled = false;
        self.ci_standalone = Some(crate::ci::Standalone {
            summary: Summary {
                runs: vec![run.clone()],
                ..Default::default()
            },
            run: run.clone(),
        });
        self.ci.context = self.ci_context();
        self.ci.select_run(run.key);
        // Kept until exact attempt jobs confirm membership, not a numeric cursor.
        self.ci.view.as_mut().unwrap().requested_job = job;
        self.ci.pending = None;
        self.ci.next = Some(Read::Detail(run.key));
        self.status = "Actions · read-only · exact run/attempt".into();
    }
    pub fn open_ci(&mut self, check: Option<CheckId>) -> Result<()> {
        ensure!(
            !self.unsaved && !self.conversation.unsaved,
            "Save/export unsaved text before opening CI"
        );
        let pr = self.pr.as_ref().context("Open a PR first")?;
        let summary = pr.ci.as_ref();
        let selected = check.and_then(|id| summary?.checks.iter().find(|c| c.id == id));
        let run = if check.is_some() {
            selected.and_then(|c| c.run)
        } else {
            summary.and_then(|s| s.runs.first()).map(|r| r.key)
        };
        let context = self.ci_context();
        if self.ci.context != context {
            if self
                .ci
                .context
                .as_ref()
                .zip(context.as_ref())
                .is_some_and(|(a, b)| a.origin == b.origin && a.head == b.head)
            {
                self.ci.context = context;
                self.ci.pending = None;
                self.ci.next = Some(Read::Summary);
                self.ci.revision += 1;
            } else {
                self.ci = crate::ci::State {
                    context,
                    ..Default::default()
                };
            }
        }
        if self.ci.view.is_none() {
            self.ci.view = self.ci.parked.take();
        }
        if check.is_none() && self.ci.view.is_some() {
            return Ok(());
        }
        if let Some(run) = run {
            self.ci.select_run(run);
            self.ci.view.as_mut().unwrap().check = check;
            if let Some(CheckId::Check(id)) = check
                && let Some(job) = self
                    .ci
                    .detail
                    .as_ref()
                    .and_then(|d| d.jobs.iter().find(|j| j.check_id == Some(id)))
                    .map(|j| j.key)
            {
                self.ci.select_job(Some(job));
                self.ci.view.as_mut().unwrap().check = None;
            }
        } else {
            self.ci.revision += 1;
            let summary_pending = self
                .ci
                .pending
                .as_ref()
                .is_some_and(|r| r.read == Read::Summary);
            if !summary_pending {
                self.ci.pending = None;
            }
            self.ci.detail = None;
            self.ci.log = None;
            self.ci.error = None;
            self.ci.view = Some(View {
                check,
                select_first_run: check.is_none(),
                tree_focus: true,
                follow: true,
                ..Default::default()
            });
            self.ci.next = if summary_pending {
                None
            } else {
                Some(Read::Summary)
            };
        }
        Ok(())
    }
    /// Replace only the bounded CI section. Source rows and syntax are moved,
    /// never reparsed/reprojected on a status poll.
    fn install_ci_summary(&mut self, summary: Summary) {
        if let Some(entry) = &mut self.ci_standalone {
            entry.summary = summary;
            return;
        }
        let Some(pr) = &mut self.pr else { return };
        if pr.ci.as_ref() == Some(&summary) {
            return;
        }
        pr.ci = Some(summary.clone());
        let sidebar_top =
            sidebar::entry_at_row(&self.sidebar_entries, self.sidebar_view.top).map(|i| {
                (
                    self.sidebar_entries[i].target.clone(),
                    self.sidebar_view.top - sidebar::row_range(&self.sidebar_entries, i).start,
                )
            });
        if let Some(end) = self
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Section(document::Section::Changes)))
        {
            let start = self
                .rows
                .iter()
                .position(|r| r.band == Some(document::Band::Section(document::Section::Ci)))
                .unwrap_or(end);
            let replacement =
                document::ci_rows(&summary, self.content_width.clamp(1, 88), self.theme());
            let delta = replacement.len() as isize - (end - start) as isize;
            let shift = |row: usize| {
                if row >= end {
                    row.saturating_add_signed(delta)
                } else if row >= start {
                    start
                } else {
                    row
                }
            };
            self.cursor = shift(self.cursor);
            self.content_view.top = shift(self.content_view.top);
            self.rows.splice(start..end, replacement);
            self.projection_generation += 1;
            let (source, band) = crate::projection::widths(&self.rows, self.prefs.layout);
            self.row_width = source;
            self.full_row_width = band;
            self.content_view
                .resize(self.content_view.height, self.rows.len());
            self.locate_editor();
        } else {
            self.rebuild_rows();
        }
        self.rebuild_sidebar();
        if let Some((target, offset)) = sidebar_top {
            let index = self
                .sidebar_entries
                .iter()
                .position(|e| e.target == target)
                .or_else(|| {
                    matches!(target, sidebar::Target::Ci(_))
                        .then(|| {
                            self.sidebar_entries
                                .iter()
                                .position(|e| e.section() == Some(document::Section::Ci))
                        })
                        .flatten()
                });
            if let Some(i) = index {
                self.sidebar_view.top = sidebar::row_range(&self.sidebar_entries, i).start
                    + offset.min(self.sidebar_entries[i].height() - 1);
                self.sidebar_view.resize(
                    self.sidebar_view.height,
                    sidebar::row_count(&self.sidebar_entries),
                );
            }
        }
    }
    pub fn ci_receive(&mut self, request: Request, result: Result<Reply, String>) {
        if self.ci_context().as_ref() != Some(&request.context)
            || self.ci.pending.as_ref() != Some(&request)
        {
            return;
        }
        if let Ok(Reply::OutputProgress(progress)) = &result {
            if matches!(request.read, Read::Output(_))
                && self.ci.wants(request.read)
                && self.ci.progress.as_ref() != Some(&(request.clone(), *progress))
            {
                self.ci.progress = Some((request, *progress));
            }
            return;
        }
        let (result, terminal) = match result {
            Ok(Reply::SummaryProgress(value)) => (Ok(Reply::Summary(value)), false),
            Ok(Reply::DetailProgress(value)) => (Ok(Reply::Detail(value)), false),
            other => (other, true),
        };
        if terminal {
            self.ci.pending = None;
            self.ci.progress = None;
        }
        if !self.ci.wants(request.read) {
            return;
        }
        self.ci.revision += 1;
        if terminal && request.read == Read::Summary {
            self.ci.summary_at = Instant::now();
        } else if terminal && matches!(request.read, Read::Detail(_)) {
            self.ci.detail_at = Instant::now();
        }
        if let Read::Report(key) = request.read {
            if self.ci.reports.len() >= 16
                && !self.ci.reports.contains_key(&key)
                && let Some(old) = self.ci.reports.keys().next().copied()
            {
                self.ci.reports.remove(&old);
            }
            self.ci.reports.entry(key).or_default().stale = false;
        }
        match (request.read, result) {
            (Read::Report(key), Ok(Reply::Report(report))) if report.key == key => {
                self.ci_clear_error(request.read);
                self.ci.reports.insert(
                    key,
                    crate::ci::ReportSlot {
                        value: Some(report),
                        error: None,
                        stale: false,
                    },
                );
            }
            (Read::Report(key), Err(error)) => {
                self.ci.reports.entry(key).or_default().error = Some(safe_text(&error))
            }
            (Read::Report(key), _) => {
                self.ci.reports.entry(key).or_default().error =
                    Some("Mismatched check report; cached report is unchanged".into())
            }
            (Read::Summary, Ok(Reply::Summary(mut summary))) => {
                if terminal {
                    self.ci_clear_error(request.read);
                }
                if !terminal {
                    // Progress is additive, not proof that a later source is
                    // empty. Only the terminal qualified snapshot may remove
                    // a cached check/status or run.
                    if let Some(old) = self.ci_summary() {
                        for check in &old.checks {
                            if !summary.checks.iter().any(|c| c.id == check.id) {
                                summary.checks.push(check.clone());
                            }
                        }
                        for run in &old.runs {
                            if !summary.runs.iter().any(|r| r.key.id == run.key.id) {
                                summary.runs.push(run.clone());
                            }
                        }
                    }
                } else if summary.loaded
                    && summary.warnings.is_empty()
                    && self
                        .ci
                        .view
                        .as_ref()
                        .and_then(|v| v.run)
                        .is_some_and(|run| !summary.runs.iter().any(|r| r.key.id == run.id))
                {
                    self.ci.select_summary();
                    self.ci.view.as_mut().unwrap().output_notice = Some(
                        "Selected run is no longer in this head's listing; showing Summary.".into(),
                    );
                }
                if self
                    .ci
                    .view
                    .as_ref()
                    .is_some_and(|v| v.run.is_none() && v.check.is_none() && v.select_first_run)
                    && let Some(run) = summary.runs.first()
                {
                    let error = self.ci.error.take();
                    self.ci.select_run(run.key);
                    self.ci.error = error;
                }
                self.install_ci_summary(summary);
            }
            (Read::Detail(key), Ok(Reply::Detail(detail)))
                if detail.run.key == key && detail.run.head == request.context.head =>
            {
                if let Some(old) = self.ci.detail.as_ref().filter(|d| d.run.key == key) {
                    for job in &detail.jobs {
                        if old
                            .jobs
                            .iter()
                            .find(|j| j.key == job.key)
                            .is_some_and(|prior| {
                                prior.status != job.status || prior.completed != job.completed
                            })
                        {
                            for (key, slot) in &mut self.ci.reports {
                                if key.job == job.key {
                                    slot.stale = true;
                                }
                            }
                        }
                    }
                }
                if let Some(view) = &mut self.ci.view
                    && view.job.is_some_and(|job| {
                        terminal
                            && detail.warnings.is_empty()
                            && !detail.jobs.iter().any(|j| j.key == job)
                    })
                {
                    view.job = None;
                    view.scroll = Default::default();
                    view.horizontal = 0;
                    view.output_notice = Some(
                        "Selected job is no longer in this attempt; showing its run summary."
                            .into(),
                    );
                    self.ci.tree.selected = crate::ci::TreeTarget::Attempt(key);
                    self.ci.log = None;
                }
                if let Some(view) = &mut self.ci.view {
                    view.groups_default_open = detail
                        .jobs
                        .iter()
                        .any(|j| Some(j.key) == view.job && j.status.active());
                }
                let mut detail = detail;
                if (!terminal || !detail.warnings.is_empty())
                    && let Some(old) = &self.ci.detail
                {
                    for job in &old.jobs {
                        if old.run.key == key && !detail.jobs.iter().any(|j| j.key == job.key) {
                            detail.jobs.push(job.clone());
                        }
                    }
                }
                self.ci.detail = Some(detail);
                if terminal {
                    self.ci_clear_error(request.read);
                }
                if let Some(requested) = self.ci.view.as_ref().and_then(|v| v.requested_job) {
                    if let Some(index) = self
                        .ci
                        .detail
                        .as_ref()
                        .unwrap()
                        .jobs
                        .iter()
                        .position(|j| j.key == requested)
                    {
                        let len = self.ci.detail.as_ref().unwrap().jobs.len() + 1;
                        let error = self.ci.error.take();
                        self.ci.select_job(Some(requested));
                        self.ci.error = error;
                        self.ci
                            .view
                            .as_mut()
                            .unwrap()
                            .tree_scroll
                            .reveal(index + 1, len);
                    } else if terminal {
                        self.ci.error = Some((
                            Read::Detail(key),
                            format!(
                                "Requested job {} is absent from the loaded attempt jobs (possibly partial). Select Summary to cancel this target, or r to retry.",
                                requested.id
                            ),
                        ));
                    }
                }
                if let Some(CheckId::Check(id)) = self.ci.view.as_ref().and_then(|v| v.check) {
                    let job = self
                        .ci
                        .detail
                        .as_ref()
                        .and_then(|d| d.jobs.iter().find(|j| j.check_id == Some(id)))
                        .map(|j| j.key);
                    if job.is_some() {
                        let error = self.ci.error.take();
                        self.ci.select_job(job);
                        self.ci.error = error;
                        self.ci.view.as_mut().unwrap().check = None;
                    }
                }
            }
            (Read::Log(key), Ok(Reply::Log(log))) => {
                if let Some(view) = &mut self.ci.view {
                    if view.selected_group.is_none() {
                        view.selected_group = Some(crate::ci::GroupId::Output);
                    }
                    // A completed job opens at its folded groups, not the tail.
                    if !view.groups_default_open && view.groups.is_empty() {
                        view.follow = false;
                    }
                }
                self.ci.log = Some((key, log));
                self.ci_clear_error(request.read);
            }
            (Read::Output(output), Ok(Reply::Output(page))) => {
                if let Some(view) = &mut self.ci.view {
                    use crate::ci::{GroupId, OutputBuffer, OutputId};
                    let actual = page.output;
                    if actual != output.output || page.next.is_some_and(|next| next <= page.start) {
                        view.output_errors.insert(
                            output.output,
                            "Mismatched log response; retained output is unchanged".into(),
                        );
                        view.output_failed.insert(output.output, output.start);
                        return;
                    }
                    view.output_errors.remove(&output.output);
                    view.output_failed.remove(&output.output);
                    view.output_errors.remove(&actual);
                    view.output_failed.remove(&actual);
                    let changed = view
                        .output_pages
                        .get(&actual)
                        .is_some_and(|old| old.first().token != page.token);
                    if changed {
                        view.output_pages.remove(&actual);
                        view.groups.retain(|id, _| match (actual, id) {
                            (OutputId::Job, GroupId::Line(_)) => false,
                            (OutputId::Step { number, .. }, GroupId::StepLine(n, _)) => {
                                number != *n
                            }
                            _ => true,
                        });
                        view.output_notice =
                            Some("Log content changed; restarted from the beginning.".into());
                        if view.output_ranges.get(&actual).is_some_and(|(a, b)| {
                            view.scroll.top <= *b && view.scroll.top + view.scroll.height >= *a
                        }) {
                            view.reveal_output = Some(actual.group());
                            view.selected_group = Some(actual.group());
                        }
                    }
                    // Expansion is not residency. Aggregate pressure is handled
                    // asynchronously without changing logical folds or source.
                    view.output_cold.remove(&actual);
                    if let Some(buffer) = view.output_pages.get_mut(&actual) {
                        let seek = buffer.seek.filter(|(start, _)| *start == page.start);
                        if seek.is_some() && view.requested_reveal != Some(actual) {
                            buffer.seek = None;
                            return;
                        }
                        if !buffer.receive(page) {
                            view.output_errors.insert(
                                actual,
                                "Log response was not adjacent; retained output is unchanged"
                                    .into(),
                            );
                            view.output_failed.insert(actual, output.start);
                        } else if let Some((_, id)) = seek {
                            view.reveal_output = Some(id);
                        }
                    } else if page.start == 0 {
                        view.output_pages.insert(actual, OutputBuffer::new(page));
                    } else {
                        view.output_errors.insert(actual, "Log source changed without its beginning; retained output is unchanged".into());
                        view.output_failed.insert(actual, 0);
                    }
                    if view.requested_reveal == Some(output.output) {
                        view.requested_reveal = None;
                    }
                }
                self.ci_clear_error(request.read);
            }
            (Read::Output(output), Err(error)) => {
                if let Some(view) = &mut self.ci.view {
                    view.output_errors.insert(output.output, safe_text(&error));
                    view.output_failed.insert(output.output, output.start);
                }
            }
            (read, Err(error)) => self.ci.error = Some((read, safe_text(&error))),
            (read, _) => self.ci.error = Some((read, "CI returned a mismatched response".into())),
        }
    }
    pub fn ci_next_poll_delay(&self) -> Option<Duration> {
        let context = self.ci_context()?;
        if self.ci.context.as_ref() != Some(&context) {
            return Some(Duration::ZERO);
        }
        if self
            .ci
            .pending
            .as_ref()
            .is_some_and(|r| r.read == Read::Summary)
            && self.ci.next.is_none_or(|r| r == Read::Summary)
        {
            return None;
        }
        if self
            .ci
            .next
            .is_some_and(|r| !matches!(r, Read::Output(p) if !self.ci.can_request_output(p.output)))
        {
            return Some(Duration::ZERO);
        }
        if self.ci.pending.is_some() {
            return None;
        }
        if self.ci.has_pending_output_read() {
            return Some(Duration::ZERO);
        }
        if let Some(key) = self.ci_report_key()
            && self.ci.reports.get(&key).is_none_or(|s| s.stale)
        {
            return Some(Duration::ZERO);
        }
        if self.ci.view.is_none()
            && self.ci.detail.is_none()
            && let Some(run) = self
                .ci
                .parked
                .as_ref()
                .and_then(|v| v.run)
                .or_else(|| self.ci_summary()?.runs.first().map(|r| r.key))
            && !self
                .ci
                .error
                .as_ref()
                .is_some_and(|(read, _)| *read == Read::Detail(run))
        {
            return Some(Duration::ZERO);
        }
        if let Some(view) = &self.ci.view
            && let Some(job) = self
                .ci
                .detail
                .as_ref()
                .and_then(|d| d.jobs.iter().find(|j| Some(j.key) == view.job))
                .filter(|j| j.status.may_have_log())
        {
            for (position, step) in job.steps.iter().enumerate() {
                if !step.status.may_have_log() {
                    continue;
                }
                let output = crate::ci::OutputId::Step {
                    number: step.number,
                    position,
                };
                if view.groups.get(&output.group()).copied().unwrap_or(false)
                    && !view.output_pages.contains_key(&output)
                    && !view.output_cold.contains_key(&output)
                    && !view.output_errors.contains_key(&output)
                    && self.ci.can_request_output(output)
                {
                    return Some(Duration::ZERO);
                }
            }
        }
        let summary = self.ci_summary();
        let partial = summary.is_some_and(|s| !s.warnings.is_empty());
        let delay = if self.ci.error.is_some() || partial {
            30
        } else {
            5
        };
        let mut next: Option<Duration> = None;
        let mut consider = |candidate: Duration| {
            next = Some(next.map_or(candidate, |current| current.min(candidate)));
        };
        if let Some(view) = &self.ci.view
            && view.run.is_some()
            && self
                .ci
                .detail
                .as_ref()
                .is_none_or(|d| d.run.status.active() || d.jobs.iter().any(|j| j.status.active()))
        {
            consider(Duration::from_secs(delay).saturating_sub(self.ci.detail_at.elapsed()));
        }
        if summary.is_none_or(|s| !s.loaded) && self.ci.error.is_none() {
            consider(Duration::ZERO);
        } else if self.ci.view.is_some()
            || partial
            || summary.is_none_or(|s| !s.loaded)
            || summary
                .is_some_and(|s| s.active_runs() > 0 || s.checks.iter().any(|c| c.status.active()))
        {
            consider(
                Duration::from_secs(15.max(delay)).saturating_sub(self.ci.summary_at.elapsed()),
            );
        }
        next
    }
    pub fn ci_next(&mut self) -> Option<Request> {
        self.ci.maintain_reading_cache();
        let context = self.ci_context()?;
        if self.ci.context.as_ref() != Some(&context) {
            let expanded =
                self.ci.expanded
                    && self.ci.context.as_ref().is_some_and(|old| {
                        old.origin == context.origin && old.head == context.head
                    });
            let reusable = self
                .ci
                .context
                .as_ref()
                .is_some_and(|old| old.origin == context.origin && old.head == context.head);
            if reusable {
                self.ci.pending = None;
                self.ci.revision += 1;
            } else {
                self.ci = Default::default();
            }
            self.ci.expanded = expanded;
            self.ci.context = Some(context.clone());
            self.ci.next = Some(Read::Summary);
            self.rebuild_sidebar();
        }
        if self
            .ci
            .pending
            .as_ref()
            .is_some_and(|r| r.read == Read::Summary)
            && self.ci.next.is_none_or(|r| r == Read::Summary)
        {
            return None;
        }
        // Explicit run/job switching preempts old work. Polling never does.
        let defer_output = self
            .ci
            .next
            .is_some_and(|r| matches!(r,Read::Output(p) if !self.ci.can_request_output(p.output)));
        let immediate = if defer_output {
            None
        } else {
            self.ci.next.take()
        };
        let read = if let Some(read) = immediate {
            read
        } else {
            if self.ci.pending.is_some() {
                return None;
            }
            let revision = self.ci.revision;
            if let Some(read) = self.ci.output_read()
                && !matches!(read,Read::Output(p) if !self.ci.can_request_output(p.output))
            {
                return self.ci_request(context, read);
            }
            if self.ci.revision != revision {
                return None; // Draw the promoted neighborhood before more work.
            }
            if let Some(key) = self.ci_report_key()
                && self.ci.reports.get(&key).is_none_or(|s| s.stale)
            {
                return self.ci_request(context, Read::Report(key));
            }
            if self.ci.view.is_none()
                && self.ci.detail.is_none()
                && let Some(run) = self
                    .ci
                    .parked
                    .as_ref()
                    .and_then(|v| v.run)
                    .or_else(|| self.ci_summary()?.runs.first().map(|r| r.key))
                && !self
                    .ci
                    .error
                    .as_ref()
                    .is_some_and(|(read, _)| *read == Read::Detail(run))
            {
                self.ci.prefetch_run = Some(run);
                return self.ci_request(context, Read::Detail(run));
            }
            let summary = self.ci_summary();
            let partial = summary.is_some_and(|s| !s.warnings.is_empty());
            let delay = if self.ci.error.is_some() || partial {
                30
            } else {
                5
            };
            if let Some(view) = &self.ci.view {
                if let Some(job) = self
                    .ci
                    .detail
                    .as_ref()
                    .and_then(|d| d.jobs.iter().find(|j| Some(j.key) == view.job))
                    .filter(|j| j.status.may_have_log())
                {
                    let outputs = job
                        .steps
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.status.may_have_log())
                        .map(|(position, s)| crate::ci::OutputId::Step {
                            number: s.number,
                            position,
                        });
                    for output in outputs {
                        if view.groups.get(&output.group()).copied().unwrap_or(false)
                            && !view.output_pages.contains_key(&output)
                            && !view.output_cold.contains_key(&output)
                            && !view.output_errors.contains_key(&output)
                            && self.ci.can_request_output(output)
                        {
                            return self.ci_request(
                                context,
                                Read::Output(crate::ci::OutputRequest {
                                    job: job.key,
                                    output,
                                    start: 0,
                                    expected: None,
                                    end: None,
                                    refresh: false,
                                }),
                            );
                        }
                    }
                }
                if let Some(run) = view.run
                    && self.ci.detail_at.elapsed() >= Duration::from_secs(delay)
                    && self.ci.detail.as_ref().is_none_or(|d| {
                        d.run.status.active() || d.jobs.iter().any(|j| j.status.active())
                    })
                {
                    return self.ci_request(context, Read::Detail(run));
                }
            }
            if (summary.is_none_or(|s| !s.loaded) && self.ci.error.is_none())
                || (self.ci.summary_at.elapsed() >= Duration::from_secs(15.max(delay))
                    && (self.ci.view.is_some()
                        || partial
                        || summary.is_none_or(|s| !s.loaded)
                        || summary.is_some_and(|s| {
                            s.active_runs() > 0 || s.checks.iter().any(|c| c.status.active())
                        })))
            {
                Read::Summary
            } else {
                return None;
            }
        };
        self.ci_request(context, read)
    }
    fn ci_request(&mut self, context: CiContext, read: Read) -> Option<Request> {
        self.ci.serial += 1;
        let request = Request {
            context,
            serial: self.ci.serial,
            read,
        };
        self.ci.pending = Some(request.clone());
        self.ci.revision += 1;
        Some(request)
    }
    pub(crate) fn ci_sync_tree(&mut self) {
        if self.ci.tree.revision != Some(self.ci.revision) {
            let rows = self.ci.tree_rows(self.ci_summary());
            self.ci.sync_tree(rows);
        }
    }
    pub(crate) fn ci_tree_activate(&mut self, target: crate::ci::TreeTarget) {
        use crate::ci::TreeTarget as T;
        match target {
            T::Summary => self.ci.select_summary(),
            T::Run(id) => {
                if let Some(key) = self
                    .ci_summary()
                    .and_then(|s| s.runs.iter().find(|r| r.key.id == id))
                    .map(|r| r.key)
                {
                    self.ci.select_run(key);
                    self.ci.select_job(None);
                } else {
                    return;
                }
            }
            T::Attempt(key) => {
                self.ci.select_run(key);
                self.ci.select_job(None);
            }
            T::Job(key) => {
                self.ci.select_run_for_job(key);
                self.ci.select_job(Some(key));
            }
        }
        self.ci.tree.selected = target;
        self.ci.tree.reveal = true;
        self.ci.revision += 1;
        if let Some(view) = &mut self.ci.view {
            view.tree_focus = true;
            view.read_direction = 0;
        }
        self.ci_sync_tree();
    }
    pub(crate) fn ci_tree_toggle(&mut self, target: crate::ci::TreeTarget) {
        use crate::ci::TreeTarget as T;
        let open = match target {
            T::Run(id) => {
                if self.ci.tree.open_runs.remove(&id) {
                    false
                } else {
                    self.ci.tree.open_runs.insert(id);
                    true
                }
            }
            T::Attempt(key) => {
                if self.ci.tree.open_attempts.remove(&key) {
                    false
                } else {
                    self.ci.tree.open_attempts.insert(key);
                    true
                }
            }
            _ => return,
        };
        if open {
            self.ci_tree_activate(target);
        }
        self.ci.revision += 1;
        self.ci_sync_tree();
    }
    pub fn ci_key(&mut self, key: KeyEvent) -> Result<()> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Char('q') || (ctrl && key.code == KeyCode::Char('c')) {
            ensure!(
                !self.unsaved && !self.conversation.unsaved,
                "Unsaved text retained; close CI and recover first"
            );
            self.quit = true;
            return Ok(());
        }
        if self.input_suspended {
            return Ok(());
        }
        if key.code == KeyCode::Char('s') && !ctrl {
            self.open_web_summary();
            return Ok(());
        }
        if key.code == KeyCode::Char('S') && !ctrl {
            self.configure_web_summary();
            return Ok(());
        }
        if ctrl && key.code == KeyCode::Char('g') {
            self.web_summary.cancel();
            self.status = "Web summary read cancelled.".into();
            self.ci.revision += 1;
            return Ok(());
        }
        if !matches!(
            key.code,
            KeyCode::Down
                | KeyCode::Up
                | KeyCode::Char('j' | 'k' | 'g')
                | KeyCode::Home
                | KeyCode::PageUp
                | KeyCode::PageDown
        ) && let Some(view) = &mut self.ci.view
        {
            view.read_direction = 0;
        }
        self.ci_sync_tree();
        match key.code {
            KeyCode::Char('?') => {
                self.help = true;
                self.help_page = 3;
                self.help_scroll = 0;
            }
            KeyCode::Esc => {
                if self.ci_standalone.is_some() {
                    self.quit = true;
                    return Ok(());
                }
                if let Some(mut view) = self.ci.view.take() {
                    self.ci.prefetch_run = view.run;
                    view.requested_reveal = None;
                    view.read_direction = 0;
                    self.ci.parked = Some(view);
                }
                if self
                    .ci
                    .pending
                    .as_ref()
                    .is_some_and(|r| !matches!(r.read, Read::Summary | Read::Detail(_)))
                {
                    self.ci.pending = None;
                }
                if self
                    .ci
                    .next
                    .is_some_and(|r| !matches!(r, Read::Summary | Read::Detail(_)))
                {
                    self.ci.next = None;
                }
            }
            KeyCode::Tab => {
                if let Some(view) = &mut self.ci.view {
                    view.tree_focus = !view.tree_focus;
                }
            }
            KeyCode::Char('r') => {
                self.ci.revision += 1;
                if self.ci.retry_reading_cache() {
                    return Ok(());
                }
                if let Some(view) = &mut self.ci.view
                    && !view.tree_focus
                    && let Some(job) = view.job
                    && let Some((output, start)) = view.retry_output()
                {
                    // Deliberate retry reopens this exact output, even if its
                    // failed header was folded. Otherwise wants() would reject
                    // the result after we had already cleared its error.
                    view.groups.insert(output.group(), true);
                    view.follow = false;
                    view.output_errors.remove(&output);
                    view.output_failed.remove(&output);
                    view.read_direction = if view
                        .output_pages
                        .get(&output)
                        .is_some_and(|b| start < b.first().start)
                    {
                        -1
                    } else {
                        1
                    };
                    self.ci.next = Some(Read::Output(crate::ci::OutputRequest {
                        job,
                        output,
                        start,
                        expected: view.output_pages.get(&output).map(|b| b.first().token),
                        end: view
                            .output_pages
                            .get(&output)
                            .and_then(|b| b.end_for(start)),
                        refresh: start == 0 && !view.output_pages.contains_key(&output),
                    }));
                    return Ok(());
                }
                if let Some((read, _)) = self.ci.error.as_ref()
                    && matches!(read, Read::Detail(_) | Read::Summary)
                {
                    self.ci.next = Some(*read);
                    return Ok(());
                }
                if let Some(key) = self.ci_report_key() {
                    self.ci.next = Some(Read::Report(key));
                    return Ok(());
                }
                self.ci.next = Some(
                    self.ci
                        .view
                        .as_ref()
                        .and_then(|v| v.run)
                        .map_or(Read::Summary, Read::Detail),
                );
            }
            KeyCode::Char('[' | ']') => {
                let limit = self.ci.view.as_ref().map_or(200, |v| {
                    if v.sidebar_limit == 0 {
                        200
                    } else {
                        v.sidebar_limit.max(16)
                    }
                });
                self.set_sidebar_width(
                    self.prefs
                        .sidebar_width
                        .min(limit)
                        .saturating_add_signed(if key.code == KeyCode::Char(']') {
                            4
                        } else {
                            -4
                        })
                        .min(limit),
                );
                self.save_preferences()?;
            }
            KeyCode::Char('m') => {
                self.prefs.markdown = !self.prefs.markdown;
                self.save_preferences()?;
                self.ci.revision += 1;
            }
            KeyCode::Char('w') => {
                if let Some(view) = &mut self.ci.view {
                    view.tree_focus = true;
                    self.ci.tree.reveal = true;
                    self.ci.revision += 1;
                }
            }
            KeyCode::Char('{' | '}') => {
                if let Some(mut run) = self.ci.view.as_ref().and_then(|v| v.run) {
                    let latest = self
                        .ci_summary()
                        .and_then(|s| s.runs.iter().find(|r| r.key.id == run.id))
                        .map_or(run.attempt, |r| r.key.attempt);
                    run.attempt = run
                        .attempt
                        .saturating_add_signed(if key.code == KeyCode::Char('}') {
                            1
                        } else {
                            -1
                        })
                        .clamp(1, latest);
                    self.ci.select_run(run);
                }
            }
            KeyCode::Down | KeyCode::Up | KeyCode::Char('j' | 'k') => {
                let down = matches!(key.code, KeyCode::Down | KeyCode::Char('j'));
                if self.ci.view.as_ref().is_some_and(|v| v.tree_focus) {
                    let targets = self
                        .ci
                        .tree
                        .rows
                        .iter()
                        .filter_map(|r| r.target)
                        .collect::<Vec<_>>();
                    let current = targets
                        .iter()
                        .position(|t| *t == self.ci.tree.selected)
                        .unwrap_or(0);
                    let next = current
                        .saturating_add_signed(if down { 1 } else { -1 })
                        .min(targets.len().saturating_sub(1));
                    if let Some(target) = targets.get(next) {
                        self.ci_tree_activate(*target);
                    }
                } else {
                    self.ci.scroll(if down { 1 } else { -1 });
                }
            }
            KeyCode::Char('n' | 'N') => {
                if let Some(view) = &mut self.ci.view {
                    view.reading_input();
                    let i = view
                        .selected_group
                        .and_then(|id| view.group_rows.iter().position(|(g, _)| *g == id));
                    let next = i.map_or(0, |i| {
                        i.saturating_add_signed(if key.code == KeyCode::Char('N') {
                            -1
                        } else {
                            1
                        })
                    });
                    if let Some(&(id, row)) = view
                        .group_rows
                        .get(next.min(view.group_rows.len().saturating_sub(1)))
                    {
                        view.selected_group = Some(id);
                        view.cache_demand = view.output_cold.keys().find(|o| o.owns(id)).copied();
                        view.tree_focus = false;
                        view.follow = false;
                        view.requested_reveal = None;
                        view.scroll.reveal(row, view.len);
                    }
                }
            }
            KeyCode::Char('z' | 'Z') => {
                self.ci.fold_loaded(key.code == KeyCode::Char('Z'));
                if let (Some(view), Some((_, log))) = (&mut self.ci.view, &self.ci.log) {
                    let open = key.code == KeyCode::Char('Z');
                    view.groups = log
                        .groups
                        .iter()
                        .map(|g| (g.id, open))
                        .chain(std::iter::once((crate::ci::GroupId::Output, open)))
                        .collect();
                    view.follow = false;
                    view.scroll.top = 0;
                    view.selected_group = Some(crate::ci::GroupId::Output);
                    self.ci.revision += 1;
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if self.ci.view.as_ref().is_some_and(|v| v.tree_focus) {
                    if matches!(
                        self.ci.tree.selected,
                        crate::ci::TreeTarget::Run(_) | crate::ci::TreeTarget::Attempt(_)
                    ) {
                        self.ci_tree_toggle(self.ci.tree.selected);
                    } else if let Some(view) = &mut self.ci.view {
                        view.tree_focus = false;
                    }
                    return Ok(());
                }
                let group = self
                    .ci
                    .view
                    .as_ref()
                    .filter(|v| !v.tree_focus)
                    .and_then(|v| v.selected_group);
                if let Some(group) = group {
                    self.ci.toggle_group(group);
                }
                if let Some(view) = &mut self.ci.view {
                    view.tree_focus = false;
                }
            }
            KeyCode::Home
            | KeyCode::End
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Char('g' | 'G')
                if self.ci.view.as_ref().is_some_and(|v| v.tree_focus) =>
            {
                let view = self.ci.view.as_mut().unwrap();
                let len = self.ci.tree.rows.len();
                let delta = match key.code {
                    KeyCode::Home | KeyCode::Char('g') => -isize::MAX,
                    KeyCode::End | KeyCode::Char('G') => isize::MAX,
                    KeyCode::PageUp => -(view.tree_scroll.height as isize),
                    _ => view.tree_scroll.height as isize,
                };
                view.tree_scroll.scroll(delta, len);
            }
            KeyCode::Home | KeyCode::Char('g') => self.ci.scroll(-isize::MAX),
            KeyCode::End | KeyCode::Char('G') => {
                self.ci.follow_tail();
            }
            KeyCode::PageUp | KeyCode::PageDown => {
                let page = self.ci.view.as_ref().map_or(1, |v| v.scroll.height) as isize;
                self.ci.scroll(if key.code == KeyCode::PageDown {
                    page
                } else {
                    -page
                });
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => {
                if self.ci.view.as_ref().is_some_and(|v| v.tree_focus) {
                    let right = matches!(key.code, KeyCode::Right | KeyCode::Char('l'));
                    let target = self.ci.tree.selected;
                    if let Some(open) = self
                        .ci
                        .tree
                        .rows
                        .iter()
                        .find(|r| r.target == Some(target))
                        .and_then(|r| r.open)
                    {
                        if open != right {
                            self.ci_tree_toggle(target);
                        }
                    } else if !right {
                        self.ci_tree_activate(target.parent());
                    }
                    return Ok(());
                }
                if let Some(view) = &mut self.ci.view {
                    let right = matches!(key.code, KeyCode::Right | KeyCode::Char('l'));
                    view.horizontal = view
                        .horizontal
                        .saturating_add_signed(if right { 4 } else { -4 })
                        .min(view.horizontal_limit);
                }
            }
            _ => {} // Source, reply, publication and text input are inert here.
        }
        Ok(())
    }
}
