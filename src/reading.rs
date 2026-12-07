//! Auxiliary local reads own their cursor/view; they never own review drafts.
use crate::{
    document::DocRow, domain::*, local::*, local_worker::Action, preferences::DiffLayout,
    syntax::Syntax, viewport::Scroll,
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct LocalState {
    pub enabled: bool,
    pub ready: bool,
    pub qualified: bool,
    pub revision: u64,
    pub needs_recovery: bool,
    pub failed: bool,
    pub paused: bool,
    pub status: String,
    pub details: Vec<String>,
    pub id: u64,
    pub request: Option<Action>,
    pub control: Option<bool>,
    pub pane: Option<Pane>,
    pub back: Option<SearchPane>,
    pub context: Option<(ChangedFile, ContextSize)>,
    pub context_cursor: Option<(Side, u32)>,
    syntax: Option<Syntax>,
    syntax_priority_key: Option<(usize, usize)>,
    wait_started: Option<Instant>,
}

#[cfg(test)]
#[path = "../tests/unit/reading.rs"]
mod tests;
pub enum Pane {
    Query(String),
    Waiting(String),
    Error(String),
    Search(SearchPane),
    Document(Box<ReadDocument>),
}
pub struct SearchPane {
    pub result: SearchResult,
    pub selected: usize,
    pub view: Scroll,
}
pub struct ReadDocument {
    pub title: String,
    pub pr: PullRequest,
    pub rows: Vec<DocRow>,
    pub cursor: usize,
    pub view: Scroll,
    pub horizontal: usize,
    pub horizontal_limit: usize,
    pub source_width: usize,
    pub band_width: usize,
    pub layout: DiffLayout,
    pub side: Side,
}
impl LocalState {
    pub fn request(&mut self, action: Action, label: &str) {
        self.id += 1;
        self.request = Some(action);
        self.wait_started = Some(Instant::now());
        self.syntax_priority_key = None;
        if let Some(syntax) = &mut self.syntax {
            syntax.clear();
        }
        self.pane = Some(Pane::Waiting(label.into()));
    }
    pub fn close(&mut self) {
        self.id += 1; // A dismissed view cannot be resurrected by a late result.
        self.request = None;
        self.pane = self.back.take().map(Pane::Search);
        self.context = None;
        self.context_cursor = None;
        self.wait_started = None;
        self.syntax_priority_key = None;
        if let Some(syntax) = &mut self.syntax {
            syntax.clear();
        }
    }
    pub fn reset(&mut self) {
        self.control = None;
        self.ready = false;
        self.qualified = false;
        self.failed = false;
        self.paused = false;
        self.back = None;
        self.close();
        self.details.clear();
    }
    /// Briefly sample interactive reads at frame cadence, not during long fetches
    /// or idle reading. No additional thread or permanent high-frequency loop.
    pub fn poll_interval(&self) -> Duration {
        if matches!(self.pane, Some(Pane::Waiting(_)))
            && self
                .wait_started
                .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            Duration::from_millis(8)
        } else {
            Duration::from_millis(50)
        }
    }
    pub fn show_document(
        &mut self,
        document: LocalDocument,
        original: &PullRequest,
        prefs: &crate::preferences::Preferences,
        theme: &crate::theme::Theme,
    ) {
        let syntax = self.syntax.get_or_insert_with(Syntax::default);
        self.syntax_priority_key = None;
        self.pane = Some(Pane::Document(Box::new(ReadDocument::new(
            document, original, prefs, theme, syntax,
        ))));
    }
    pub fn has_pending_syntax(&self) -> bool {
        self.syntax.as_ref().is_some_and(Syntax::has_pending)
    }
    pub fn poll_syntax(&mut self) -> bool {
        let Some(syntax) = &mut self.syntax else {
            return false;
        };
        if syntax.has_pending()
            && let Some(Pane::Document(doc)) = &self.pane
            && doc.pr.files.len() > 1
        {
            let key = (doc.cursor, doc.view.top);
            if self.syntax_priority_key != Some(key) {
                self.syntax_priority_key = Some(key);
                let paths = doc.visible_file_paths();
                syntax.prioritize(&paths);
            }
        } else if !syntax.has_pending() {
            self.syntax_priority_key = None;
        }
        let changed = syntax.poll();
        if changed && let Some(Pane::Document(doc)) = &mut self.pane {
            crate::document::recolor(&mut doc.rows, &doc.pr, syntax);
        }
        changed
    }
}
impl ReadDocument {
    pub fn new(
        document: LocalDocument,
        original: &PullRequest,
        prefs: &crate::preferences::Preferences,
        theme: &crate::theme::Theme,
        syntax: &mut Syntax,
    ) -> Self {
        let line = document.line;
        let mut summary = original.summary.clone();
        summary.body.clear();
        let pr = PullRequest {
            summary,
            ci: None,
            context: original.context.clone(),
            base_sha: original.base_sha.clone(),
            files: document.files,
            discussion: Vec::new(),
            discussion_state: crate::domain::DiscussionState::Complete,
            warnings: Vec::new(),
        };
        // Source-index caches cannot cross context size, file or snapshot changes.
        // Keep the owned parser thread; invalidate only its work and row colors.
        syntax.clear();
        syntax.set_contexts(document.syntax_contexts);
        let mut view_prefs = prefs.clone();
        view_prefs.all_files = true;
        if pr.files.iter().all(|f| f.status == "source") {
            view_prefs.layout = DiffLayout::Unified;
        }
        let rows = crate::document::build(&pr, 0, &view_prefs, 88, theme, syntax)
            .into_iter()
            .filter(|r| r.file.is_some())
            .collect::<Vec<_>>();
        let side = line.map_or(Side::Right, |(s, _)| s);
        let cursor = line
            .and_then(|(side, n)| {
                rows.iter().position(|r| {
                    r.selected_anchor(view_prefs.layout, side)
                        .is_some_and(|a| a.line() == n && a.side() == side)
                })
            })
            .unwrap_or(0);
        if pr.files.len() > 1
            && let Some(file_idx) = rows.get(cursor).and_then(|r| r.file)
            && let Some(file) = pr.files.get(file_idx)
        {
            syntax.prioritize(std::slice::from_ref(&file.path));
        }
        let source_width = rows
            .iter()
            .filter(|r| r.left.is_some() || r.right.is_some())
            .map(|r| r.width(view_prefs.layout))
            .max()
            .unwrap_or(0);
        let band_width = rows
            .iter()
            .filter(|r| r.left.is_none() && r.right.is_none())
            .map(|r| r.width(view_prefs.layout))
            .max()
            .unwrap_or(0);
        Self {
            title: document.title,
            pr,
            rows,
            cursor,
            view: Scroll::default(),
            horizontal: 0,
            horizontal_limit: 0,
            source_width,
            band_width,
            layout: view_prefs.layout,
            side,
        }
    }
    pub fn move_by(&mut self, amount: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(amount)
            .min(self.rows.len().saturating_sub(1));
        self.view.reveal(self.cursor, self.rows.len());
    }
    fn visible_file_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut push_index = |index: usize| {
            if let Some(file) = self.pr.files.get(index)
                && !out.iter().any(|p| p == &file.path)
            {
                out.push(file.path.clone());
            }
        };
        if let Some(index) = self.rows.get(self.cursor).and_then(|r| r.file) {
            push_index(index);
        }
        let top = self.view.top.min(self.rows.len());
        let height = self.view.height.max(40);
        let end = top.saturating_add(height).min(self.rows.len());
        for row in &self.rows[top..end] {
            if let Some(index) = row.file {
                push_index(index);
            }
        }
        out
    }
}
