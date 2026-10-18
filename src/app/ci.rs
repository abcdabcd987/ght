use super::*;
use crate::ci::{CheckId, Context as CiContext, Read, Reply, Request, Summary, View};
use std::time::{Duration, Instant};

impl App {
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
        self.ci.context = self.ci_context();
        self.ci.view = None;
        if let Some(run) = run {
            self.ci.select_run(run);
            self.ci.view.as_mut().unwrap().check = check;
        } else {
            self.ci.revision += 1;
            self.ci.pending = None;
            self.ci.detail = None;
            self.ci.log = None;
            self.ci.error = None;
            self.ci.view = Some(View {
                check,
                tree_focus: true,
                follow: true,
                ..Default::default()
            });
            self.ci.next = Some(Read::Summary);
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
        self.ci.pending = None;
        if !self.ci.wants(request.read) {
            return;
        }
        self.ci.revision += 1;
        if request.read == Read::Summary {
            self.ci.summary_at = Instant::now();
        } else {
            self.ci.detail_at = Instant::now();
        }
        match (request.read, result) {
            (Read::Summary, Ok(Reply::Summary(summary))) => {
                let picker_anchor = self
                    .ci
                    .view
                    .as_ref()
                    .and_then(|v| v.run_picker.as_ref())
                    .map(|p| {
                        let runs = self.ci_summary().map(|s| &s.runs);
                        (
                            runs.and_then(|r| r.get(p.scroll.top)).map(|r| r.key.id),
                            runs.and_then(|r| r.iter().position(|r| Some(r.key.id) == p.selected))
                                .is_some_and(|i| p.scroll.contains(i)),
                        )
                    });
                if self
                    .ci
                    .view
                    .as_ref()
                    .is_some_and(|v| v.run.is_none() && v.check.is_none() && v.run_picker.is_none())
                    && let Some(run) = summary.runs.first()
                {
                    self.ci.select_run(run.key);
                }
                self.install_ci_summary(summary);
                if let Some((top, visible)) = picker_anchor {
                    let runs = self
                        .ci_summary()
                        .map(|s| s.runs.iter().map(|r| r.key.id).collect::<Vec<_>>())
                        .unwrap_or_default();
                    if let Some(p) = self.ci.view.as_mut().and_then(|v| v.run_picker.as_mut()) {
                        if p.selected.is_none() {
                            p.selected = runs.first().copied();
                        }
                        p.scroll.top = top
                            .and_then(|id| runs.iter().position(|r| *r == id))
                            .unwrap_or(0);
                        if visible && let Some(i) = runs.iter().position(|r| Some(*r) == p.selected)
                        {
                            p.scroll.reveal(i, runs.len());
                        } else {
                            p.scroll.resize(p.scroll.height, runs.len());
                        }
                    }
                }
            }
            (Read::Detail(key), Ok(Reply::Detail(detail)))
                if detail.run.key == key && detail.run.head == request.context.head =>
            {
                let (old_top, selected_visible) =
                    self.ci.view.as_ref().map_or((None, false), |view| {
                        let old = self.ci.detail.as_ref();
                        let top = view
                            .tree_scroll
                            .top
                            .checked_sub(1)
                            .and_then(|i| old?.jobs.get(i))
                            .map(|j| j.key);
                        let selected = view
                            .job
                            .and_then(|key| old?.jobs.iter().position(|j| j.key == key))
                            .map_or(0, |i| i + 1);
                        (top, view.tree_scroll.contains(selected))
                    });
                if let Some(view) = &mut self.ci.view
                    && view
                        .job
                        .is_some_and(|job| !detail.jobs.iter().any(|j| j.key == job))
                {
                    view.job = None;
                    view.scroll = Default::default();
                    view.horizontal = 0;
                    self.ci.log = None;
                }
                if let Some(view) = &mut self.ci.view {
                    view.groups_default_open = detail
                        .jobs
                        .iter()
                        .any(|j| Some(j.key) == view.job && j.status.active());
                    view.tree_scroll.top = old_top
                        .and_then(|key| detail.jobs.iter().position(|j| j.key == key))
                        .map_or(0, |i| i + 1);
                    if selected_visible {
                        let selected = view
                            .job
                            .and_then(|key| detail.jobs.iter().position(|j| j.key == key))
                            .map_or(0, |i| i + 1);
                        view.tree_scroll.reveal(selected, detail.jobs.len() + 1);
                    } else {
                        view.tree_scroll
                            .resize(view.tree_scroll.height, detail.jobs.len() + 1);
                    }
                }
                self.ci.detail = Some(detail);
                self.ci.error = None;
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
                        self.ci.select_job(Some(requested));
                        self.ci
                            .view
                            .as_mut()
                            .unwrap()
                            .tree_scroll
                            .reveal(index + 1, len);
                    } else {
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
                        self.ci.select_job(job);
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
                self.ci.error = None;
            }
            (Read::Output(output), Ok(Reply::Output(page))) => {
                if let Some(view) = &mut self.ci.view {
                    if let Some(old) = view.output_pages.get(&output.output)
                        && old.start != page.start
                    {
                        let history = view.page_history.entry(output.output).or_default();
                        if history.last() == Some(&page.start) {
                            history.pop();
                        } else {
                            history.push(old.start);
                        }
                        view.groups.retain(|id, _| match (output.output, id) {
                            (crate::ci::OutputId::Job, crate::ci::GroupId::Line(_)) => false,
                            (
                                crate::ci::OutputId::Step { number, .. },
                                crate::ci::GroupId::StepLine(n, _),
                            ) => number != *n,
                            _ => true,
                        });
                        if view.page_reveal_pending
                            && view
                                .selected_group
                                .is_some_and(|id| match (output.output, id) {
                                    (
                                        crate::ci::OutputId::Job,
                                        crate::ci::GroupId::Output | crate::ci::GroupId::Line(_),
                                    ) => true,
                                    (
                                        crate::ci::OutputId::Step { number, .. },
                                        crate::ci::GroupId::Step(n)
                                        | crate::ci::GroupId::StepLine(n, _),
                                    ) => number == n,
                                    _ => false,
                                })
                        {
                            view.reveal_output = Some(output.output.group());
                            view.selected_group = Some(output.output.group());
                        }
                    }
                    view.output_errors.remove(&output.output);
                    // Bounded parsed retention, independent of disk spools.
                    if view.output_pages.len() >= 4
                        && !view.output_pages.contains_key(&output.output)
                        && let Some(old) = view.output_pages.keys().next().copied()
                    {
                        view.output_pages.remove(&old);
                        view.page_history.remove(&old);
                        view.output_errors.remove(&old);
                        view.groups.insert(old.group(), false);
                    }
                    view.output_pages.insert(output.output, page);
                }
                self.ci.error = None;
            }
            (Read::Output(output), Err(error)) => {
                if let Some(view) = &mut self.ci.view {
                    view.output_errors.insert(output.output, safe_text(&error));
                }
            }
            (read, Err(error)) => self.ci.error = Some((read, safe_text(&error))),
            (read, _) => self.ci.error = Some((read, "CI returned a mismatched response".into())),
        }
    }
    pub fn ci_next(&mut self) -> Option<Request> {
        let context = self.ci_context()?;
        if self.ci.context.as_ref() != Some(&context) {
            let expanded =
                self.ci.expanded
                    && self.ci.context.as_ref().is_some_and(|old| {
                        old.origin == context.origin && old.head == context.head
                    });
            self.ci = Default::default();
            self.ci.expanded = expanded;
            self.ci.context = Some(context.clone());
            self.ci.next = Some(Read::Summary);
            self.rebuild_sidebar();
        }
        // Explicit run/job switching preempts old work. Polling never does.
        let read = if let Some(read) = self.ci.next.take() {
            read
        } else {
            if self.ci.pending.is_some() {
                return None;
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
                        })
                        .chain(std::iter::once(crate::ci::OutputId::Job));
                    for output in outputs {
                        if view.groups.get(&output.group()).copied().unwrap_or(false)
                            && !view.output_pages.contains_key(&output)
                            && !view.output_errors.contains_key(&output)
                        {
                            return self.ci_request(
                                context,
                                Read::Output(crate::ci::OutputRequest {
                                    job: job.key,
                                    output,
                                    start: 0,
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
        if self
            .ci
            .view
            .as_ref()
            .is_some_and(|v| v.run_picker.is_some())
        {
            let runs = self
                .ci_summary()
                .map(|s| s.runs.iter().map(|r| r.key).collect::<Vec<_>>())
                .unwrap_or_default();
            let picker = self.ci.view.as_mut().unwrap().run_picker.as_mut().unwrap();
            match key.code {
                KeyCode::Esc => self.ci.view.as_mut().unwrap().run_picker = None,
                KeyCode::Enter => {
                    let chosen = runs
                        .iter()
                        .find(|k| picker.scroll.height > 0 && Some(k.id) == picker.selected)
                        .copied();
                    self.ci.view.as_mut().unwrap().run_picker = None;
                    if let Some(run) = chosen {
                        self.ci.select_run(run);
                    }
                }
                KeyCode::Down | KeyCode::Up | KeyCode::Char('j' | 'k') => {
                    let i = runs
                        .iter()
                        .position(|k| Some(k.id) == picker.selected)
                        .unwrap_or(0);
                    let i = i
                        .saturating_add_signed(
                            if matches!(key.code, KeyCode::Down | KeyCode::Char('j')) {
                                1
                            } else {
                                -1
                            },
                        )
                        .min(runs.len().saturating_sub(1));
                    picker.selected = runs.get(i).map(|k| k.id);
                    picker.scroll.reveal(i, runs.len());
                }
                _ => {}
            }
            return Ok(());
        }
        match key.code {
            KeyCode::Esc => {
                if self.ci_standalone.is_some() {
                    self.quit = true;
                    return Ok(());
                }
                self.ci.view = None;
                self.ci.next = None;
                self.ci.pending = None;
            }
            KeyCode::Tab => {
                if let Some(view) = &mut self.ci.view {
                    view.tree_focus = !view.tree_focus;
                }
            }
            KeyCode::Char('r') => {
                self.ci.revision += 1;
                self.ci.error = None;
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
            KeyCode::Char('w') => {
                let first = self
                    .ci_summary()
                    .and_then(|s| s.runs.first())
                    .map(|r| r.key.id);
                if let Some(view) = &mut self.ci.view {
                    view.run_picker = Some(crate::ci::RunPicker {
                        selected: view.run.map(|r| r.id).or(first),
                        reveal: true,
                        ..Default::default()
                    });
                }
            }
            KeyCode::Char(',' | '.') => self.ci.page_output(key.code == KeyCode::Char('.')),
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
                    let job = self.ci.view.as_ref().and_then(|v| v.job);
                    if let Some(detail) = &self.ci.detail {
                        let len = detail.jobs.len();
                        let i = job
                            .and_then(|key| detail.jobs.iter().position(|j| j.key == key))
                            .map_or(0, |i| i + 1);
                        let i = i
                            .saturating_add_signed(if down { 1 } else { -1 })
                            .min(detail.jobs.len());
                        let selected = i.checked_sub(1).map(|i| detail.jobs[i].key);
                        self.ci.select_job(selected);
                        if let Some(view) = &mut self.ci.view {
                            view.tree_scroll.reveal(i, len + 1);
                        }
                    }
                } else {
                    self.ci.scroll(if down { 1 } else { -1 });
                }
            }
            KeyCode::Char('n' | 'N') => {
                if let Some(view) = &mut self.ci.view {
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
                        view.tree_focus = false;
                        view.follow = false;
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
                if self
                    .ci
                    .view
                    .as_ref()
                    .is_some_and(|v| v.tree_focus && v.job.is_none())
                {
                    self.ci.select_job(None);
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
