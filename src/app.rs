//! Owned workflow state. Network effects are returned to the native driver.
use crate::{demo, domain::*, drafts::*};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::io::Write;
use tui_textarea::TextArea;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    List,
    Review,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Files,
    Content,
    Drafts,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditTarget {
    Review,
    Inline(u64),
}
pub struct Editor {
    pub target: EditTarget,
    pub text: TextArea<'static>,
}
pub struct DocRow {
    pub text: String,
    pub kind: LineKind,
    pub anchor: Option<LineAnchor>,
}
pub enum Effect {
    List,
    Load(u64),
    Submit(ReviewRequest),
}
pub enum Response {
    List(Vec<PrSummary>),
    Loaded(PullRequest),
    Submitted(Submission),
}
pub struct ReviewDialog {
    pub request: ReviewRequest,
    pub scroll: usize,
}

pub struct App {
    pub repo: Repo,
    pub account: String,
    pub demo: bool,
    pub page: Page,
    pub focus: Focus,
    pub prs: Vec<PrSummary>,
    pub selected_pr: usize,
    pub pr: Option<PullRequest>,
    pub file: usize,
    pub rows: Vec<DocRow>,
    pub cursor: usize,
    pub horizontal: u16,
    pub selected_draft: usize,
    pub draft: Option<ReviewDraft>,
    pub editor: Option<Editor>,
    pub review_dialog: Option<ReviewDialog>,
    pub search: Option<String>,
    pub last_search: String,
    pub help: bool,
    pub status: String,
    pub busy: bool,
    pub generation: u64,
    pub unsaved: bool,
    pub draft_error: Option<String>,
    pub quit: bool,
    pub input_suspended: bool,
    retry_load: Option<u64>,
    prose_width: usize,
    store: DraftStore,
}

impl App {
    pub fn new(repo: Repo, account: String, demo: bool, store: DraftStore) -> Self {
        Self {
            repo,
            account,
            demo,
            store,
            page: Page::List,
            focus: Focus::Content,
            prs: Vec::new(),
            selected_pr: 0,
            pr: None,
            file: 0,
            rows: Vec::new(),
            cursor: 0,
            horizontal: 0,
            selected_draft: 0,
            draft: None,
            editor: None,
            review_dialog: None,
            search: None,
            last_search: String::new(),
            help: false,
            status: "Ready".into(),
            busy: false,
            generation: 0,
            unsaved: false,
            draft_error: None,
            quit: false,
            input_suspended: false,
            retry_load: None,
            prose_width: 88,
        }
    }
    pub fn state_path(&self) -> String {
        self.store.root().display().to_string()
    }
    pub fn begin(&mut self, effect: &Effect) -> u64 {
        self.generation += 1;
        self.busy = true;
        match effect {
            Effect::List => self.retry_load = None,
            Effect::Load(n) => self.retry_load = Some(*n),
            Effect::Submit(_) => {}
        }
        self.status = match effect {
            Effect::List => "Loading open PRs… q quits".into(),
            Effect::Load(n) => format!("Loading PR #{n} and discussion… q quits"),
            Effect::Submit(_) => {
                "Sending review… intent saved; do not retry an uncertain outcome".into()
            }
        };
        self.generation
    }
    pub fn demo_response(&self, effect: &Effect) -> Result<Response> {
        Ok(match effect {
            Effect::List => Response::List(vec![demo::pull_request().summary]),
            Effect::Load(_) => Response::Loaded(demo::pull_request()),
            Effect::Submit(_) => anyhow::bail!("demo cannot publish"),
        })
    }
    pub fn receive(&mut self, generation: u64, response: Result<Response, String>) {
        if generation != self.generation {
            return;
        }
        self.busy = false;
        match response {
            Err(e) => self.status = format!("Error: {e} · Ctrl+r retry · x export drafts"),
            Ok(Response::List(prs)) => {
                self.prs = prs;
                self.selected_pr = self.selected_pr.min(self.prs.len().saturating_sub(1));
                self.page = Page::List;
                self.status = format!(
                    "{} open PRs loaded (first 100) · Enter opens",
                    self.prs.len()
                );
            }
            Ok(Response::Loaded(pr)) => {
                // Refresh is not permission to overwrite an active or unsaved editor.
                if self.unsaved || self.editor.is_some() {
                    self.status="Refresh finished but was not applied: finish/save or export your editor first.".into();
                    return;
                }
                let same = self
                    .pr
                    .as_ref()
                    .is_some_and(|old| old.summary.number == pr.summary.number);
                if !same {
                    self.file = 0;
                    self.cursor = 0;
                }
                self.file = self.file.min(pr.files.len().saturating_sub(1));
                let number = pr.summary.number;
                let head = pr.summary.head_sha.clone();
                let base = pr.base_sha.clone();
                self.pr = Some(pr);
                self.page = Page::Review;
                self.focus = Focus::Content;
                // A failed load never replaces on-disk user data with an empty draft.
                match self.store.load(&self.repo, number) {
                    Ok(draft) => {
                        self.draft = Some(
                            draft.unwrap_or_else(|| ReviewDraft::new(head.clone(), base.clone())),
                        );
                        self.draft_error = None;
                    }
                    Err(e) => {
                        self.draft = None;
                        self.draft_error = Some(format!("{e:#}"));
                    }
                }
                self.unsaved = false;
                self.rebuild_rows();
                self.status = if let Some(e) = &self.draft_error {
                    format!("Drafts blocked: {e}")
                } else if self
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.head_sha != head || d.base_sha != base)
                {
                    "PR comparison changed. Old drafts retained; submission blocked. x exports; see README to archive safely.".into()
                } else {
                    "Loaded · d diff · c inline comment · r review · s submit".into()
                };
            }
            Ok(Response::Submitted(receipt)) => {
                let result = (|| -> Result<()> {
                    let request = &self
                        .review_dialog
                        .as_ref()
                        .context("missing send preview")?
                        .request;
                    // Mutate a copy; failed save leaves the durable uncertain state intact.
                    let mut next = self.draft.clone().context("missing draft")?;
                    next.confirmed(request, receipt.clone())?;
                    self.store.save(&self.repo, request.number(), &next)?;
                    self.draft = Some(next);
                    Ok(())
                })();
                self.review_dialog = None;
                self.status = match result {
                    Ok(()) => format!("Published review {} · {}", receipt.id, receipt.url),
                    Err(e) => format!(
                        "Review {} sent but local save failed: {e}. Journal retained; do not resend.",
                        receipt.id
                    ),
                };
            }
        }
    }
    fn save(&mut self) -> Result<()> {
        if let (Some(pr), Some(draft)) = (&self.pr, &self.draft) {
            match self.store.save(&self.repo, pr.summary.number, draft) {
                Ok(()) => self.unsaved = false,
                Err(e) => {
                    self.unsaved = true;
                    return Err(e);
                }
            }
        }
        Ok(())
    }
    fn sync_editor(&mut self, stage: bool) -> Result<()> {
        let editor = self.editor.as_ref().context("no editor")?;
        let body = editor.text.lines().join("\n");
        let draft = self.draft.as_mut().context("draft unavailable")?;
        match editor.target {
            EditTarget::Review => draft.review_body = body,
            EditTarget::Inline(id) => {
                let comment = draft
                    .comments
                    .iter_mut()
                    .find(|c| c.id == id)
                    .context("comment missing")?;
                comment.body = body;
                if stage {
                    ensure!(
                        !comment.body.trim().is_empty(),
                        "cannot stage an empty comment"
                    );
                    comment.staged = true;
                }
                if comment.body.trim().is_empty() {
                    comment.staged = false;
                }
            }
        }
        self.unsaved = true;
        self.save()
    }
    fn open_editor(&mut self, target: EditTarget) -> Result<()> {
        let draft = self
            .draft
            .as_ref()
            .context("draft store unavailable; see error and preserve existing file")?;
        ensure!(
            !matches!(draft.submission, SubmissionState::Uncertain { .. }),
            "previous send uncertain; drafts locked against accidental resend/edit; x exports"
        );
        let body = match target {
            EditTarget::Review => draft.review_body.clone(),
            EditTarget::Inline(id) => draft
                .comments
                .iter()
                .find(|c| c.id == id)
                .context("comment missing")?
                .body
                .clone(),
        };
        let text = TextArea::from(body.split('\n').map(str::to_string).collect::<Vec<_>>());
        self.editor = Some(Editor { target, text });
        Ok(())
    }
    fn new_comment(&mut self) -> Result<()> {
        ensure!(self.focus == Focus::Content, "focus the diff first (Tab)");
        let anchor = self
            .rows
            .get(self.cursor)
            .and_then(|r| r.anchor.clone())
            .context("select a source line in the diff; d jumps there")?;
        let draft = self.draft.as_mut().context("draft store unavailable")?;
        ensure!(
            !matches!(draft.submission, SubmissionState::Uncertain { .. }),
            "previous send uncertain; x exports"
        );
        let id = if let Some(c) = draft.comments.iter().find(|c| c.anchor == anchor) {
            c.id
        } else {
            let id = draft.next_id();
            draft.comments.push(InlineDraft {
                id,
                anchor,
                body: String::new(),
                staged: false,
            });
            id
        };
        self.open_editor(EditTarget::Inline(id))
    }
    pub fn rebuild_rows(&mut self) {
        self.rows.clear();
        let Some(pr) = &self.pr else {
            return;
        };
        let mut push_prose = |text: &str| {
            for line in text.lines() {
                for wrapped in textwrap::wrap(&safe_text(line), self.prose_width) {
                    self.rows.push(DocRow {
                        text: wrapped.into_owned(),
                        kind: LineKind::Meta,
                        anchor: None,
                    });
                }
            }
        };
        push_prose(&format!(
            "#{}  {}\nby @{} · head {}\n{}\n\nDESCRIPTION\n{}\n",
            pr.summary.number,
            pr.summary.title,
            pr.summary.author,
            &pr.summary.head_sha[..pr.summary.head_sha.len().min(12)],
            pr.summary.url,
            pr.summary.body
        ));
        for warning in &pr.warnings {
            push_prose(&format!("NOTICE: {warning}"));
        }
        push_prose("\nDISCUSSION (conversation, reviews, inline; not chronological)");
        for entry in &pr.discussion {
            push_prose(&format!(
                "\n@{} · {}\n{}",
                entry.author, entry.kind, entry.body
            ));
        }
        push_prose("\nCHANGES · selected file · unified patch");
        if let Some(file) = pr.files.get(self.file) {
            push_prose(&format!(
                "{} · {} · +{} -{}",
                file.path, file.status, file.additions, file.deletions
            ));
            if file.lines.is_empty() {
                push_prose(
                    "Patch unavailable or incomplete. Open GitHub for full content; inline commenting disabled.",
                );
            }
            for line in &file.lines {
                let old = line.old_line.map(|v| v.to_string()).unwrap_or_default();
                let new = line.new_line.map(|v| v.to_string()).unwrap_or_default();
                self.rows.push(DocRow {
                    text: format!(
                        "{old:>5} {new:>5} │ {}",
                        safe_text(&line.text).replace('\t', "    ")
                    ),
                    kind: line.kind,
                    anchor: line_anchor(&pr.summary.head_sha, &pr.base_sha, &file.path, line),
                });
            }
        } else {
            push_prose("No changed files available.");
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }
    /// Resize prose, retaining the selected source anchor rather than screen row.
    pub fn set_prose_width(&mut self, width: usize) {
        let width = width.clamp(1, 88);
        if self.prose_width == width {
            return;
        }
        let anchor = self.rows.get(self.cursor).and_then(|r| r.anchor.clone());
        self.prose_width = width;
        self.rebuild_rows();
        if let Some(anchor) = anchor
            && let Some(index) = self
                .rows
                .iter()
                .position(|r| r.anchor.as_ref() == Some(&anchor))
        {
            self.cursor = index;
        }
    }
    pub fn move_by(&mut self, amount: isize) {
        fn bounded(value: usize, amount: isize, len: usize) -> usize {
            value
                .saturating_add_signed(amount)
                .min(len.saturating_sub(1))
        }
        match self.page {
            Page::List => self.selected_pr = bounded(self.selected_pr, amount, self.prs.len()),
            Page::Review => match self.focus {
                Focus::Content => self.cursor = bounded(self.cursor, amount, self.rows.len()),
                Focus::Files => {
                    self.file = bounded(
                        self.file,
                        amount,
                        self.pr.as_ref().map_or(0, |p| p.files.len()),
                    );
                    self.rebuild_rows();
                    self.jump_diff();
                    self.focus = Focus::Files;
                }
                Focus::Drafts => {
                    self.selected_draft = bounded(
                        self.selected_draft,
                        amount,
                        self.draft.as_ref().map_or(1, |d| 1 + d.comments.len()),
                    )
                }
            },
        }
    }
    pub fn jump_diff(&mut self) {
        self.cursor = self
            .rows
            .iter()
            .position(|r| r.anchor.is_some())
            .unwrap_or(0);
        self.focus = Focus::Content;
    }
    fn find(&mut self, backwards: bool) {
        if self.last_search.is_empty() {
            return;
        }
        let n = self.rows.len();
        for step in 1..=n {
            let index = if backwards {
                (self.cursor + n - (step % n)) % n
            } else {
                (self.cursor + step) % n
            };
            if self.rows[index]
                .text
                .to_lowercase()
                .contains(&self.last_search.to_lowercase())
            {
                self.cursor = index;
                self.focus = Focus::Content;
                self.status =
                    "Match in current loaded PR page/file only · n/N next/previous".into();
                return;
            }
        }
        self.status = "No match in current loaded PR page/file (not repository-wide)".into();
    }
    fn export(&mut self) -> Result<()> {
        let draft = self.draft.as_ref().context("no loaded draft")?;
        let mut file = tempfile::Builder::new()
            .prefix("ght-review-")
            .suffix(".json")
            .tempfile()?;
        serde_json::to_writer_pretty(&mut file, draft)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        let (_, path) = file.keep()?;
        self.status = format!("Exported private draft recovery file: {}", path.display());
        Ok(())
    }
    pub fn paste(&mut self, text: &str) {
        if self.input_suspended {
            return;
        }
        if let Some(editor) = &mut self.editor {
            editor.text.insert_str(safe_text(text));
            if let Err(e) = self.sync_editor(false) {
                self.status = format!("SAVE FAILED: {e} · text remains in editor");
            }
        } else if let Some(search) = &mut self.search {
            search.push_str(&safe_text(text).replace('\n', " "));
        }
    }
    pub fn key(&mut self, key: KeyEvent) -> Option<Effect> {
        match self.handle_key(key) {
            Ok(effect) => effect,
            Err(e) => {
                self.status = format!("{e:#}");
                None
            }
        }
    }
    fn handle_key(&mut self, key: KeyEvent) -> Result<Option<Effect>> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.input_suspended {
            match key.code {
                KeyCode::Char('q') => {
                    if self.editor.is_some() {
                        self.sync_editor(false)?;
                    }
                    if self.unsaved {
                        self.save()?;
                    }
                    self.quit = true;
                }
                KeyCode::Char('x') => self.export()?,
                _ => {}
            }
            return Ok(None);
        }
        if self.editor.is_some() {
            if key.code == KeyCode::Esc {
                self.sync_editor(false)?;
                self.editor = None;
                self.status = "Draft saved · D drafts · s review preview".into();
            } else if ctrl && key.code == KeyCode::Char('s') {
                self.sync_editor(true)?;
                self.editor = None;
                self.status = "Saved / inline comment staged · s review preview".into();
            } else if ctrl && key.code == KeyCode::Char('x') {
                self.export()?;
            } else {
                self.editor.as_mut().unwrap().text.input(key);
                self.sync_editor(false)?;
            }
            return Ok(None);
        }
        if self.help {
            self.help = false;
            return Ok(None);
        }
        if let Some(query) = &mut self.search {
            match key.code {
                KeyCode::Esc => self.search = None,
                KeyCode::Enter => {
                    self.last_search = query.clone();
                    self.search = None;
                    self.find(false);
                }
                KeyCode::Backspace => {
                    query.pop();
                }
                KeyCode::Char(c) if !ctrl => query.push(c),
                _ => {}
            }
            return Ok(None);
        }
        if self.review_dialog.is_some() && !self.busy {
            match key.code {
                KeyCode::Esc => self.review_dialog = None,
                KeyCode::Char('a' | 'c' | 'r') => {
                    let decision = match key.code {
                        KeyCode::Char('a') => ReviewDecision::Approve,
                        KeyCode::Char('r') => ReviewDecision::RequestChanges,
                        _ => ReviewDecision::Comment,
                    };
                    self.review_dialog = Some(ReviewDialog {
                        request: self
                            .draft
                            .as_ref()
                            .context("draft unavailable")?
                            .prepare(self.pr.as_ref().unwrap(), decision)?,
                        scroll: 0,
                    });
                }
                KeyCode::Down | KeyCode::PageDown => {
                    self.review_dialog.as_mut().unwrap().scroll +=
                        if key.code == KeyCode::PageDown { 10 } else { 1 }
                }
                KeyCode::Up | KeyCode::PageUp => {
                    let dialog = self.review_dialog.as_mut().unwrap();
                    dialog.scroll = dialog
                        .scroll
                        .saturating_sub(if key.code == KeyCode::PageUp { 10 } else { 1 });
                }
                KeyCode::Char('y') => {
                    ensure!(!self.demo, "demo is read-only; no review can be published");
                    let request = self.review_dialog.as_ref().unwrap().request.clone();
                    let mut draft = self.draft.clone().context("draft unavailable")?;
                    ensure!(
                        !matches!(draft.submission, SubmissionState::Uncertain { .. }),
                        "send already uncertain; inspect GitHub instead of retrying"
                    );
                    draft.submission=SubmissionState::Uncertain {payload:serde_json::to_value(&request)?,message:"Send requested. May have reached GitHub; inspect the PR before any retry.".into()};
                    // A failed local save is NotSent, not an uncertain network outcome.
                    self.store.save(&self.repo, request.number(), &draft)?;
                    self.draft = Some(draft);
                    self.unsaved = false;
                    return Ok(Some(Effect::Submit(request)));
                }
                _ => {}
            }
            return Ok(None);
        }
        if key.code == KeyCode::Char('q') || (ctrl && key.code == KeyCode::Char('c')) {
            if self.unsaved {
                self.save()?;
            }
            self.quit = true;
            return Ok(None);
        }
        // Sending freezes compositions and navigation until outcome is known.
        if self.busy && self.review_dialog.is_some() {
            return Ok(None);
        }
        if ctrl && key.code == KeyCode::Char('r') {
            ensure!(
                !self.unsaved,
                "save/export the unsaved draft before refreshing"
            );
            return Ok(Some(self.retry_load.map(Effect::Load).unwrap_or_else(
                || {
                    if self.page == Page::Review {
                        Effect::Load(self.pr.as_ref().unwrap().summary.number)
                    } else {
                        Effect::List
                    }
                },
            )));
        }
        match key.code {
            KeyCode::Char('?') => self.help = true,
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::PageDown => self.move_by(15),
            KeyCode::PageUp => self.move_by(-15),
            KeyCode::Home | KeyCode::Char('g') => self.move_by(-(isize::MAX)),
            KeyCode::End | KeyCode::Char('G') => self.move_by(isize::MAX),
            KeyCode::Enter if self.page == Page::List => {
                if let Some(pr) = self.prs.get(self.selected_pr) {
                    return Ok(Some(Effect::Load(pr.number)));
                }
            }
            KeyCode::Esc if self.page == Page::Review => {
                ensure!(!self.unsaved, "save/export before leaving");
                self.review_dialog = None;
                self.page = Page::List;
                return Ok(Some(Effect::List));
            }
            _ if self.page == Page::List => {}
            KeyCode::Tab | KeyCode::BackTab => {
                self.focus = match self.focus {
                    Focus::Files => Focus::Content,
                    Focus::Content => Focus::Drafts,
                    Focus::Drafts => Focus::Files,
                }
            }
            KeyCode::Char('D') => self.focus = Focus::Drafts,
            KeyCode::Char('d') => self.jump_diff(),
            KeyCode::Left | KeyCode::Char('h') => {
                self.horizontal = self.horizontal.saturating_sub(4)
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.horizontal = self.horizontal.saturating_add(4)
            }
            KeyCode::Char('/') => self.search = Some(String::new()),
            KeyCode::Char('n') => self.find(false),
            KeyCode::Char('N') => self.find(true),
            KeyCode::Char('r') => self.open_editor(EditTarget::Review)?,
            KeyCode::Char('c') => self.new_comment()?,
            KeyCode::Char('e') | KeyCode::Enter if self.focus == Focus::Drafts => {
                let target = if self.selected_draft == 0 {
                    EditTarget::Review
                } else {
                    EditTarget::Inline(
                        self.draft
                            .as_ref()
                            .context("draft unavailable")?
                            .comments
                            .get(self.selected_draft - 1)
                            .context("no comment")?
                            .id,
                    )
                };
                self.open_editor(target)?;
            }
            KeyCode::Char(' ') if self.focus == Focus::Drafts && self.selected_draft > 0 => {
                let draft = self.draft.as_mut().context("draft unavailable")?;
                ensure!(
                    !matches!(draft.submission, SubmissionState::Uncertain { .. }),
                    "previous send uncertain"
                );
                let comment = draft
                    .comments
                    .get_mut(self.selected_draft - 1)
                    .context("no comment")?;
                ensure!(
                    !comment.body.trim().is_empty(),
                    "empty comment cannot be staged"
                );
                comment.staged = !comment.staged;
                self.unsaved = true;
                self.save()?;
            }
            KeyCode::Char('s') => {
                ensure!(!self.unsaved, "save/export first");
                let request = self
                    .draft
                    .as_ref()
                    .context("draft unavailable")?
                    .prepare(self.pr.as_ref().context("no PR")?, ReviewDecision::Comment);
                let request = request?;
                self.review_dialog = Some(ReviewDialog { request, scroll: 0 });
            }
            KeyCode::Char('A') => {
                let request = self
                    .draft
                    .as_ref()
                    .context("draft unavailable")?
                    .prepare(self.pr.as_ref().context("no PR")?, ReviewDecision::Approve)?;
                self.review_dialog = Some(ReviewDialog { request, scroll: 0 });
            }
            KeyCode::Char('x') => self.export()?,
            _ => {}
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "../tests/unit/app.rs"]
mod tests;
