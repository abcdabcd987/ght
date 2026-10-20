//! Contextual composition and frozen confirmation, independent from review/staging.
use super::*;
use crate::conversation::{Action, Book, Operation, Receipt, Target};

pub struct Composer {
    pub id: u64,
    pub text: TextArea<'static>,
    pub owner: ComposerOwner,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerOwner {
    Comment(document::Band),
    Pr,
    Detached,
}
#[derive(Default)]
pub struct State {
    pub book: Option<Book>,
    pub error: Option<String>,
    pub unsaved: bool,
    pub editor: Option<Composer>,
    pub dialog: Option<Operation>,
    pub list: bool,
    pub selected: usize,
    pub scroll: usize,
    exported: Option<(Vec<u8>, std::path::PathBuf)>,
}
impl State {
    pub fn active(&self) -> bool {
        self.editor.is_some() || self.dialog.is_some() || self.list
    }
    pub fn uncertain(&self) -> bool {
        self.book.as_ref().is_some_and(Book::uncertain)
    }
    pub fn sending(&self, api_busy: bool) -> bool {
        api_busy && self.dialog.is_some() && self.uncertain()
    }
}
impl App {
    pub fn conversation_action_block(&self) -> Option<&'static str> {
        if self.unsaved {
            Some("Reply/resolve locked: save or export review first")
        } else if self.conversation_book().is_err() {
            Some("Reply/resolve locked: draft store unavailable")
        } else if self
            .conversation_book()
            .is_ok_and(|book| book.editable().is_err())
        {
            Some("Reply/resolve locked: previous action uncertain")
        } else {
            None
        }
    }
    pub(super) fn load_conversation(&mut self, number: u64) {
        self.conversation = match Book::load(&self.store, &self.repo, number, &self.account) {
            Ok(book) => State {
                book: Some(book),
                ..Default::default()
            },
            Err(e) => State {
                error: Some(e.to_string()),
                ..Default::default()
            },
        };
    }
    fn conversation_book(&self) -> Result<&Book> {
        self.conversation.book.as_ref().with_context(|| {
            format!(
                "Conversation drafts unavailable: {}",
                self.conversation.error.as_deref().unwrap_or("no PR")
            )
        })
    }
    fn save_conversation(&mut self) -> Result<()> {
        self.conversation.unsaved = true;
        self.conversation_book()?.save(&self.store)?;
        self.conversation.unsaved = false;
        Ok(())
    }
    pub(super) fn sync_conversation(&mut self) -> Result<()> {
        if let Some(editor) = &self.conversation.editor {
            let draft = self
                .conversation
                .book
                .as_mut()
                .context("conversation unavailable")?
                .drafts
                .iter_mut()
                .find(|d| d.id == editor.id)
                .context("reply draft missing")?;
            draft.body = editor.text.lines().join("\n");
            self.save_conversation()?;
        }
        Ok(())
    }
    fn edit_reply(&mut self, id: u64, display_owner: Option<ComposerOwner>) -> Result<()> {
        let book = self.conversation_book()?;
        book.editable()?;
        let draft = book
            .drafts
            .iter()
            .find(|d| d.id == id)
            .context("reply draft missing")?;
        let owner = match draft.target {
            Target::Pr => ComposerOwner::Pr,
            Target::Inline { root_id } => self
                .pr
                .as_ref()
                .and_then(|pr| {
                    pr.discussion
                        .iter()
                        .enumerate()
                        .find(|(_, e)| {
                            e.id == Some(root_id) && matches!(e.kind, DiscussionKind::Inline(_))
                        })
                        .map(|(i, e)| ComposerOwner::Comment(document::Band::Activity(e.key(i))))
                })
                .unwrap_or(ComposerOwner::Detached),
        };
        let owner = display_owner.unwrap_or(owner);
        self.conversation.editor = Some(Composer {
            id,
            text: TextArea::from(
                draft
                    .body
                    .split('\n')
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            ),
            owner,
        });
        self.conversation.list = false;
        self.conversation.dialog = None;
        self.conversation.scroll = 0;
        self.focus = Focus::Content;
        let row = match owner {
            ComposerOwner::Comment(band) => self.activity_range(band).map(|r| {
                if r.contains(&self.cursor) {
                    self.cursor
                } else {
                    r.start
                }
            }),
            _ => self.rows.iter().position(|r| {
                r.band == Some(document::Band::Section(document::Section::Discussion))
            }),
        };
        if let Some(row) = row {
            self.select_content(row, None);
        }
        Ok(())
    }
    /// Projection only. The frozen ReplyDraft target remains the send authority.
    pub(crate) fn reply_position(&self) -> Option<(usize, document::RowPlacement, bool)> {
        let editor = self.conversation.editor.as_ref()?;
        if let ComposerOwner::Comment(owner) = editor.owner
            && let Some(range) = self.activity_range(owner)
        {
            return Some((
                range.end.saturating_sub(1),
                self.rows[range.start].placement,
                false,
            ));
        }
        let section = self
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Section(document::Section::Discussion)))?;
        let end = self
            .rows
            .iter()
            .enumerate()
            .skip(section + 1)
            .find(|(_, r)| matches!(r.band, Some(document::Band::Section(_))))
            .map_or(self.rows.len(), |(i, _)| i);
        Some((
            end.saturating_sub(1),
            document::RowPlacement::FullWidth,
            editor.owner != ComposerOwner::Pr,
        ))
    }
    pub(super) fn open_reply(&mut self, new_pr_comment: bool) -> Result<()> {
        ensure!(
            !self.unsaved,
            "Preserve unsaved review text before opening replies"
        );
        let display_owner = match self.focus {
            Focus::Content => self.activity_header(self.cursor).and_then(|r| r.band),
            Focus::Files => self
                .sidebar_entries
                .get(self.sidebar_cursor)
                .and_then(|e| e.activity())
                .map(document::Band::Activity),
            Focus::Drafts => None,
        };
        let target = if new_pr_comment {
            Target::Pr
        } else {
            let entry = self
                .selected_activity()
                .context("Select an activity comment to reply")?;
            match &entry.kind {
                DiscussionKind::Inline(location) => Target::Inline {
                    root_id: location
                        .thread
                        .as_ref()
                        .map(|t| t.root_id)
                        .or(location.in_reply_to)
                        .or(entry.id)
                        .filter(|&id| id > 0)
                        .context("Inline root identity unavailable")?,
                },
                _ => Target::Pr,
            }
        };
        self.conversation_book()?.editable()?;
        let inline = matches!(target, Target::Inline { .. });
        let id = self.conversation.book.as_mut().unwrap().open(target)?;
        let owner = if inline {
            display_owner
                .map(ComposerOwner::Comment)
                .unwrap_or(ComposerOwner::Detached)
        } else {
            ComposerOwner::Pr
        };
        self.edit_reply(id, Some(owner))?;
        self.save_conversation()?;
        self.status = "Reply draft · saved locally · not sent".into();
        Ok(())
    }
    pub(super) fn prepare_resolution(&mut self) -> Result<()> {
        ensure!(!self.unsaved, "Preserve unsaved review text first");
        let entry = self
            .selected_activity()
            .context("Select an inline thread")?;
        let DiscussionKind::Inline(location) = &entry.kind else {
            anyhow::bail!("Select an inline thread");
        };
        let thread = location
            .thread
            .as_ref()
            .context("Thread identity/permission unavailable; refresh activity")?;
        let action = match thread.resolved {
            Some(false) if thread.can_resolve == Some(true) => Action::Resolve {
                thread_id: thread.node_id.clone(),
            },
            Some(true) if thread.can_unresolve == Some(true) => Action::Unresolve {
                thread_id: thread.node_id.clone(),
            },
            _ => anyhow::bail!(
                "Thread action unavailable: permission/state unknown or denied; refresh activity"
            ),
        };
        self.conversation.dialog = Some(self.conversation_book()?.prepare(action)?);
        self.conversation.scroll = 0;
        self.status = "Conversation action preview · not sent".into();
        Ok(())
    }
    fn export_conversation(&mut self) -> Result<()> {
        let snapshot = serde_json::to_vec_pretty(self.conversation_book()?)?;
        let directory = self.store.root().join("recovery");
        std::fs::create_dir_all(&directory)?;
        let mut file = tempfile::Builder::new()
            .prefix("ght-conversation-")
            .suffix(".json")
            .tempfile_in(&directory)?;
        file.write_all(&snapshot)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        let (_, path) = file.keep()?;
        #[cfg(unix)]
        for parent in [&directory, self.store.root()] {
            std::fs::File::open(parent)?.sync_all()?;
        }
        self.status = format!(
            "Exported conversation recovery: {} · Ctrl+r reloads saved replies",
            path.display()
        );
        self.conversation.exported = Some((snapshot, path));
        Ok(())
    }
    fn reload_conversation(&mut self) -> Result<()> {
        let (snapshot, path) = self
            .conversation
            .exported
            .as_ref()
            .context("Export latest replies first (Ctrl+x)")?;
        ensure!(
            serde_json::to_vec_pretty(self.conversation_book()?)? == *snapshot,
            "Replies changed since export; export again"
        );
        ensure!(
            std::fs::read(path)?.strip_suffix(b"\n") == Some(snapshot.as_slice()),
            "Recovery export missing/changed"
        );
        let number = self.conversation_book()?.number;
        let book = Book::load(&self.store, &self.repo, number, &self.account)?;
        self.status = format!(
            "Reloaded replies; prior text preserved in {}",
            path.display()
        );
        self.conversation = State {
            book: Some(book),
            list: true,
            ..Default::default()
        };
        Ok(())
    }
    pub(super) fn conversation_key(&mut self, key: KeyEvent) -> Result<Option<Effect>> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.conversation.sending(self.busy) {
            if key.code == KeyCode::Char('q') || (ctrl && key.code == KeyCode::Char('c')) {
                if self.unsaved {
                    self.save()?;
                }
                if self.conversation.unsaved {
                    self.save_conversation()?;
                }
                self.quit = true;
            }
            return Ok(None);
        }
        if self.input_suspended {
            if key.code == KeyCode::Char('x') {
                self.export_conversation()?;
            }
            if key.code == KeyCode::Char('q') {
                if self.unsaved {
                    self.save()?;
                }
                if self.conversation.unsaved {
                    self.save_conversation()?;
                }
                self.quit = true;
            }
            return Ok(None);
        }
        if ctrl && key.code == KeyCode::Char('x') {
            self.export_conversation()?;
            return Ok(None);
        }
        if ctrl && key.code == KeyCode::Char('r') && self.conversation.unsaved {
            self.reload_conversation()?;
            return Ok(None);
        }
        if let Some(editor) = &mut self.conversation.editor {
            if key.code == KeyCode::Esc {
                self.sync_conversation()?;
                self.conversation.editor = None;
                self.status = "Reply saved locally · no message sent".into();
            } else if ctrl && key.code == KeyCode::Char('s') {
                let id = editor.id;
                self.sync_conversation()?;
                let book = self.conversation_book()?;
                let draft = book
                    .drafts
                    .iter()
                    .find(|d| d.id == id)
                    .context("reply missing")?
                    .clone();
                self.conversation.dialog = Some(book.prepare(Action::Reply(draft))?);
                self.conversation.editor = None;
                self.conversation.scroll = 0;
                self.status = "Conversation action preview · not sent".into();
            } else {
                editor.text.input(key);
                self.sync_conversation()?;
            }
            return Ok(None);
        }
        if let Some(operation) = self.conversation.dialog.clone() {
            match key.code {
                KeyCode::Esc => {
                    ensure!(
                        !self.conversation.unsaved,
                        "Export and reload conflicting replies before closing"
                    );
                    self.conversation.dialog = None;
                    self.status = if self.conversation.uncertain() {
                        "Conversation outcome uncertain · inspect GitHub before any retry"
                    } else {
                        "Conversation preview closed · nothing sent"
                    }
                    .into();
                }
                KeyCode::Char('y')
                    if key.modifiers.is_empty()
                        && key.kind == crossterm::event::KeyEventKind::Press =>
                {
                    ensure!(!self.demo, "Demo is read-only; no conversation action sent");
                    let mut next = self.conversation_book()?.clone();
                    next.intent(&operation)?;
                    self.conversation.unsaved = true;
                    next.save(&self.store)?;
                    self.conversation.book = Some(next);
                    self.conversation.unsaved = false;
                    return Ok(Some(Effect::Conversation(operation)));
                }
                KeyCode::Down | KeyCode::PageDown => {
                    self.conversation.scroll = self
                        .conversation
                        .scroll
                        .saturating_add(if key.code == KeyCode::Down { 1 } else { 10 })
                }
                KeyCode::Up | KeyCode::PageUp => {
                    self.conversation.scroll = self
                        .conversation
                        .scroll
                        .saturating_sub(if key.code == KeyCode::Up { 1 } else { 10 })
                }
                KeyCode::Home => self.conversation.scroll = 0,
                KeyCode::End => self.conversation.scroll = usize::MAX,
                _ => {}
            }
            return Ok(None);
        }
        if self.conversation.list {
            if key.code == KeyCode::Esc {
                ensure!(
                    !self.conversation.unsaved,
                    "Export and reload conflicting replies before closing"
                );
                self.conversation.list = false;
                return Ok(None);
            }
            let len = self.conversation_book()?.drafts.len();
            match key.code {
                KeyCode::Esc => {
                    ensure!(
                        !self.conversation.unsaved,
                        "Export and reload conflicting replies before closing"
                    );
                    self.conversation.list = false;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.conversation.selected = self
                        .conversation
                        .selected
                        .saturating_add(1)
                        .min(len.saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.conversation.selected = self.conversation.selected.saturating_sub(1)
                }
                KeyCode::Enter => {
                    let id = self
                        .conversation_book()?
                        .drafts
                        .get(self.conversation.selected)
                        .context("No saved reply")?
                        .id;
                    self.edit_reply(id, None)?;
                }
                _ => {}
            }
        }
        Ok(None)
    }
    pub(super) fn conversation_received(&mut self, operation: Operation, receipt: Receipt) {
        let result = (|| -> Result<()> {
            let mut next = self.conversation_book()?.clone();
            next.confirmed(&operation, receipt.clone())?;
            next.save(&self.store)?;
            self.conversation.book = Some(next);
            Ok(())
        })();
        self.conversation.dialog = None;
        self.status = match result {
            Ok(()) => {
                let resolution = match &receipt {
                    Receipt::Resolved {
                        thread_id,
                        can_resolve,
                        can_unresolve,
                    } => Some((thread_id, true, *can_resolve, *can_unresolve)),
                    Receipt::Unresolved {
                        thread_id,
                        can_resolve,
                        can_unresolve,
                    } => Some((thread_id, false, *can_resolve, *can_unresolve)),
                    _ => None,
                };
                if let Some((thread_id, resolved, can_resolve, can_unresolve)) = resolution
                    && let Some(pr) = &mut self.pr
                    && pr.summary.number == operation.number
                {
                    for entry in &mut pr.discussion {
                        if let DiscussionKind::Inline(location) = &mut entry.kind
                            && let Some(thread) = &mut location.thread
                            && thread.node_id == *thread_id
                        {
                            thread.resolved = Some(resolved);
                            thread.can_resolve = can_resolve;
                            thread.can_unresolve = can_unresolve;
                        }
                    }
                    self.rebuild_sidebar();
                    self.rebuild_rows();
                }
                format!(
                    "Conversation action confirmed · {} · Ctrl+r refreshes activity",
                    operation.action.label()
                )
            }
            Err(e) => format!(
                "Remote action returned a receipt, but confirmation failed: {e}. Journal retained; do not resend."
            ),
        };
    }
}
