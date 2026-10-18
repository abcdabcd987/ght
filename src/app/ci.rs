use super::*;
use crate::ci::{CheckId, Context as CiContext, Read, Reply, Request, Summary, View};
use std::time::{Duration, Instant};

impl App {
    pub fn ci_context(&self) -> Option<CiContext> {
        let pr = self.pr.as_ref().filter(|_| self.page == Page::Review)?;
        Some(CiContext {
            pr: pr.summary.number,
            head: pr.summary.head_sha.clone(),
            base: pr.base_sha.clone(),
            generation: self.generation,
        })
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
                if self
                    .ci
                    .view
                    .as_ref()
                    .is_some_and(|v| v.run.is_none() && v.check.is_none())
                    && let Some(run) = summary.runs.first()
                {
                    self.ci.select_run(run.key);
                }
                self.install_ci_summary(summary);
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
                self.ci.log = Some((key, log));
                self.ci.error = None;
            }
            (read, Err(error)) => self.ci.error = Some((read, safe_text(&error))),
            (read, _) => self.ci.error = Some((read, "CI returned a mismatched response".into())),
        }
    }
    pub fn ci_next(&mut self) -> Option<Request> {
        let context = self.ci_context()?;
        if self.ci.context.as_ref() != Some(&context) {
            let expanded = self.ci.expanded
                && self.ci.context.as_ref().is_some_and(|old| {
                    old.pr == context.pr && old.head == context.head && old.base == context.base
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
            let summary = self.pr.as_ref()?.ci.as_ref();
            let partial = summary.is_some_and(|s| !s.warnings.is_empty());
            let delay = if self.ci.error.is_some() || partial {
                30
            } else {
                5
            };
            if let Some(view) = &self.ci.view {
                if let Some(job) = view.job
                    && self.ci.log.as_ref().is_none_or(|(key, _)| *key != job)
                    && !self
                        .ci
                        .error
                        .as_ref()
                        .is_some_and(|(read, _)| *read == Read::Log(job))
                    && self.ci.detail.as_ref().is_some_and(|d| {
                        d.jobs
                            .iter()
                            .any(|j| j.key == job && j.status.may_have_log())
                    })
                {
                    return self.ci_request(context, Read::Log(job));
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
        match key.code {
            KeyCode::Esc => {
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
                let runs = self
                    .pr
                    .as_ref()
                    .and_then(|p| p.ci.as_ref())
                    .map(|s| &s.runs);
                if let Some(runs) = runs.filter(|r| !r.is_empty()) {
                    let current = self.ci.view.as_ref().and_then(|v| v.run).map(|k| k.id);
                    let i = runs
                        .iter()
                        .position(|r| Some(r.key.id) == current)
                        .unwrap_or(0);
                    let i = i
                        .saturating_add_signed(if key.code == KeyCode::Char(']') {
                            1
                        } else {
                            -1
                        })
                        .min(runs.len() - 1);
                    if current != Some(runs[i].key.id) {
                        self.ci.select_run(runs[i].key);
                    }
                }
            }
            KeyCode::Char('{' | '}') => {
                if let Some(mut run) = self.ci.view.as_ref().and_then(|v| v.run) {
                    let latest = self
                        .pr
                        .as_ref()
                        .and_then(|p| p.ci.as_ref())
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
            KeyCode::Enter => {
                if let Some(view) = &mut self.ci.view {
                    view.tree_focus = false;
                }
            }
            KeyCode::Home | KeyCode::Char('g') => self.ci.scroll(-isize::MAX),
            KeyCode::End | KeyCode::Char('G') => {
                if let Some(view) = &mut self.ci.view {
                    view.follow = true;
                    view.scroll.scroll(isize::MAX, view.len);
                }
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
