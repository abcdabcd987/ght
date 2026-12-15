//! Owned workflow state. Network effects are returned to the native driver.
use crate::{
    demo,
    document::{self, DocRow},
    domain::*,
    drafts::*,
    preferences::{DiffLayout, Preferences},
    sidebar,
    theme::{self, Theme},
};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::io::Write;
use tui_textarea::{TextArea, WrapMode};
mod ci;
pub mod conversation;
mod navigation;
mod theme_picker;
pub use theme_picker::{ThemePicker, ThemeSection};

pub const IDLE_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
pub const ACTIVE_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkerActivity {
    pub api_job: bool,
    pub local_worker: bool,
    pub ci_worker: bool,
    pub stack_worker: bool,
    pub picture_worker: bool,
    pub web_worker: bool,
}
impl WorkerActivity {
    pub fn any(self) -> bool {
        self.api_job
            || self.local_worker
            || self.ci_worker
            || self.stack_worker
            || self.web_worker
            || self.picture_worker
    }
}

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
    pub anchor: Option<LineAnchor>,
    /// A projection hint only; never a source/publication coordinate.
    pub row: Option<usize>,
    pub decision: ReviewDecision,
    pub review_focus: ReviewFocus,
}

/// All comment composers keep logical text intact and share soft-wrap behavior.
pub(crate) fn editor_text(body: &str) -> TextArea<'static> {
    let mut text = TextArea::from(body.split('\n').map(str::to_owned).collect::<Vec<_>>());
    text.set_wrap_mode(WrapMode::WordOrGlyph);
    text
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewFocus {
    Message,
    Decision,
    Preview,
    Cancel,
}
pub enum Effect {
    Navigate(Target),
    List,
    Load(u64),
    Submit(ReviewRequest),
    Conversation(crate::conversation::Operation),
}
pub enum Response {
    Navigated {
        target: Target,
        opened: crate::navigation::Opened,
    },
    List(Vec<PrSummary>),
    Header(PullRequest),
    Loaded(PullRequest),
    Discussion(crate::github::DiscussionUpdate),
    Submitted(Submission),
    ConversationSubmitted {
        operation: crate::conversation::Operation,
        receipt: crate::conversation::Receipt,
    },
}
pub struct ReviewDialog {
    pub request: ReviewRequest,
    pub scroll: usize,
    pub excluded: usize,
}

pub struct App {
    pub pictures: crate::pictures::Layout,
    pub navigation: crate::navigation::State,
    pub stack: crate::stack::State,
    pub selection: crate::selection::State,
    pub web_summary: crate::web_summary::State,
    pub ci: crate::ci::State,
    pub ci_standalone: Option<crate::ci::Standalone>,
    pub(crate) ci_cache: crate::ui::ci::Cache,
    pub conversation: conversation::State,
    pub folded: std::collections::BTreeSet<String>,
    pub progress: Option<crate::progress::Progress>,
    pub progress_error: Option<String>,
    pub local: crate::reading::LocalState,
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
    pub(crate) projection_generation: u64,
    pub cursor: usize,
    pub content_view: crate::viewport::Scroll,
    pub sidebar_view: crate::viewport::Scroll,
    pub draft_view: crate::viewport::Scroll,
    pub list_view: crate::viewport::Scroll,
    pub horizontal: usize,
    pub sidebar_horizontal: usize,
    pub horizontal_limit: usize,
    pub sidebar_horizontal_limit: usize,
    pub sidebar_width_limit: u16,
    pub row_width: usize,
    pub full_row_width: usize,
    pub paint_colors: theme::PaintColors,
    syntax: crate::syntax::Syntax,
    syntax_priority_key: Option<(u64, usize, usize, usize)>,
    pub selected_draft: usize,
    pub draft_preview_scroll: usize,
    pub draft: Option<ReviewDraft>,
    pub editor: Option<Editor>,
    pub review_dialog: Option<ReviewDialog>,
    pub search: Option<String>,
    pub last_search: String,
    pub help: bool,
    pub help_page: usize,
    pub help_scroll: usize,
    pub diagnostics: Option<usize>,
    pub menu: Option<crate::menu::Menu>,
    pub status: String,
    pub busy: bool,
    pub generation: u64,
    pub unsaved: bool,
    pub draft_error: Option<String>,
    exported_draft: Option<(Vec<u8>, std::path::PathBuf)>,
    pub quit: bool,
    pub input_suspended: bool,
    pub prefs: Preferences,
    pub themes: Vec<Theme>,
    pub theme_index: usize,
    pub theme_picker: Option<ThemePicker>,
    pub view_error: Option<String>,
    pub side: Side,
    pub sidebar_entries: Vec<sidebar::Entry>,
    pub sidebar_cursor: usize,
    pub collapsed: std::collections::BTreeSet<String>,
    pub resizing_sidebar: bool,
    pub pointer: Option<(u16, u16)>,
    pub diff_pending: bool,
    retry_load: Option<u64>,
    content_width: usize,
    store: DraftStore,
}

impl App {
    pub fn new(repo: Repo, account: String, demo: bool, store: DraftStore) -> Self {
        let (mut prefs, mut view_error) = match Preferences::load(store.root()) {
            Ok(p) => (p, None),
            Err(e) => (Preferences::default(), Some(e.to_string())),
        };
        let themes = theme::catalog();
        let theme_index = match theme::resolve(&themes, &prefs.theme) {
            Ok(i) => i,
            Err(e) => {
                view_error = Some(e.to_string());
                prefs.theme = "github-dark-default".into();
                theme::resolve(&themes, &prefs.theme).unwrap()
            }
        };
        Self {
            pictures: Default::default(),
            navigation: crate::navigation::State {
                url_transport: true,
                ..Default::default()
            },
            stack: Default::default(),
            ci: Default::default(),
            selection: Default::default(),
            web_summary: Default::default(),
            ci_standalone: None,
            ci_cache: Default::default(),
            conversation: Default::default(),
            folded: Default::default(),
            progress: None,
            progress_error: None,
            local: Default::default(),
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
            projection_generation: 0,
            cursor: 0,
            content_view: crate::viewport::Scroll {
                trailing_space: true,
                ..Default::default()
            },
            sidebar_view: Default::default(),
            draft_view: Default::default(),
            list_view: Default::default(),
            horizontal: 0,
            sidebar_horizontal: 0,
            horizontal_limit: 0,
            sidebar_horizontal_limit: 0,
            sidebar_width_limit: 200,
            row_width: 0,
            full_row_width: 0,
            paint_colors: Default::default(),
            syntax: Default::default(),
            syntax_priority_key: None,
            selected_draft: 0,
            draft_preview_scroll: 0,
            draft: None,
            editor: None,
            review_dialog: None,
            search: None,
            last_search: String::new(),
            help: false,
            help_page: 0,
            help_scroll: 0,
            diagnostics: None,
            menu: None,
            status: "Ready".into(),
            busy: false,
            generation: 0,
            unsaved: false,
            draft_error: None,
            exported_draft: None,
            quit: false,
            input_suspended: false,
            retry_load: None,
            content_width: 88,
            prefs,
            themes,
            theme_index,
            view_error,
            theme_picker: None,
            side: Side::Right,
            sidebar_entries: Vec::new(),
            sidebar_cursor: 0,
            collapsed: Default::default(),
            resizing_sidebar: false,
            pointer: None,
            diff_pending: false,
        }
    }
    pub fn state_path(&self) -> String {
        self.store.root().display().to_string()
    }
    pub fn begin(&mut self, effect: &Effect) -> u64 {
        self.generation += 1;
        self.busy = true;
        match effect {
            Effect::Navigate(_) => self.interrupt_pr_read(),
            Effect::List => self.retry_load = None,
            Effect::Load(n) => self.retry_load = Some(*n),
            Effect::Submit(_) | Effect::Conversation(_) => {}
        }
        self.status = match effect {
            Effect::Navigate(target) => format!("Opening {}… Esc cancels", target.repo),
            Effect::List => "Loading open PRs… q quits".into(),
            Effect::Load(n) => format!("Loading PR #{n}… discussion follows the diff · q quits"),
            Effect::Submit(_) => {
                "Sending review… intent saved; do not retry an uncertain outcome".into()
            }
            Effect::Conversation(_) => {
                "Sending conversation action… intent saved; no automatic retry".into()
            }
        };
        self.generation
    }
    pub fn demo_response(&self, effect: &Effect) -> Result<Response> {
        Ok(match effect {
            Effect::Navigate(target) => Response::Navigated {
                target: target.clone(),
                opened: if let Some(actions) = target.actions {
                    let (run, job) = demo::ci_entry(actions)?;
                    crate::navigation::Opened::Actions(Box::new(run), job)
                } else if let Some(number) = target.pr {
                    crate::navigation::Opened::Pr(Box::new(demo::pull_request_at(
                        &target.repo,
                        number,
                    )))
                } else {
                    crate::navigation::Opened::List(vec![
                        demo::pull_request_at(&target.repo, 42).summary,
                    ])
                },
            },
            Effect::List => Response::List(vec![demo::pull_request_at(&self.repo, 42).summary]),
            Effect::Load(number) => Response::Loaded(demo::pull_request_at(&self.repo, *number)),
            Effect::Submit(_) | Effect::Conversation(_) => anyhow::bail!("demo cannot publish"),
        })
    }
    pub fn receive(&mut self, generation: u64, response: Result<Response, String>) {
        if generation != self.generation {
            return;
        }
        self.busy = false;
        match response {
            Ok(Response::Navigated { target, opened }) => {
                if let Err(e) = self.install_destination(target, opened) {
                    // The staged reader may already have queued diff/discussion.
                    // Reject those too if the transactional context switch fails.
                    self.generation += 1;
                    self.busy = false;
                    self.navigation.pending = None;
                    if let Some(dialog) = &mut self.navigation.dialog {
                        dialog.error = Some(e.to_string());
                    }
                    self.status = e.to_string();
                }
            }
            Ok(Response::ConversationSubmitted { operation, receipt }) => {
                self.conversation_received(operation, receipt)
            }
            Err(e) => {
                if self.navigation.pending.take().is_some() {
                    if let Some(dialog) = &mut self.navigation.dialog {
                        dialog.error = Some(e.clone());
                    }
                    self.navigation.returning = false;
                    self.status = format!("Could not open destination: {e}");
                    return;
                }
                if self.diff_pending
                    && let Some(pr) = &mut self.pr
                    && pr.discussion_state == DiscussionState::Loading
                {
                    pr.discussion_state = DiscussionState::Partial;
                    pr.warnings.push("discussion unavailable: diff acquisition failed before comments were requested; Ctrl+r retries".into());
                    self.rebuild_sidebar();
                    self.rebuild_rows();
                }
                self.status = if self.conversation.dialog.is_some() && self.conversation.uncertain()
                {
                    format!(
                        "Conversation outcome uncertain: {e} · inspect GitHub; no automatic retry"
                    )
                } else {
                    format!("Error: {e} · Ctrl+r retry · x export drafts")
                }
            }
            Ok(Response::Header(pr)) => {
                // A refresh never swaps a validated diff for an incomplete header.
                if self
                    .pr
                    .as_ref()
                    .is_none_or(|old| old.summary.number != pr.summary.number)
                    && !self.unsaved
                    && self.editor.is_none()
                    && !self.conversation.active()
                    && !self.conversation.unsaved
                {
                    self.receive(generation, Ok(Response::Loaded(pr)));
                    self.diff_pending = true;
                    self.status =
                        "Description ready · fetching and validating diff… q quits".into();
                }
                if self
                    .pr
                    .as_ref()
                    .is_some_and(|old| old.summary.number == self.retry_load.unwrap_or(0))
                {
                    self.page = Page::Review;
                }
                self.busy = true;
            }
            Ok(Response::Discussion(update)) => {
                if self.pr.as_ref().is_none_or(|pr| {
                    pr.summary.number != update.number
                        || pr.summary.head_sha != update.head_sha
                        || pr.base_sha != update.base_sha
                }) {
                    return;
                }
                self.reset_transient_activity();
                if let Some(pr) = &mut self.pr
                    && pr.summary.number == update.number
                    && pr.summary.head_sha == update.head_sha
                    && pr.base_sha == update.base_sha
                {
                    pr.discussion = update.entries;
                    pr.discussion_state = if update.warnings.is_empty() {
                        DiscussionState::Complete
                    } else {
                        DiscussionState::Partial
                    };
                    pr.warnings.extend(update.warnings);
                    self.rebuild_sidebar();
                    self.rebuild_rows();
                    if !self.unsaved
                        && self.editor.is_none()
                        && self.draft_error.is_none()
                        && !self.conversation.active()
                        && !self.conversation.unsaved
                    {
                        self.status = "Diff and available discussion loaded · ? controls".into();
                    }
                }
            }
            Ok(Response::List(prs)) => {
                self.prs = prs;
                self.selected_pr = self.selected_pr.min(self.prs.len().saturating_sub(1));
                self.page = Page::List;
                self.status = format!(
                    "{} open PRs loaded (first 100) · Enter opens",
                    self.prs.len()
                );
            }
            Ok(Response::Loaded(mut pr)) => {
                // Refresh is not permission to overwrite an active or unsaved editor.
                if self.unsaved
                    || self.editor.is_some()
                    || self.review_dialog.is_some()
                    || self.conversation.active()
                    || self.conversation.unsaved
                {
                    self.status="Refresh finished but was not applied: finish/save or export your editor first.".into();
                    return;
                }
                let same = self
                    .pr
                    .as_ref()
                    .is_some_and(|old| old.summary.number == pr.summary.number);
                let selected_inline = if same {
                    self.selected_inline_id()
                } else {
                    None
                };
                let old_focus = self.focus;
                let same_comparison = self.pr.as_ref().is_some_and(|old| {
                    same && old.base_sha == pr.base_sha
                        && old.summary.head_sha == pr.summary.head_sha
                });
                if same_comparison
                    && pr.discussion_state == DiscussionState::Loading
                    && pr.discussion.is_empty()
                {
                    // Keep current reading identity through progressive refresh,
                    // not a pending jump that could steal subsequent navigation.
                    pr.discussion = self.pr.as_ref().unwrap().discussion.clone();
                } else {
                    self.reset_transient_activity();
                }
                if same_comparison {
                    pr.ci = self.pr.as_ref().unwrap().ci.clone();
                }
                if self.pr.as_ref().is_none_or(|old| {
                    old.summary.number != pr.summary.number
                        || old.summary.head_sha != pr.summary.head_sha
                        || old.base_sha != pr.base_sha
                }) {
                    self.local.reset();
                    self.folded.clear();
                }
                if !same {
                    self.file = 0;
                    self.cursor = 0;
                    self.sidebar_cursor = 0;
                    self.collapsed.clear();
                    self.content_view.top = 0;
                    self.sidebar_view.top = 0;
                }
                self.file = self.file.min(pr.files.len().saturating_sub(1));
                let number = pr.summary.number;
                let head = pr.summary.head_sha.clone();
                let base = pr.base_sha.clone();
                self.pr = Some(pr);
                match crate::progress::Progress::load(
                    self.store.root(),
                    &self.repo,
                    self.pr.as_ref().unwrap(),
                ) {
                    Ok(progress) => {
                        self.progress = Some(progress);
                        self.progress_error = None;
                    }
                    Err(e) => {
                        self.progress = None;
                        self.progress_error = Some(e.to_string());
                    }
                }
                self.syntax.clear();
                self.page = Page::Review;
                self.focus = if same { old_focus } else { Focus::Content };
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
                self.load_conversation(number);
                self.restore_draft_selection(selected_inline);
                self.diff_pending = false;
                self.local.revision += 1;
                self.local.needs_recovery = true;
                self.local.qualified = false;
                self.rebuild_sidebar();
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
                    "Loaded · d changes · r review · s finish review".into()
                };
            }
            Ok(Response::Submitted(receipt)) => {
                let selected_inline = self.selected_inline_id();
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
                    self.restore_draft_selection(selected_inline);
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
    fn selected_inline_id(&self) -> Option<u64> {
        self.selected_draft
            .checked_sub(1)
            .and_then(|i| self.draft.as_ref()?.comments.get(i))
            .map(|c| c.id)
    }
    fn restore_draft_selection(&mut self, id: Option<u64>) {
        self.selected_draft = id
            .and_then(|id| {
                self.draft
                    .as_ref()?
                    .comments
                    .iter()
                    .position(|c| c.id == id)
            })
            .map_or(0, |i| i + 1);
        self.draft_preview_scroll = 0;
        self.draft_view.reveal(
            self.selected_draft,
            self.draft.as_ref().map_or(1, |d| d.comments.len() + 1),
        );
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
        ensure!(
            !self.diff_pending,
            "Wait for the validated diff before editing a review"
        );
        let draft = self
            .draft
            .as_ref()
            .context("draft store unavailable; see error and preserve existing file")?;
        ensure!(
            !matches!(draft.submission, SubmissionState::Uncertain { .. }),
            "previous send uncertain; drafts locked against accidental resend/edit; x exports"
        );
        let (body, anchor) = match target {
            EditTarget::Review => (draft.review_body.clone(), None),
            EditTarget::Inline(id) => {
                let comment = draft
                    .comments
                    .iter()
                    .find(|c| c.id == id)
                    .context("comment missing")?;
                (comment.body.clone(), Some(comment.anchor.clone()))
            }
        };
        if let Some(anchor) = &anchor
            && let Some(pr) = &self.pr
            && pr.allows_review_anchor(anchor)
            && let Some(file) = pr.files.iter().position(|f| f.path == anchor.path())
        {
            let changed_file = self.file != file;
            self.file = file;
            let path = anchor.path();
            self.collapsed
                .retain(|parent| !path.starts_with(&format!("{parent}/")));
            self.rebuild_sidebar();
            if let Some(i) = self
                .sidebar_entries
                .iter()
                .position(|e| e.file() == Some(file))
            {
                self.sidebar_cursor = i;
                sidebar::reveal(&self.sidebar_entries, i, &mut self.sidebar_view);
            }
            let unfolded = self.folded.remove(anchor.path());
            if unfolded || (changed_file && !self.prefs.all_files) {
                self.rebuild_rows();
            }
            if let Some(row) = self.rows.iter().position(|r| r.contains_anchor(anchor)) {
                self.cursor = row;
                self.side = anchor.side();
                self.focus = Focus::Content;
                self.content_view.reveal(row, self.rows.len());
            }
        }
        let text = editor_text(&body);
        self.editor = Some(Editor {
            target,
            text,
            anchor,
            row: None,
            decision: ReviewDecision::Comment,
            review_focus: ReviewFocus::Message,
        });
        self.locate_editor();
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.anchor.is_some() && e.row.is_none())
        {
            self.status = "Detached draft: exact API source unavailable or outdated; text retained. Publication is still validated.".into();
        }
        Ok(())
    }
    fn locate_editor(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.row = editor
                .anchor
                .as_ref()
                .filter(|a| {
                    self.pr
                        .as_ref()
                        .is_some_and(|pr| pr.allows_review_anchor(a))
                })
                .and_then(|a| self.rows.iter().position(|r| r.contains_anchor(a)));
        }
    }
    fn preview_edited_review(&mut self) -> Result<()> {
        let decision = self
            .editor
            .as_ref()
            .context("No review composition")?
            .decision;
        self.sync_editor(false)?;
        let draft = self.draft.as_ref().context("Draft unavailable")?;
        let request = draft.prepare(self.pr.as_ref().context("No PR")?, decision)?;
        let excluded = draft.comments.iter().filter(|c| !c.staged).count();
        self.review_dialog = Some(ReviewDialog {
            request,
            scroll: 0,
            excluded,
        });
        self.editor = None;
        self.status = "Exact review preview · not sent".into();
        Ok(())
    }
    pub fn can_comment(&self) -> bool {
        self.comment_anchor().is_ok()
    }
    fn comment_anchor(&self) -> Result<LineAnchor> {
        ensure!(self.focus == Focus::Content, "focus the diff first (Tab)");
        ensure!(
            self.content_view.contains(self.cursor),
            "Selected source is off-screen; z reveals it before commenting"
        );
        self.comment_anchor_at(self.cursor, self.side)
    }
    pub(crate) fn comment_anchor_at(&self, index: usize, side: Side) -> Result<LineAnchor> {
        ensure!(
            !self.diff_pending,
            "Wait for the validated diff before editing a review"
        );
        let anchor = self
            .rows
            .get(index)
            .and_then(|r| r.selected_anchor(self.prefs.layout, side))
            .cloned()
            .context("select a source line in the diff; d jumps there")?;
        ensure!(
            self.pr
                .as_ref()
                .is_some_and(|pr| pr.allows_review_anchor(&anchor)),
            "Local Git source is read-only for inline review publication; choose an original API patch line"
        );
        let draft = self.draft.as_ref().context("draft store unavailable")?;
        ensure!(
            !matches!(draft.submission, SubmissionState::Uncertain { .. }),
            "previous send uncertain; x exports"
        );
        Ok(anchor)
    }
    fn new_comment(&mut self) -> Result<()> {
        let anchor = self.comment_anchor()?;
        let draft = self.draft.as_mut().context("draft store unavailable")?;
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
        let rows = self
            .pr
            .as_ref()
            .map(|pr| {
                document::build_folded(
                    pr,
                    self.file,
                    &self.prefs,
                    self.content_width,
                    &self.themes[self.theme_index],
                    &mut self.syntax,
                    &self.folded,
                )
            })
            .unwrap_or_default();
        let (source, band) = crate::projection::widths(&rows, self.prefs.layout);
        self.install_rows(rows, source, band);
        self.syntax_priority_key = None;
        self.prioritize_visible_syntax();
    }
    pub fn view_spec(&self) -> crate::projection::ViewSpec {
        crate::projection::ViewSpec {
            generation: self.projection_generation,
            selected: self.file,
            prefs: self.prefs.clone(),
            width: self.content_width,
            theme: self.theme().clone(),
            folded: self.folded.clone(),
        }
    }
    fn install_rows(&mut self, mut rows: Vec<DocRow>, source: usize, band: usize) {
        self.pictures.reserve(
            &self.repo,
            self.pr
                .as_ref()
                .filter(|_| self.prefs.markdown)
                .map(|p| &p.summary),
            &mut rows,
        );
        // An intentionally selected empty split half still has a source-backed
        // row identity. Preserve that row, not a numeric offset, without
        // granting an anchor to the selected blank half or changing its side.
        let anchor = self
            .current_anchor()
            .or_else(|| {
                self.rows
                    .get(self.cursor)
                    .and_then(|r| r.left.as_ref().or(r.right.as_ref()).map(|c| &c.anchor))
            })
            .cloned();
        let selected_band = self
            .activity_header(self.cursor)
            .or_else(|| self.rows.get(self.cursor))
            .filter(|r| r.band.is_some())
            .map(|r| (r.band, r.file, r.text.clone()));
        let top_band = self
            .activity_header(self.content_view.top)
            .or_else(|| self.rows.get(self.content_view.top))
            .filter(|r| r.band.is_some())
            .map(|r| (r.band, r.file, r.text.clone()));
        let top_anchor = self
            .rows
            .get(self.content_view.top)
            .and_then(|row| {
                row.anchor
                    .as_ref()
                    .or_else(|| row.left.as_ref().map(|c| &c.anchor))
                    .or_else(|| row.right.as_ref().map(|c| &c.anchor))
            })
            .cloned();
        let missing_activity =
            |landmark: &Option<(Option<document::Band>, Option<usize>, String)>| {
                let (band, _, _) = landmark.as_ref()?;
                let Some(document::Band::Activity(key) | document::Band::Thread(key)) = band else {
                    return None;
                };
                if rows.iter().any(|r| &r.band == band) {
                    return None;
                }
                rows.iter()
                    .position(|r| r.band == Some(document::Band::Activity(*key)))
                    .or_else(|| {
                        rows.iter().position(|r| {
                            r.band == Some(document::Band::Section(document::Section::Discussion))
                        })
                    })
            };
        let lost_selected_activity = missing_activity(&selected_band);
        let lost_top_activity = missing_activity(&top_band);
        self.rows = rows;
        self.row_width = source;
        self.full_row_width = band;
        self.projection_generation += 1;
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
        if let Some(top) = top_anchor
            && let Some(i) = self.rows.iter().position(|r| r.contains_anchor(&top))
        {
            self.content_view.top = i;
        } else if let Some((band, file, text)) = top_band
            && let Some(i) = self.rows.iter().position(|r| {
                r.band == band
                    && r.file == file
                    && (r.text == text
                        || matches!(
                            band,
                            Some(
                                document::Band::File
                                    | document::Band::Section(document::Section::Ci)
                                    | document::Band::Activity(ActivityKey::Remote(..))
                                    | document::Band::Thread(ActivityKey::Remote(..))
                            )
                        ))
            })
        {
            self.content_view.top = i;
        }
        self.content_view
            .resize(self.content_view.height, self.rows.len());
        if let Some(anchor) = anchor
            && let Some(i) = self.rows.iter().position(|r| r.contains_anchor(&anchor))
        {
            self.cursor = i;
        } else if let Some((band, file, text)) = selected_band
            && let Some(i) = self.rows.iter().position(|r| {
                r.band == band
                    && r.file == file
                    && (r.text == text
                        || matches!(
                            band,
                            Some(
                                document::Band::File
                                    | document::Band::Section(document::Section::Ci)
                                    | document::Band::Activity(ActivityKey::Remote(..))
                                    | document::Band::Thread(ActivityKey::Remote(..))
                            )
                        ))
            })
        {
            self.cursor = i;
        }
        if let Some(index) = lost_selected_activity {
            self.cursor = index;
        }
        if let Some(index) = lost_top_activity {
            self.content_view.top = index;
        }
        self.locate_editor();
    }
    pub fn current_anchor(&self) -> Option<&LineAnchor> {
        self.rows
            .get(self.cursor)?
            .selected_anchor(self.prefs.layout, self.side)
    }
    fn visible_file_paths(&self) -> Vec<String> {
        let Some(pr) = &self.pr else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut push_index = |index: usize| {
            if let Some(file) = pr.files.get(index)
                && !out.contains(&file.path)
            {
                out.push(file.path.clone());
            }
        };
        if let Some(index) = self.rows.get(self.cursor).and_then(|r| r.file) {
            push_index(index);
        }
        push_index(self.file);
        let start = self.content_view.top.min(self.rows.len());
        let height = self.content_view.height.max(40);
        let end = start.saturating_add(height).min(self.rows.len());
        for row in &self.rows[start..end] {
            if let Some(index) = row.file {
                push_index(index);
            }
        }
        out
    }
    fn prioritize_visible_syntax(&mut self) {
        if !self.syntax.has_pending() {
            self.syntax_priority_key = None;
            return;
        }
        let key = (
            self.projection_generation,
            self.file,
            self.cursor,
            self.content_view.top,
        );
        if self.syntax_priority_key == Some(key) {
            return;
        }
        self.syntax_priority_key = Some(key);
        let paths = self.visible_file_paths();
        self.syntax.prioritize(&paths);
    }
    pub fn syntax_poll_interval(&self) -> std::time::Duration {
        if self.syntax.has_pending() || self.local.has_pending_syntax() {
            std::time::Duration::from_millis(16)
        } else {
            std::time::Duration::from_millis(50)
        }
    }
    /// Event poll timeout that stays responsive during active background work
    /// and sleeps when the UI and workers are completely idle.
    pub fn poll_timeout(&self, workers: WorkerActivity) -> std::time::Duration {
        let mut timeout = IDLE_POLL_INTERVAL;
        if let Some(ci_delay) = self.ci_next_poll_delay() {
            timeout = timeout.min(ci_delay);
        }
        if workers.any() || self.ci.residency_active() {
            timeout = timeout.min(ACTIVE_POLL_INTERVAL);
        }
        if matches!(self.local.pane, Some(crate::reading::Pane::Waiting(_))) || workers.local_worker
        {
            timeout = timeout.min(self.local.poll_interval());
        }
        if self.syntax.has_pending() || self.local.has_pending_syntax() {
            timeout = timeout.min(self.syntax_poll_interval());
        }
        timeout
    }
    pub fn poll_syntax(&mut self) -> bool {
        let local_changed = self.local.poll_syntax();
        self.prioritize_visible_syntax();
        let changed = self.syntax.poll();
        if changed && let Some(pr) = &self.pr {
            document::recolor(&mut self.rows, pr, &self.syntax);
        }
        changed || local_changed
    }
    pub fn syntax_status(&self) -> Option<&str> {
        self.syntax.status()
    }
    pub fn receive_local(&mut self, event: crate::local_worker::Event) {
        use crate::{
            local_worker::Reply,
            reading::{Pane, SearchPane},
        };
        if !self
            .pr
            .as_ref()
            .is_some_and(|pr| event.snapshot.matches(pr))
        {
            return;
        }
        if event.id != 0 && event.id != self.local.id {
            return;
        }
        if event.revision.is_some_and(|r| r != self.local.revision) {
            return;
        }
        if matches!(&event.result, Ok(Reply::Recovered(revision, _)) if *revision != self.local.revision || self.diff_pending)
        {
            return;
        }
        if event.result.is_ok() {
            self.local.failed = false;
        }
        match event.result {
            Err(error) => {
                self.local.failed = true;
                self.local.details.push(error.clone());
                if event.id > 0 && self.local.pane.is_some() {
                    self.local.pane = Some(Pane::Error(error));
                }
            }
            Ok(Reply::Ready) => {
                self.local.ready = true;
                self.local.failed = false;
                self.local.needs_recovery = true;
            }
            Ok(Reply::Recovered(revision, mut recovery)) => {
                if revision != self.local.revision || self.diff_pending {
                    return;
                }
                let pr = self.pr.as_mut().unwrap();
                let changed = !recovery.files.is_empty();
                for file in recovery.files {
                    if let Some(old) = pr
                        .files
                        .iter_mut()
                        .find(|f| f.path == file.path && f.coverage.is_unavailable())
                    {
                        *old = file;
                    }
                }
                self.local.details = recovery.notes;
                self.local.qualified = true;
                if changed {
                    if let Some(projected) = recovery
                        .projection
                        .take()
                        .filter(|p| p.generation == self.projection_generation)
                    {
                        self.install_rows(
                            projected.rows,
                            projected.source_width,
                            projected.band_width,
                        );
                        let theme = self.theme().clone();
                        let priority = self.visible_file_paths();
                        if let Some(pr) = &self.pr {
                            self.syntax.install_contexts_for_pr(
                                recovery.syntax_contexts,
                                pr,
                                &theme,
                                &priority,
                                self.prefs.all_files,
                            );
                            document::recolor(&mut self.rows, pr, &self.syntax);
                        }
                        self.syntax_priority_key = None;
                        self.prioritize_visible_syntax();
                    } else {
                        self.syntax.set_contexts(recovery.syntax_contexts);
                        self.syntax.clear_colors();
                        self.rebuild_rows();
                    }
                    self.rebuild_sidebar();
                } else if !recovery.syntax_contexts.is_empty() {
                    let theme = self.theme().clone();
                    let priority = self.visible_file_paths();
                    if let Some(pr) = &self.pr {
                        self.syntax.provide_contexts(
                            recovery.syntax_contexts,
                            pr,
                            &theme,
                            &priority,
                        );
                        self.syntax_priority_key = None;
                    }
                }
            }
            Ok(Reply::Document(mut document)) => {
                if document.line.is_none() && self.local.context.is_some() {
                    document.line = self.local.context_cursor;
                }
                let theme = self.theme().clone();
                self.local
                    .show_document(document, self.pr.as_ref().unwrap(), &self.prefs, &theme);
            }
            Ok(Reply::Search(result)) => {
                self.local.pane = Some(Pane::Search(SearchPane {
                    result,
                    selected: 0,
                    view: Default::default(),
                }));
            }
            Ok(Reply::Marked) => {
                self.local.details.push(format!(
                    "Local checkpoint saved at {} (not a GitHub review)",
                    event.snapshot.head.short()
                ));
            }
        }
    }
    fn local_key(&mut self, key: KeyEvent) -> Result<()> {
        use crate::{local_worker::Action, reading::Pane};
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Esc {
            self.local.close();
            return Ok(());
        }
        if ctrl && key.code == KeyCode::Char('g') {
            self.local.control = Some(false);
            self.local.paused = true;
            self.local.close();
            return Ok(());
        }
        let pane = self.local.pane.take().unwrap();
        self.local.pane = match pane {
            Pane::Query(mut query) => {
                match key.code {
                    KeyCode::Enter => {
                        if !self.local.ready {
                            self.local.pane = Some(Pane::Query(query));
                            anyhow::bail!("Git head is not ready; wait for background preparation");
                        }
                        self.local.context = None;
                        self.local.request(
                            Action::Search(query),
                            "Preparing/searching the exact PR head…",
                        );
                        return Ok(());
                    }
                    KeyCode::Backspace => {
                        query.pop();
                    }
                    KeyCode::Char(c) if !ctrl && query.len() < 512 => query.push(c),
                    _ => {}
                }
                Some(Pane::Query(query))
            }
            Pane::Search(mut search) => {
                match key.code {
                    KeyCode::Down | KeyCode::Char('j') => {
                        search.selected =
                            (search.selected + 1).min(search.result.hits.len().saturating_sub(1))
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        search.selected = search.selected.saturating_sub(1)
                    }
                    KeyCode::PageDown => {
                        search.selected =
                            (search.selected + 15).min(search.result.hits.len().saturating_sub(1))
                    }
                    KeyCode::PageUp => search.selected = search.selected.saturating_sub(15),
                    KeyCode::Enter => {
                        if let Some(hit) = search.result.hits.get(search.selected).cloned() {
                            self.local.back = Some(search);
                            self.local
                                .request(Action::Open(hit), "Reading search result…");
                            return Ok(());
                        }
                    }
                    KeyCode::Char('/') => {
                        return {
                            self.local.pane = Some(Pane::Query(search.result.query));
                            Ok(())
                        };
                    }
                    _ => {}
                }
                search
                    .view
                    .reveal(search.selected, search.result.hits.len());
                Some(Pane::Search(search))
            }
            Pane::Document(mut doc) => {
                match key.code {
                    KeyCode::Down | KeyCode::Char('j') => doc.move_by(1),
                    KeyCode::Up | KeyCode::Char('k') => doc.move_by(-1),
                    KeyCode::PageDown => doc.move_by(15),
                    KeyCode::PageUp => doc.move_by(-15),
                    KeyCode::Home | KeyCode::Char('g') => doc.move_by(-isize::MAX),
                    KeyCode::End | KeyCode::Char('G') => doc.move_by(isize::MAX),
                    KeyCode::Char('h') => doc.horizontal = doc.horizontal.saturating_sub(4),
                    KeyCode::Char('l') => {
                        doc.horizontal = (doc.horizontal + 4).min(doc.horizontal_limit)
                    }
                    KeyCode::Char('0') => doc.horizontal = 0,
                    KeyCode::Left => doc.side = Side::Left,
                    KeyCode::Right => doc.side = Side::Right,
                    KeyCode::Char('o' | 'O') => {
                        if let Some((file, size)) = self.local.context.take() {
                            if size == crate::local::ContextSize::Expanded {
                                self.local.context_cursor = doc
                                    .rows
                                    .get(doc.cursor)
                                    .and_then(|r| r.reading_position(doc.layout, doc.side));
                                self.local.context =
                                    Some((file.clone(), crate::local::ContextSize::Full));
                                self.local.request(
                                    Action::Context(file, crate::local::ContextSize::Full),
                                    "Reading complete file comparison…",
                                );
                            } else {
                                self.local.close();
                            }
                            return Ok(());
                        }
                    }
                    KeyCode::Char('c' | 's' | 'A' | 'y') => {
                        self.status =
                            "Local read-only view; Esc returns to canonical PR review".into()
                    }
                    _ => {}
                }
                Some(Pane::Document(doc))
            }
            other => Some(other),
        };
        Ok(())
    }
    pub fn scroll_horizontal(&mut self, amount: isize) {
        let (offset, limit) = if self.focus == Focus::Content {
            (&mut self.horizontal, self.horizontal_limit)
        } else {
            (&mut self.sidebar_horizontal, self.sidebar_horizontal_limit)
        };
        *offset = offset.saturating_add_signed(amount).min(limit);
    }
    pub fn scroll_vertical(&mut self, amount: isize) {
        if self.page == Page::List {
            self.list_view.scroll(amount, self.prs.len());
        } else if self.focus == Focus::Content {
            self.content_view.scroll(amount, self.rows.len());
        } else {
            let len = if self.focus == Focus::Drafts {
                1 + self.draft.as_ref().map_or(0, |d| d.comments.len())
            } else {
                sidebar::row_count(&self.sidebar_entries)
            };
            if self.focus == Focus::Drafts {
                self.draft_view.scroll(amount, len)
            } else {
                self.sidebar_view.scroll(amount, len)
            };
        }
    }
    fn jump_file(&mut self, amount: isize) {
        let files: Vec<_> = self
            .pr
            .as_ref()
            .map(|pr| {
                sidebar::files(&pr.files, self.prefs.tree, &Default::default())
                    .into_iter()
                    .filter_map(|entry| entry.file())
                    .collect()
            })
            .unwrap_or_default();
        if files.is_empty() {
            return;
        }
        let position = files
            .iter()
            .position(|&i| i == self.file)
            .unwrap_or(0)
            .saturating_add_signed(amount)
            .min(files.len() - 1);
        self.file = files[position];
        if let Some(path) = self
            .pr
            .as_ref()
            .and_then(|pr| pr.files.get(self.file))
            .map(|file| &file.path)
        {
            self.collapsed
                .retain(|directory| !path.starts_with(&format!("{directory}/")));
        }
        if !self.prefs.all_files {
            self.rebuild_rows();
        }
        self.rebuild_sidebar();
        self.sidebar_cursor = self
            .sidebar_entries
            .iter()
            .position(|e| e.file() == Some(self.file))
            .unwrap_or(0);
        sidebar::reveal(
            &self.sidebar_entries,
            self.sidebar_cursor,
            &mut self.sidebar_view,
        );
        self.jump_diff();
    }
    fn restore_anchor(&mut self, anchor: Option<LineAnchor>) {
        if let Some(anchor) = anchor
            && let Some(index) = self
                .rows
                .iter()
                .position(|row| row.contains_anchor(&anchor))
        {
            self.cursor = index;
            self.side = anchor.side();
        }
    }
    pub fn theme(&self) -> &Theme {
        &self.themes[self.theme_index]
    }
    pub fn save_preferences(&mut self) -> Result<()> {
        ensure!(
            self.view_error.is_none(),
            "view.json preserved after error; repair it before saving preferences"
        );
        self.prefs.save(self.store.root())
    }
    pub fn set_theme(&mut self, id: &str) -> Result<()> {
        self.theme_index = theme::resolve(&self.themes, id)?;
        self.prefs.theme = self.theme().id.clone();
        self.rebuild_rows();
        self.save_preferences()
    }
    pub fn rebuild_sidebar(&mut self) {
        let top =
            sidebar::entry_at_row(&self.sidebar_entries, self.sidebar_view.top).and_then(|i| {
                let i = (i..self.sidebar_entries.len())
                    .find(|&i| self.sidebar_entries[i].selectable())?;
                Some((
                    self.sidebar_entries[i].target.clone(),
                    self.sidebar_view.top as isize
                        - sidebar::row_range(&self.sidebar_entries, i).start as isize,
                ))
            });
        let selection_visible = sidebar::visible(
            &self.sidebar_entries,
            self.sidebar_cursor,
            self.sidebar_view,
        );
        let target = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .map(|e| e.target.clone());
        self.sidebar_entries = self.pr.as_ref().map_or_else(Vec::new, |pr| {
            sidebar::entries_with_ci(pr, self.prefs.tree, &self.collapsed, self.ci.expanded)
        });
        self.sidebar_cursor = self
            .sidebar_entries
            .iter()
            .position(|e| e.selectable() && Some(&e.target) == target.as_ref())
            .or_else(|| {
                matches!(target, Some(sidebar::Target::Ci(_)))
                    .then(|| {
                        self.sidebar_entries
                            .iter()
                            .position(|e| e.section() == Some(document::Section::Ci))
                    })
                    .flatten()
            })
            .or_else(|| {
                matches!(target, Some(sidebar::Target::Activity(_)))
                    .then(|| {
                        self.sidebar_entries
                            .iter()
                            .position(|e| e.section() == Some(document::Section::Discussion))
                    })
                    .flatten()
            })
            .or_else(|| {
                if self.cursor == 0 && target.is_none() {
                    return Some(0);
                }
                self.sidebar_entries
                    .iter()
                    .position(|e| e.file() == Some(self.file))
            })
            .unwrap_or(0);
        if let Some((target, offset)) = top {
            if let Some(i) = self.sidebar_entries.iter().position(|e| e.target == target) {
                self.sidebar_view.top = sidebar::row_range(&self.sidebar_entries, i)
                    .start
                    .saturating_add_signed(offset.clamp(
                        -1,
                        self.sidebar_entries[i].height().saturating_sub(1) as isize,
                    ));
            } else if matches!(target, sidebar::Target::Activity(_))
                && let Some(i) = self
                    .sidebar_entries
                    .iter()
                    .position(|e| e.section() == Some(document::Section::Discussion))
            {
                self.sidebar_view.top = sidebar::row_range(&self.sidebar_entries, i).start;
            }
        }
        if selection_visible {
            sidebar::reveal(
                &self.sidebar_entries,
                self.sidebar_cursor,
                &mut self.sidebar_view,
            );
        }
    }
    /// Returns false for separators/unpainted rows; callers must not activate
    /// the previously selected item when a hit is rejected.
    pub fn select_sidebar(&mut self, index: usize) -> bool {
        if self
            .sidebar_entries
            .get(index)
            .is_none_or(|entry| !entry.selectable())
        {
            return false;
        }
        self.sidebar_cursor = index;
        if matches!(self.sidebar_entries[index].target, sidebar::Target::Ci(_)) {
            self.jump_section(document::Section::Ci);
            self.sidebar_cursor = index;
            sidebar::reveal(&self.sidebar_entries, index, &mut self.sidebar_view);
            self.focus = Focus::Files;
            return true;
        }
        sidebar::reveal(
            &self.sidebar_entries,
            self.sidebar_cursor,
            &mut self.sidebar_view,
        );
        if let Some(key) = self.sidebar_entries[index].activity() {
            self.jump_activity(key);
            self.focus = Focus::Files;
            return true;
        }
        if let Some(section) = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .and_then(|e| e.section())
        {
            self.jump_section(section);
            self.focus = Focus::Files;
            return true;
        }
        if let Some(file) = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .and_then(|e| e.file())
        {
            self.file = file;
            if !self.prefs.all_files {
                self.rebuild_rows();
            }
            self.jump_diff();
            self.focus = Focus::Files;
        }
        true
    }
    pub fn toggle_directory(&mut self) {
        if let Some(target) = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .map(|e| e.target.clone())
        {
            match target {
                sidebar::Target::Section(document::Section::Ci) => {
                    self.ci.expanded = !self.ci.expanded;
                    self.rebuild_sidebar();
                    return;
                }
                sidebar::Target::Ci(id) => {
                    if let Err(e) = self.open_ci(Some(id)) {
                        self.status = e.to_string();
                    }
                    return;
                }
                _ => {}
            }
        }
        if let Some(key) = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .and_then(|e| e.activity())
        {
            self.jump_activity(key);
            self.focus = Focus::Files;
            return;
        }
        if let Some(section) = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .and_then(|e| e.section())
        {
            self.jump_section(section);
            self.focus = Focus::Files;
            return;
        }
        if let Some(path) = self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .and_then(|e| e.directory().map(str::to_owned))
        {
            if !self.collapsed.remove(&path) {
                self.collapsed.insert(path);
            }
            self.rebuild_sidebar();
        }
    }
    pub fn set_sidebar_width(&mut self, width: u16) {
        self.prefs.sidebar_width = width.clamp(16, 200);
    }
    pub fn resize_sidebar(&mut self, delta: i16) {
        let limit = self.sidebar_width_limit.max(16);
        self.set_sidebar_width(
            self.prefs
                .sidebar_width
                .min(limit)
                .saturating_add_signed(delta)
                .min(limit),
        );
    }
    /// Non-source activity prose belongs to its typed header, not a numeric
    /// screen row. Reprojection may return to that header, never to nearby code.
    fn activity_header(&self, index: usize) -> Option<&DocRow> {
        let row = self.rows.get(index)?;
        if row.file.is_some() {
            return None;
        }
        self.rows[..=index]
            .iter()
            .rev()
            .find(|r| r.band.is_some())
            .filter(|r| {
                matches!(
                    r.band,
                    Some(
                        document::Band::Activity(_)
                            | document::Band::Thread(_)
                            | document::Band::Section(document::Section::Ci)
                    )
                )
            })
    }
    pub(crate) fn active_activity_rows(&self) -> Option<std::ops::Range<usize>> {
        if self.focus == Focus::Files {
            let key = self.sidebar_entries.get(self.sidebar_cursor)?.activity()?;
            return self.activity_range(document::Band::Activity(key));
        }
        if self.focus != Focus::Content || !self.content_view.contains(self.cursor) {
            return None;
        }
        self.activity_header(self.cursor)?;
        let start = self.rows[..=self.cursor]
            .iter()
            .rposition(|r| r.band.is_some())?;
        if !matches!(
            self.rows[start].band,
            Some(document::Band::Activity(_) | document::Band::Thread(_))
        ) {
            return None;
        }
        self.activity_range(self.rows[start].band?)
    }
    pub(crate) fn activity_range(&self, owner: document::Band) -> Option<std::ops::Range<usize>> {
        let start = self.rows.iter().position(|r| r.band == Some(owner))?;
        let end = self
            .rows
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, r)| r.band.is_some() || r.file.is_some())
            .map_or(self.rows.len(), |(i, _)| i);
        Some(start..end)
    }
    fn reset_transient_activity(&mut self) {
        if let Some(editor) = &mut self.conversation.editor
            && matches!(
                editor.owner,
                conversation::ComposerOwner::Comment(
                    document::Band::Activity(ActivityKey::Transient(_))
                        | document::Band::Thread(ActivityKey::Transient(_))
                )
            )
        {
            editor.owner = conversation::ComposerOwner::Detached;
        }
        if sidebar::entry_at_row(&self.sidebar_entries, self.sidebar_view.top).is_some_and(|i| {
            matches!(
                self.sidebar_entries[i].activity(),
                Some(ActivityKey::Transient(_))
            )
        }) && let Some(i) = self
            .sidebar_entries
            .iter()
            .position(|e| e.section() == Some(document::Section::Discussion))
        {
            self.sidebar_view.top = sidebar::row_range(&self.sidebar_entries, i).start;
        }
        let section = self
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Section(document::Section::Discussion)))
            .unwrap_or(0);
        for index in [&mut self.cursor, &mut self.content_view.top] {
            if self.rows.get(*index).is_some_and(|row| row.file.is_none())
                && self
                    .rows
                    .iter()
                    .take(index.saturating_add(1))
                    .rev()
                    .find_map(|r| r.band)
                    .is_some_and(|band| {
                        matches!(
                            band,
                            document::Band::Activity(ActivityKey::Transient(_))
                                | document::Band::Thread(ActivityKey::Transient(_))
                        )
                    })
            {
                *index = section;
            }
        }
        if self
            .sidebar_entries
            .get(self.sidebar_cursor)
            .is_some_and(|e| matches!(e.activity(), Some(ActivityKey::Transient(_))))
        {
            self.sidebar_cursor = self
                .sidebar_entries
                .iter()
                .position(|e| e.section() == Some(document::Section::Discussion))
                .unwrap_or(0);
        }
    }
    pub fn jump_activity(&mut self, key: ActivityKey) {
        if let Some(index) = self
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Activity(key)))
        {
            self.cursor = index;
            self.content_view.top = index;
            self.horizontal = 0;
            self.focus = Focus::Content;
            if let Some(index) = self
                .sidebar_entries
                .iter()
                .position(|e| e.activity() == Some(key))
            {
                self.sidebar_cursor = index;
                sidebar::reveal(&self.sidebar_entries, index, &mut self.sidebar_view);
            }
        }
    }
    pub fn jump_section(&mut self, section: document::Section) {
        if let Some(index) = self
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Section(section)))
        {
            self.cursor = index;
            self.content_view.top = index;
            self.content_view
                .resize(self.content_view.height, self.rows.len());
            self.horizontal = 0;
            self.focus = Focus::Content;
            if let Some(index) = self
                .sidebar_entries
                .iter()
                .position(|e| e.section() == Some(section))
            {
                self.sidebar_cursor = index;
                sidebar::reveal(&self.sidebar_entries, index, &mut self.sidebar_view);
            }
        }
    }
    pub fn select_content(&mut self, index: usize, side: Option<Side>) {
        self.cursor = index.min(self.rows.len().saturating_sub(1));
        self.content_view.reveal(self.cursor, self.rows.len());
        if let Some(side) = side {
            self.side = side;
        }
        if let Some(document::Band::Activity(key) | document::Band::Thread(key)) =
            self.activity_header(self.cursor).and_then(|r| r.band)
            && let Some(i) = self
                .sidebar_entries
                .iter()
                .position(|e| e.activity() == Some(key))
        {
            self.sidebar_cursor = i;
        }
        if let Some(document::Band::Section(section)) =
            self.rows.get(self.cursor).and_then(|r| r.band)
            && let Some(i) = self
                .sidebar_entries
                .iter()
                .position(|e| e.section() == Some(section))
        {
            self.sidebar_cursor = i;
        }
        if let Some(file) = self.rows.get(self.cursor).and_then(|r| r.file) {
            self.file = file;
            if let Some(i) = self
                .sidebar_entries
                .iter()
                .position(|e| e.file() == Some(file))
            {
                self.sidebar_cursor = i;
            }
        }
    }
    fn selected_activity(&self) -> Option<&DiscussionEntry> {
        let key = match self.focus {
            Focus::Files => self.sidebar_entries.get(self.sidebar_cursor)?.activity()?,
            Focus::Content => match self.activity_header(self.cursor)?.band? {
                document::Band::Activity(key) | document::Band::Thread(key) => key,
                _ => return None,
            },
            Focus::Drafts => return None,
        };
        self.pr
            .as_ref()?
            .discussion
            .iter()
            .enumerate()
            .find_map(|(i, e)| (e.key(i) == key).then_some(e))
    }
    fn jump_inline_source(&mut self) -> Result<()> {
        let entry = self
            .selected_activity()
            .context("Select an inline comment")?;
        let DiscussionKind::Inline(location) = &entry.kind else {
            anyhow::bail!("Select an inline comment");
        };
        let pr = self.pr.as_ref().context("No PR loaded")?;
        let anchor = location
            .thread
            .as_ref()
            .and_then(|t| t.anchor(pr))
            .context(
                "Current source unavailable: outdated, unqualified, or outside the loaded diff",
            )?;
        self.file = pr
            .files
            .iter()
            .position(|f| f.path == anchor.path())
            .context("File unavailable")?;
        self.collapsed
            .retain(|parent| !anchor.path().starts_with(&format!("{parent}/")));
        self.rebuild_sidebar();
        self.folded.remove(anchor.path());
        self.rebuild_rows();
        let row = self
            .rows
            .iter()
            .position(|r| r.contains_anchor(&anchor))
            .context("Source unavailable")?;
        self.focus = Focus::Content;
        self.select_content(row, Some(anchor.side()));
        sidebar::reveal(
            &self.sidebar_entries,
            self.sidebar_cursor,
            &mut self.sidebar_view,
        );
        self.content_view.reveal(row, self.rows.len());
        self.horizontal = 0;
        Ok(())
    }
    /// Reflow prose and split comments, retaining typed selection landmarks.
    pub fn set_content_width(&mut self, width: usize) {
        let width = width.max(1);
        if self.content_width == width {
            return;
        }
        self.content_width = width;
        self.rebuild_rows();
    }
    pub fn move_by(&mut self, amount: isize) {
        fn bounded(value: usize, amount: isize, len: usize) -> usize {
            value
                .saturating_add_signed(amount)
                .min(len.saturating_sub(1))
        }
        match self.page {
            Page::List => {
                self.selected_pr = bounded(self.selected_pr, amount, self.prs.len());
                self.list_view.reveal(self.selected_pr, self.prs.len());
            }
            Page::Review => match self.focus {
                Focus::Content => {
                    self.select_content(bounded(self.cursor, amount, self.rows.len()), None)
                }
                Focus::Files => {
                    let selectable: Vec<_> = self
                        .sidebar_entries
                        .iter()
                        .enumerate()
                        .filter_map(|(i, e)| e.selectable().then_some(i))
                        .collect();
                    if !selectable.is_empty() {
                        let current = selectable
                            .iter()
                            .position(|&i| i == self.sidebar_cursor)
                            .unwrap_or(0);
                        self.select_sidebar(selectable[bounded(current, amount, selectable.len())]);
                    }
                }
                Focus::Drafts => {
                    self.draft_preview_scroll = 0;
                    self.selected_draft = bounded(
                        self.selected_draft,
                        amount,
                        self.draft.as_ref().map_or(1, |d| 1 + d.comments.len()),
                    );
                    self.draft_view.reveal(
                        self.selected_draft,
                        self.draft.as_ref().map_or(1, |d| 1 + d.comments.len()),
                    );
                }
            },
        }
    }
    pub fn jump_diff(&mut self) {
        if let Some(index) = self
            .sidebar_entries
            .iter()
            .position(|e| e.file() == Some(self.file))
        {
            self.sidebar_cursor = index;
            sidebar::reveal(&self.sidebar_entries, index, &mut self.sidebar_view);
        }
        self.cursor = self
            .rows
            .iter()
            .position(|r| r.file == Some(self.file) && r.anchor.is_some())
            .or_else(|| self.rows.iter().position(|r| r.file == Some(self.file)))
            .unwrap_or(0);
        if let Some(row) = self.rows.get(self.cursor) {
            self.side = if row.right.is_some() {
                Side::Right
            } else {
                Side::Left
            };
        }
        self.focus = Focus::Content;
        self.content_view.top = self
            .rows
            .iter()
            .position(|r| r.file == Some(self.file) && r.band == Some(document::Band::File))
            .unwrap_or(self.cursor);
    }
    pub fn action_file(&self) -> Option<usize> {
        match self.focus {
            Focus::Files => self
                .sidebar_entries
                .get(self.sidebar_cursor)
                .and_then(|e| e.file()),
            Focus::Content => self.rows.get(self.cursor).and_then(|r| r.file),
            Focus::Drafts => None,
        }
    }
    pub fn reviewed(&self, path: &str) -> bool {
        self.progress
            .as_ref()
            .is_some_and(|p| p.reviewed.contains(path))
    }
    pub fn reviewed_count(&self) -> usize {
        self.pr.as_ref().map_or(0, |pr| {
            pr.files.iter().filter(|f| self.reviewed(&f.path)).count()
        })
    }
    fn toggle_fold(&mut self) -> Result<()> {
        let file = self.action_file().context("Select a file to fold/unfold")?;
        let path = self.pr.as_ref().unwrap().files[file].path.clone();
        if !self.folded.remove(&path) {
            self.folded.insert(path);
        }
        self.rebuild_rows();
        if let Some(row) = self
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::File) && r.file == Some(file))
        {
            self.cursor = row;
            self.content_view.reveal(row, self.rows.len());
        }
        Ok(())
    }
    fn toggle_reviewed(&mut self) -> Result<()> {
        let file = self
            .action_file()
            .context("Select a file to mark locally reviewed")?;
        ensure!(
            self.progress_error.is_none(),
            "Local review progress blocked: {}",
            self.progress_error.as_deref().unwrap_or("")
        );
        let pr = self.pr.as_ref().unwrap();
        let path = &pr.files[file].path;
        let candidate = self
            .progress
            .clone()
            .context("Local review progress unavailable")?;
        let marked = !candidate.reviewed.contains(path);
        let candidate = candidate
            .set_reviewed(
                self.store.root(),
                &self.repo,
                pr.summary.number,
                path,
                marked,
            )
            .context("Could not save local review progress; marker unchanged")?;
        self.progress = Some(candidate);
        self.status = if marked {
            "Marked locally reviewed; no GitHub review was sent."
        } else {
            "Local reviewed marker removed."
        }
        .into();
        Ok(())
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
                self.select_content(index, None);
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
        let directory = self.store.root().join("recovery");
        std::fs::create_dir_all(&directory)?;
        let mut file = tempfile::Builder::new()
            .prefix("ght-review-")
            .suffix(".json")
            .tempfile_in(&directory)?;
        let snapshot = serde_json::to_vec_pretty(draft)?;
        file.write_all(&snapshot)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        let (_, path) = file.keep()?;
        #[cfg(unix)]
        for parent in [&directory, self.store.root()] {
            std::fs::File::open(parent)?.sync_all()?;
        }
        self.status = format!("Exported private draft recovery file: {}", path.display());
        self.exported_draft = Some((snapshot, path));
        Ok(())
    }
    fn reload_exported_draft(&mut self) -> Result<()> {
        let draft = self.draft.as_ref().context("no loaded draft")?;
        let (snapshot, path) = self.exported_draft.as_ref().context(
            "Export the latest text first (Ctrl+x in editor / x outside), then Ctrl+r reloads the saved draft"
        )?;
        ensure!(
            serde_json::to_vec_pretty(draft)? == *snapshot,
            "Text changed since export; export again before reloading"
        );
        ensure!(
            std::fs::read(path)?.strip_suffix(b"\n") == Some(snapshot.as_slice()),
            "Recovery export changed or is missing; export again before reloading"
        );
        let pr = self.pr.as_ref().context("no loaded PR")?;
        let next = self
            .store
            .load(&self.repo, pr.summary.number)?
            .unwrap_or_else(|| ReviewDraft::new(pr.summary.head_sha.clone(), pr.base_sha.clone()));
        let selected = self.selected_inline_id();
        self.status = format!(
            "Reloaded saved draft; your prior text is preserved in {}",
            path.display()
        );
        self.draft = Some(next);
        self.editor = None;
        self.review_dialog = None;
        self.unsaved = false;
        self.restore_draft_selection(selected);
        self.exported_draft = None;
        Ok(())
    }
    pub fn paste(&mut self, text: &str) {
        if self.selection.active() {
            return;
        }
        if self.navigation.dialog.is_some() && !self.input_suspended {
            self.navigation_paste(text);
            return;
        }
        if self.stack.popup {
            return;
        }
        // No secret paste field is offered by the consent dialog. In particular,
        // never deliver a paste to an editor behind this modal.
        if self.web_summary.dialog.is_some() {
            return;
        }
        if self.input_suspended || self.ci.view.is_some() {
            return;
        }
        if self.conversation.active() {
            if let Some(editor) = &mut self.conversation.editor {
                editor.text.insert_str(safe_text(text));
                if let Err(e) = self.sync_conversation() {
                    self.status = format!("Reply SAVE FAILED: {e}");
                }
            }
            return;
        }
        if let Some(editor) = &mut self.editor {
            if editor.target == EditTarget::Review && editor.review_focus != ReviewFocus::Message {
                return;
            }
            editor.text.insert_str(safe_text(text));
            if let Err(e) = self.sync_editor(false) {
                self.status = format!("SAVE FAILED: {e} · text remains in editor");
            }
        } else if let Some(search) = &mut self.search {
            search.push_str(&safe_text(text).replace('\n', " "));
        } else if let Some(crate::reading::Pane::Query(query)) = &mut self.local.pane {
            query.push_str(&safe_text(text).replace('\n', " "));
        }
    }
    pub fn key(&mut self, key: KeyEvent) -> Option<Effect> {
        if crate::selection::key(self, key) {
            return None;
        }
        match self.handle_key(key) {
            Ok(effect) => effect,
            Err(e) => {
                self.status = format!("{e:#}");
                None
            }
        }
    }
    fn handle_key(&mut self, key: KeyEvent) -> Result<Option<Effect>> {
        if (self.navigation.dialog.is_some() || self.stack.popup) && !self.input_suspended {
            return self.navigation_key(key);
        }
        if crate::navigation::available(self) && key.kind == crossterm::event::KeyEventKind::Press {
            if key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('o') {
                self.navigation.dialog = Some(Default::default());
                return Ok(None);
            }
            if key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('k') {
                ensure!(
                    self.pr.is_some() && self.page == Page::Review && self.ci_standalone.is_none(),
                    "Open a PR to navigate its stack"
                );
                self.stack.popup = true;
                return Ok(None);
            }
            if key.modifiers == KeyModifiers::ALT && key.code == KeyCode::Left {
                let target = self
                    .navigation
                    .history
                    .last()
                    .cloned()
                    .context("No earlier destination")?;
                let result = self.open_target(target)?;
                self.navigation.returning = true;
                return Ok(result);
            }
        }
        if self.web_summary.dialog.is_some() {
            self.web_summary_key(key);
            return Ok(None);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.ci.view.is_some()
            && !self.help
            && self.theme_picker.is_none()
            && self.diagnostics.is_none()
        {
            self.ci_key(key)?;
            return Ok(None);
        }
        if self.conversation.active() {
            return self.conversation_key(key);
        }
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
            let overall = self
                .editor
                .as_ref()
                .is_some_and(|e| e.target == EditTarget::Review);
            if ctrl && key.code == KeyCode::Char('r') && self.unsaved {
                self.reload_exported_draft()?;
            } else if key.code == KeyCode::Esc {
                self.sync_editor(false)?;
                self.editor = None;
                self.status = "Draft saved · D drafts · s finish review".into();
            } else if ctrl && key.code == KeyCode::Char('s') {
                if overall {
                    self.preview_edited_review()?;
                } else {
                    self.sync_editor(true)?;
                    self.editor = None;
                    self.status = "Saved / inline comment staged · s finish review".into();
                }
            } else if ctrl && key.code == KeyCode::Char('x') {
                self.export()?;
            } else if overall && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                let editor = self.editor.as_mut().unwrap();
                let choices = [
                    ReviewFocus::Message,
                    ReviewFocus::Decision,
                    ReviewFocus::Preview,
                    ReviewFocus::Cancel,
                ];
                let index = choices
                    .iter()
                    .position(|f| *f == editor.review_focus)
                    .unwrap();
                editor.review_focus =
                    choices[(index + if key.code == KeyCode::BackTab { 3 } else { 1 }) % 4];
            } else if overall && self.editor.as_ref().unwrap().review_focus != ReviewFocus::Message
            {
                let focus = self.editor.as_ref().unwrap().review_focus;
                match (focus, key.code) {
                    (
                        ReviewFocus::Decision,
                        KeyCode::Down | KeyCode::Up | KeyCode::Left | KeyCode::Right,
                    ) => {
                        let choices = [
                            ReviewDecision::Comment,
                            ReviewDecision::Approve,
                            ReviewDecision::RequestChanges,
                        ];
                        let editor = self.editor.as_mut().unwrap();
                        let i = choices.iter().position(|d| *d == editor.decision).unwrap();
                        editor.decision =
                            choices[(i + if matches!(key.code, KeyCode::Up | KeyCode::Left) {
                                2
                            } else {
                                1
                            }) % 3];
                    }
                    (ReviewFocus::Decision, KeyCode::Enter | KeyCode::Char(' ')) => {
                        self.editor.as_mut().unwrap().review_focus = ReviewFocus::Preview
                    }
                    (ReviewFocus::Preview, KeyCode::Enter | KeyCode::Char(' ')) => {
                        self.preview_edited_review()?
                    }
                    (ReviewFocus::Cancel, KeyCode::Enter | KeyCode::Char(' ')) => {
                        self.sync_editor(false)?;
                        self.editor = None;
                        self.status = "Review draft saved · nothing sent".into();
                    }
                    _ => {}
                }
            } else {
                self.editor.as_mut().unwrap().text.input(key);
                self.sync_editor(false)?;
            }
            return Ok(None);
        }
        if let Some(scroll) = &mut self.diagnostics {
            match key.code {
                KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
                KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                KeyCode::PageDown => *scroll = scroll.saturating_add(10),
                KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                _ => self.diagnostics = None,
            }
            return Ok(None);
        }
        if self.help {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?' | 'q') => self.help = false,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.help_scroll = self.help_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.help_scroll = self.help_scroll.saturating_sub(1)
                }
                KeyCode::PageDown => self.help_scroll = self.help_scroll.saturating_add(10),
                KeyCode::PageUp => self.help_scroll = self.help_scroll.saturating_sub(10),
                KeyCode::Home => self.help_scroll = 0,
                KeyCode::End => self.help_scroll = usize::MAX,
                KeyCode::Left | KeyCode::BackTab => {
                    self.help_page = (self.help_page + 3) % 4;
                    self.help_scroll = 0;
                }
                KeyCode::Right | KeyCode::Tab => {
                    self.help_page = (self.help_page + 1) % 4;
                    self.help_scroll = 0;
                }
                KeyCode::Char(c @ '1'..='4') => {
                    self.help_page = (c as u8 - b'1') as usize;
                    self.help_scroll = 0;
                }
                _ => {}
            }
            return Ok(None);
        }
        if let Some(picker) = &mut self.theme_picker {
            match key.code {
                KeyCode::Esc => {
                    self.theme_index = picker.initial;
                    self.theme_picker = None;
                    self.rebuild_rows();
                }
                KeyCode::Enter => {
                    self.theme_index = picker.selected;
                    self.prefs.theme = self.theme().id.clone();
                    self.theme_picker = None;
                    self.rebuild_rows();
                    self.save_preferences()?;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    picker.move_by(&self.themes, 1);
                    self.theme_index = picker.selected;
                    self.rebuild_rows();
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    picker.move_by(&self.themes, -1);
                    self.theme_index = picker.selected;
                    self.rebuild_rows();
                }
                KeyCode::Left | KeyCode::Right => {
                    picker.switch(
                        &self.themes,
                        if key.code == KeyCode::Left {
                            ThemeSection::Light
                        } else {
                            ThemeSection::Dark
                        },
                    );
                    self.theme_index = picker.selected;
                    self.rebuild_rows();
                }
                KeyCode::Home | KeyCode::End => {
                    picker.edge(&self.themes, key.code == KeyCode::End);
                    self.theme_index = picker.selected;
                    self.rebuild_rows();
                }
                _ => {}
            }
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
                        excluded: self
                            .draft
                            .as_ref()
                            .map_or(0, |d| d.comments.iter().filter(|c| !c.staged).count()),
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
                KeyCode::Char('y')
                    if key.modifiers.is_empty()
                        && key.kind == crossterm::event::KeyEventKind::Press =>
                {
                    ensure!(!self.demo, "demo is read-only; no review can be published");
                    let request = self.review_dialog.as_ref().unwrap().request.clone();
                    let mut draft = self.draft.clone().context("draft unavailable")?;
                    ensure!(
                        !matches!(draft.submission, SubmissionState::Uncertain { .. }),
                        "send already uncertain; inspect GitHub instead of retrying"
                    );
                    draft.submission=SubmissionState::Uncertain {payload:serde_json::to_value(&request)?,message:"Send requested. May have reached GitHub; inspect the PR before any retry.".into()};
                    // A failed local save is NotSent, not an uncertain network outcome.
                    self.unsaved = true;
                    self.store.save(&self.repo, request.number(), &draft)?;
                    self.draft = Some(draft);
                    self.unsaved = false;
                    return Ok(Some(Effect::Submit(request)));
                }
                _ => {}
            }
            return Ok(None);
        }
        if self.local.pane.is_some() && !(ctrl && key.code == KeyCode::Char('c')) {
            self.local_key(key)?;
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
        if let Some(menu) = &mut self.menu {
            match key.code {
                KeyCode::Esc => self.menu = None,
                KeyCode::Left => {
                    menu.category = (menu.category + 4) % 5;
                    menu.item = 0;
                }
                KeyCode::Right | KeyCode::Tab => {
                    menu.category = (menu.category + 1) % 5;
                    menu.item = 0;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    menu.item = (menu.item + 1) % crate::menu::items(menu.category).len()
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    menu.item = (menu.item + crate::menu::items(menu.category).len() - 1)
                        % crate::menu::items(menu.category).len()
                }
                KeyCode::Enter => {
                    let action = crate::menu::items(menu.category)[menu.item].key();
                    self.menu = None;
                    self.selection.clear();
                    return Ok(self.key(action));
                }
                _ => {}
            }
            return Ok(None);
        }
        if ctrl && key.code == KeyCode::Char('p') {
            self.menu = Some(Default::default());
            return Ok(None);
        }
        if ctrl && key.code == KeyCode::Char('r') {
            if self.unsaved {
                self.reload_exported_draft()?;
                return Ok(None);
            }
            ensure!(
                !self.unsaved,
                "save/export the unsaved draft before refreshing"
            );
            self.pictures.refresh();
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
        if ctrl && key.code == KeyCode::Char('g') && self.local.enabled {
            let resume = self.local.paused || self.local.failed;
            self.local.control = Some(resume);
            self.local.paused = !resume;
            return Ok(None);
        }
        if ctrl && key.code == KeyCode::Char('f') && self.page == Page::Review {
            ensure!(self.local.enabled, "Local Git is disabled");
            self.local.id += 1;
            self.local.pane = Some(crate::reading::Pane::Query(String::new()));
            return Ok(None);
        }
        match key.code {
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('w') if self.page == Page::Review => self.open_ci(None)?,
            KeyCode::Char('i') => self.diagnostics = Some(0),
            KeyCode::Char('t') => {
                self.theme_picker = Some(ThemePicker::new(&self.themes, self.theme_index))
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::PageDown if self.focus == Focus::Drafts => {
                self.draft_preview_scroll = self.draft_preview_scroll.saturating_add(10)
            }
            KeyCode::PageUp if self.focus == Focus::Drafts => {
                self.draft_preview_scroll = self.draft_preview_scroll.saturating_sub(10)
            }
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
                self.syntax.clear();
                self.syntax_priority_key = None;
                self.page = Page::List;
                return Ok(Some(Effect::List));
            }
            _ if self.page == Page::List => {}
            KeyCode::Char('o' | 'O') => {
                let selected_file = self
                    .action_file()
                    .context("Select a file or diff line for context")?;
                ensure!(
                    self.local.qualified,
                    "Wait for Git comparison qualification; status bar shows progress"
                );
                let file = self
                    .pr
                    .as_ref()
                    .and_then(|pr| pr.files.get(selected_file))
                    .context("no selected file")?
                    .clone();
                // A gap has source coordinates for reading, not an API-authorized
                // comment anchor. Preserve its adjacent hunk without manufacturing
                // publication authority from the display landmark.
                self.local.context_cursor = self
                    .rows
                    .get(self.cursor)
                    .and_then(|r| r.reading_position(self.prefs.layout, self.side));
                self.local.context = Some((file.clone(), crate::local::ContextSize::Expanded));
                self.local.request(
                    crate::local_worker::Action::Context(file, crate::local::ContextSize::Expanded),
                    "Loading expanded context…",
                );
            }
            KeyCode::Char('B') => {
                ensure!(
                    self.local.qualified && !self.diff_pending,
                    "Wait for a qualified Git snapshot before marking a local checkpoint"
                );
                self.local.id += 1;
                self.local.request = Some(crate::local_worker::Action::Mark);
                self.local.status = "Git: saving local reviewed-head checkpoint…".into();
            }
            KeyCode::Char('b') => {
                ensure!(self.local.ready, "Git snapshot is not ready");
                self.local.context = None;
                self.local.request(
                    crate::local_worker::Action::Since,
                    "Comparing with local review checkpoint…",
                );
            }
            KeyCode::Tab | KeyCode::BackTab => {
                self.focus = match self.focus {
                    Focus::Files => Focus::Content,
                    Focus::Content => Focus::Files,
                    Focus::Drafts => Focus::Content,
                }
            }
            KeyCode::Char('D') => {
                self.focus = Focus::Drafts;
                self.sidebar_horizontal = 0;
                self.draft_view.reveal(
                    self.selected_draft,
                    self.draft.as_ref().map_or(1, |d| 1 + d.comments.len()),
                );
            }
            KeyCode::Char('d') => self.jump_diff(),
            KeyCode::Char('p') => self.jump_section(document::Section::Description),
            KeyCode::Char('P') => self.jump_section(document::Section::Discussion),
            KeyCode::Char('F') => self.toggle_fold()?,
            KeyCode::Char('V') => self.toggle_reviewed()?,
            KeyCode::Char('z') => self.content_view.center(self.cursor, self.rows.len()),
            KeyCode::Char('J') => self.jump_file(1),
            KeyCode::Char('K') => self.jump_file(-1),
            KeyCode::Char('0') => self.scroll_horizontal(-isize::MAX),
            KeyCode::Left | KeyCode::Right
                if key
                    .modifiers
                    .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT) =>
            {
                self.scroll_horizontal(if key.code == KeyCode::Left { -4 } else { 4 });
            }
            KeyCode::Char('1' | '2') => {
                let anchor = self.current_anchor().cloned();
                self.prefs.layout = if key.code == KeyCode::Char('1') {
                    DiffLayout::Unified
                } else {
                    DiffLayout::Split
                };
                self.rebuild_rows();
                self.restore_anchor(anchor);
                self.save_preferences()?;
            }
            KeyCode::Char('v') => {
                self.prefs.all_files = !self.prefs.all_files;
                self.rebuild_rows();
                self.save_preferences()?;
            }
            KeyCode::Char('m') => {
                self.prefs.markdown = !self.prefs.markdown;
                self.rebuild_rows();
                self.save_preferences()?;
            }
            KeyCode::Char('C') => {
                self.prefs.show_comments = !self.prefs.show_comments;
                self.rebuild_rows();
                self.save_preferences()?;
                self.status = if self.prefs.show_comments {
                    "Inline comments shown (qualified loaded threads)"
                } else {
                    "Inline comments hidden; Activity is unchanged"
                }
                .into();
            }
            KeyCode::Char('f') => {
                self.prefs.tree = !self.prefs.tree;
                self.rebuild_sidebar();
                self.rebuild_rows();
                self.save_preferences()?;
            }
            KeyCode::Char('[' | ']') => {
                self.resize_sidebar(if key.code == KeyCode::Char('[') {
                    -4
                } else {
                    4
                });
                self.save_preferences()?;
            }
            KeyCode::Enter | KeyCode::Char(' ') if self.focus == Focus::Files => {
                self.toggle_directory()
            }
            KeyCode::Left | KeyCode::Right if self.focus == Focus::Files && self.prefs.tree => {
                self.toggle_directory()
            }
            KeyCode::Left | KeyCode::Right
                if self.focus == Focus::Content && self.prefs.layout == DiffLayout::Split =>
            {
                self.side = if key.code == KeyCode::Left {
                    Side::Left
                } else {
                    Side::Right
                };
            }
            KeyCode::Left | KeyCode::Char('h') => self.scroll_horizontal(-4),
            KeyCode::Right | KeyCode::Char('l') => self.scroll_horizontal(4),
            KeyCode::Char('/') => self.search = Some(String::new()),
            KeyCode::Char('n') => self.find(false),
            KeyCode::Char('N') => self.find(true),
            KeyCode::Char('r') => self.open_editor(EditTarget::Review)?,
            KeyCode::Char('c') => self.new_comment()?,
            KeyCode::Char('R') => self.open_reply(false)?,
            KeyCode::Char('T') => self.open_reply(true)?,
            KeyCode::Char('U') => self.prepare_resolution()?,
            KeyCode::Char('I') => {
                ensure!(
                    !self.unsaved,
                    "Preserve unsaved review text before opening replies"
                );
                self.conversation.list = true;
                self.conversation.selected = 0;
                self.conversation.scroll = 0;
            }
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
            KeyCode::Char('e') => self.jump_inline_source()?,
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
                self.open_editor(EditTarget::Review)?;
                self.editor.as_mut().unwrap().review_focus = ReviewFocus::Preview;
            }
            KeyCode::Char('A') => {
                self.open_editor(EditTarget::Review)?;
                let editor = self.editor.as_mut().unwrap();
                editor.decision = ReviewDecision::Approve;
                editor.review_focus = ReviewFocus::Preview;
            }
            KeyCode::Char('x') => self.export()?,
            _ => {}
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "../tests/unit/ci_reading.rs"]
mod ci_tests;
#[cfg(test)]
#[path = "../tests/unit/conversation.rs"]
mod conversation_tests;
#[cfg(test)]
#[path = "../tests/unit/app.rs"]
mod tests;
#[cfg(test)]
#[path = "../tests/unit/thread_interactions.rs"]
mod thread_tests;
