//! Owned syntax worker and snapshot cache; coordinates never depend on tokens.
pub mod context;
pub use context::{ContextBudget, FileContext};

use crate::{
    domain::{ChangedFile, LineKind, PullRequest, safe_text},
    theme::{Theme, rgb},
};
use context::SideContext;
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use syntect::{
    highlighting::{
        FontStyle, HighlightIterator, HighlightState, Highlighter, StyleModifier, ThemeItem,
    },
    parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet},
};

const MAX_HIGHLIGHT_LINE_BYTES: usize = 16_384;
const MAX_HIGHLIGHT_FILE_BYTES: usize = 512 * 1024;
const PROGRESS_PUBLISH_INTERVAL: Duration = Duration::from_millis(80);

#[cfg(debug_assertions)]
const NORMAL_WARMUP_BUDGET: Duration = Duration::from_millis(1_000);
#[cfg(not(debug_assertions))]
const NORMAL_WARMUP_BUDGET: Duration = Duration::from_millis(250);

#[cfg(debug_assertions)]
const BACKLOG_WARMUP_BUDGET: Duration = Duration::from_millis(400);
#[cfg(not(debug_assertions))]
const BACKLOG_WARMUP_BUDGET: Duration = Duration::from_millis(80);

#[derive(Default, Clone)]
pub struct HighlightedLine {
    pub left: Option<Arc<Line<'static>>>,
    pub right: Option<Arc<Line<'static>>>,
}

struct FileEntry {
    lines: Vec<HighlightedLine>,
    with_context: bool,
    applied_seq: u64,
}

pub struct Syntax {
    files: HashMap<String, FileEntry>,
    contexts: HashMap<String, FileContext>,
    pending: HashMap<String, u64>,
    palette: String,
    generation: Arc<AtomicU64>,
    next_seq: u64,
    send: Option<mpsc::SyncSender<()>>,
    queue: Arc<Mutex<VecDeque<Work>>>,
    receive: mpsc::Receiver<ColoredFile>,
    worker: Option<JoinHandle<()>>,
    error: Option<String>,
}

struct Work {
    generation: u64,
    work_seq: u64,
    with_context: bool,
    file: ChangedFile,
    context: Option<FileContext>,
    palette: Theme,
}

struct ColoredFile {
    generation: u64,
    work_seq: u64,
    with_context: bool,
    start_index: usize,
    total_lines: usize,
    complete: bool,
    path: String,
    lines: Vec<HighlightedLine>,
}

#[derive(Clone, Copy)]
struct ParseBudgets {
    warmup: Duration,
}

impl ParseBudgets {
    fn for_queue(backlogged: bool) -> Self {
        Self {
            warmup: if backlogged {
                BACKLOG_WARMUP_BUDGET
            } else {
                NORMAL_WARMUP_BUDGET
            },
        }
    }
}

impl Default for Syntax {
    fn default() -> Self {
        // A single wake token, plus owned queued work that clear() can discard.
        // Rapid context changes cannot accumulate obsolete full-file copies.
        let (send, requests) = mpsc::sync_channel(1);
        let queue: Arc<Mutex<VecDeque<Work>>> = Default::default();
        let jobs = queue.clone();
        let (results, receive) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        let worker = std::thread::Builder::new()
            .name("ght-syntax".into())
            .spawn(move || {
                let mut parser = None;
                while requests.recv().is_ok() {
                    loop {
                        let (work, backlogged) = {
                            let mut queue = jobs.lock().unwrap();
                            let Some(work) = queue.pop_front() else {
                                break;
                            };
                            (work, queue.len() >= 8)
                        };
                        if current.load(Ordering::Relaxed) != work.generation {
                            continue;
                        }
                        let parser = parser.get_or_insert_with(Parser::default);
                        let total_lines = work.file.lines.len();
                        let mut disconnected = false;
                        let lines = parser.highlight_file(
                            &work.file,
                            work.context.as_ref(),
                            &work.palette,
                            &current,
                            work.generation,
                            ParseBudgets::for_queue(backlogged),
                            |start_index, chunk| {
                                if disconnected
                                    || current.load(Ordering::Relaxed) != work.generation
                                {
                                    return false;
                                }
                                if results
                                    .send(ColoredFile {
                                        generation: work.generation,
                                        work_seq: work.work_seq,
                                        with_context: work.with_context,
                                        start_index,
                                        total_lines,
                                        complete: false,
                                        path: work.file.path.clone(),
                                        lines: chunk,
                                    })
                                    .is_err()
                                {
                                    disconnected = true;
                                    return false;
                                }
                                true
                            },
                        );
                        if disconnected {
                            return;
                        }
                        if current.load(Ordering::Relaxed) == work.generation
                            && lines.len() == total_lines
                            && results
                                .send(ColoredFile {
                                    generation: work.generation,
                                    work_seq: work.work_seq,
                                    with_context: work.with_context,
                                    start_index: 0,
                                    total_lines,
                                    complete: true,
                                    path: work.file.path,
                                    lines,
                                })
                                .is_err()
                        {
                            return;
                        }
                    }
                }
            });
        let (worker, error) = match worker {
            Ok(handle) => (Some(handle), None),
            Err(e) => (None, Some(format!("Syntax unavailable; plain text: {e}"))),
        };
        Self {
            files: HashMap::new(),
            contexts: HashMap::new(),
            pending: HashMap::new(),
            palette: String::new(),
            generation,
            next_seq: 0,
            send: Some(send),
            queue,
            receive,
            worker,
            error,
        }
    }
}

impl Syntax {
    /// Non-spawning placeholder cache for off-thread row projection.
    /// Produces plain placeholders without creating a background worker thread.
    pub fn passive() -> Self {
        let (_results, receive) = mpsc::channel();
        Self {
            files: HashMap::new(),
            contexts: HashMap::new(),
            pending: HashMap::new(),
            palette: String::new(),
            generation: Arc::new(AtomicU64::new(0)),
            next_seq: 0,
            send: None,
            queue: Default::default(),
            receive,
            worker: None,
            error: None,
        }
    }

    pub fn cached(&self, path: &str) -> Option<&[HighlightedLine]> {
        self.files.get(path).map(|entry| entry.lines.as_slice())
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn is_pending(&self, path: &str) -> bool {
        self.pending.contains_key(path)
    }

    /// Full reset on PR/snapshot replacement; discards both colors and source contexts.
    pub fn clear(&mut self) {
        self.contexts.clear();
        self.clear_colors();
    }

    /// Invalidate rendered colors while keeping current PR's source contexts.
    pub fn clear_colors(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.queue.lock().unwrap().clear();
        self.files.clear();
        self.pending.clear();
    }

    /// Install bounded source contexts before building a fresh projection.
    pub fn set_contexts(&mut self, contexts: HashMap<String, FileContext>) {
        self.contexts = contexts;
    }

    /// Upgrade an already-visible PR with newly qualified source contexts without
    /// blanking existing colors or moving cursor/viewport.
    pub fn provide_contexts(
        &mut self,
        contexts: HashMap<String, FileContext>,
        pr: &PullRequest,
        palette: &Theme,
        priority: &[String],
    ) {
        self.install_contexts_inner(contexts, pr, palette, priority, false, false);
    }

    /// Install contexts after local recovery replaced missing patches and projected
    /// rows onto the long-lived worker, preserving colors for unchanged files while
    /// queueing newly recovered files (all files in continuous mode, or priority
    /// files in single-file mode) and contextual upgrades.
    pub fn install_contexts_for_pr(
        &mut self,
        contexts: HashMap<String, FileContext>,
        pr: &PullRequest,
        palette: &Theme,
        priority: &[String],
        all_files: bool,
    ) {
        self.install_contexts_inner(contexts, pr, palette, priority, true, all_files);
    }

    fn install_contexts_inner(
        &mut self,
        contexts: HashMap<String, FileContext>,
        pr: &PullRequest,
        palette: &Theme,
        priority: &[String],
        reconcile_files: bool,
        queue_all_missing: bool,
    ) {
        self.contexts = contexts;
        let previous_paths: HashSet<String> = if self.palette != palette.id {
            let keys = self.files.keys().cloned().collect();
            self.clear_colors();
            self.palette = palette.id.clone();
            keys
        } else {
            HashSet::new()
        };
        if reconcile_files {
            let expected_lens: HashMap<&str, usize> = pr
                .files
                .iter()
                .map(|f| (f.path.as_str(), f.lines.len()))
                .collect();
            self.files
                .retain(|path, entry| expected_lens.get(path.as_str()) == Some(&entry.lines.len()));
        }
        if self.error.is_some() || self.send.is_none() {
            return;
        }
        let generation = self.generation.load(Ordering::Relaxed);
        let mut queued_any = false;
        {
            let mut queue = self.queue.lock().unwrap();
            for file in &pr.files {
                let ctx = self
                    .contexts
                    .get(&file.path)
                    .filter(|c| !c.is_empty())
                    .cloned();
                let was_known = previous_paths.contains(&file.path);
                let in_scope_missing = !file.lines.is_empty()
                    && (queue_all_missing
                        || (reconcile_files && priority.iter().any(|p| p == &file.path)));
                let needs_queue = match self.files.get(&file.path) {
                    Some(entry) => {
                        !entry.with_context
                            && ctx.is_some()
                            && entry.lines.len() == file.lines.len()
                    }
                    None if was_known || in_scope_missing => {
                        self.files.insert(
                            file.path.clone(),
                            FileEntry {
                                lines: vec![HighlightedLine::default(); file.lines.len()],
                                with_context: false,
                                applied_seq: 0,
                            },
                        );
                        true
                    }
                    None => false,
                };
                if !needs_queue {
                    continue;
                }
                queue.retain(|w| w.file.path != file.path);
                self.next_seq = self.next_seq.wrapping_add(1).max(1);
                let work_seq = self.next_seq;
                queue.push_back(Work {
                    generation,
                    work_seq,
                    with_context: ctx.is_some(),
                    file: file.clone(),
                    context: ctx,
                    palette: palette.clone(),
                });
                self.pending.insert(file.path.clone(), work_seq);
                queued_any = true;
            }
        }
        if queued_any {
            self.prioritize(priority);
            self.wake_worker();
        }
    }

    /// Move queued work for currently visible/selected files to the front so large
    /// diffs color what the reader is looking at first.
    pub fn prioritize(&mut self, paths: &[String]) {
        if paths.is_empty() || !paths.iter().any(|p| self.pending.contains_key(p)) {
            return;
        }
        let mut queue = self.queue.lock().unwrap();
        if queue.len() <= 1 {
            return;
        }
        let mut prioritized = Vec::new();
        for target in paths {
            let mut i = 0;
            while i < queue.len() {
                if queue[i].file.path == *target {
                    if let Some(work) = queue.remove(i) {
                        prioritized.push(work);
                    }
                } else {
                    i += 1;
                }
            }
        }
        for work in prioritized.into_iter().rev() {
            queue.push_front(work);
        }
    }

    fn wake_worker(&mut self) {
        let Some(send) = self.send.as_ref() else {
            return;
        };
        match send.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => {}
            Err(mpsc::TrySendError::Disconnected(())) => {
                self.queue.lock().unwrap().clear();
                self.pending.clear();
                self.error = Some("Syntax unavailable; plain text".into());
            }
        }
    }

    pub fn file(&mut self, file: &ChangedFile, palette: &Theme) -> &[HighlightedLine] {
        if self.palette != palette.id {
            self.clear_colors();
            self.palette = palette.id.clone();
        }
        if !self.files.contains_key(&file.path) {
            if self.error.is_none() && self.send.is_some() {
                let context = self
                    .contexts
                    .get(&file.path)
                    .filter(|c| !c.is_empty())
                    .cloned();
                self.next_seq = self.next_seq.wrapping_add(1).max(1);
                let work_seq = self.next_seq;
                let work = Work {
                    generation: self.generation.load(Ordering::Relaxed),
                    work_seq,
                    with_context: context.is_some(),
                    file: file.clone(),
                    context,
                    palette: palette.clone(),
                };
                self.queue.lock().unwrap().push_back(work);
                self.pending.insert(file.path.clone(), work_seq);
                self.wake_worker();
            }
            // Source text remains immediately readable/commentable while pure
            // presentation work runs off the terminal event thread.
            self.files.insert(
                file.path.clone(),
                FileEntry {
                    lines: vec![HighlightedLine::default(); file.lines.len()],
                    with_context: false,
                    applied_seq: 0,
                },
            );
        }
        &self.files[&file.path].lines
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.receive.try_recv() {
                Ok(result) => {
                    changed |= self.apply(result);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.queue.lock().unwrap().clear();
                    self.pending.clear();
                    self.error = Some("Syntax unavailable; plain text".into());
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        changed
    }

    fn apply(&mut self, result: ColoredFile) -> bool {
        if result.generation != self.generation.load(Ordering::Relaxed) {
            return false;
        }
        if result.complete && self.pending.get(&result.path) == Some(&result.work_seq) {
            self.pending.remove(&result.path);
        }
        let Some(entry) = self.files.get_mut(&result.path) else {
            return false;
        };
        if result.total_lines != entry.lines.len() {
            return false;
        }
        if entry.with_context && !result.with_context {
            return false;
        }
        if result.work_seq < entry.applied_seq {
            return false;
        }
        if result.complete {
            if result.start_index != 0 || result.lines.len() != entry.lines.len() {
                return false;
            }
            entry.lines = result.lines;
            entry.with_context = result.with_context;
            entry.applied_seq = result.work_seq;
            return true;
        }
        // Stream partial chunks only for first paint; contextual upgrades over an
        // already-colored file swap atomically on completion so intraline emphasis
        // is never stripped mid-upgrade.
        if entry.applied_seq > 0 && result.work_seq > entry.applied_seq {
            return false;
        }
        let Some(end) = result.start_index.checked_add(result.lines.len()) else {
            return false;
        };
        if end > entry.lines.len() {
            return false;
        }
        let mut any = false;
        for (dst, src) in entry.lines[result.start_index..end]
            .iter_mut()
            .zip(result.lines)
        {
            if src.left.is_some() {
                dst.left = src.left;
                any = true;
            }
            if src.right.is_some() {
                dst.right = src.right;
                any = true;
            }
        }
        if any {
            entry.applied_seq = result.work_seq;
        }
        any
    }

    pub fn status(&self) -> Option<&str> {
        self.error.as_deref().or_else(|| {
            (!self.pending.is_empty()).then_some("Coloring syntax… source already readable")
        })
    }
}

impl Drop for Syntax {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.queue.lock().unwrap().clear();
        drop(self.send.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone)]
enum HighlightCursor {
    /// Warmup mode: tracks only ScopeStack without theme matching or Span allocation.
    Warmup(ScopeStack),
    /// Active highlighting mode: HighlightState owns the same ScopeStack.
    Active(HighlightState),
}

struct SideParser {
    parse_state: ParseState,
    cursor: HighlightCursor,
    last_line: u32,
}

impl SideParser {
    fn new(definition: &SyntaxReference) -> Self {
        Self {
            parse_state: ParseState::new(definition),
            cursor: HighlightCursor::Warmup(ScopeStack::new()),
            last_line: 0,
        }
    }

    fn reset(&mut self, definition: &SyntaxReference) {
        self.parse_state = ParseState::new(definition);
        self.cursor = HighlightCursor::Warmup(ScopeStack::new());
        self.last_line = 0;
    }

    fn scope_stack(&self) -> &ScopeStack {
        match &self.cursor {
            HighlightCursor::Warmup(stack) => stack,
            HighlightCursor::Active(state) => &state.path,
        }
    }

    fn state_eq(&self, other: &Self) -> bool {
        self.parse_state == other.parse_state && self.scope_stack() == other.scope_stack()
    }

    fn is_contiguous(&self, target_line: u32) -> bool {
        self.last_line > 0 && target_line == self.last_line.saturating_add(1)
    }

    fn can_bridge(&self, seg: &context::ContextSegment) -> bool {
        seg.bridges_previous
            && self.last_line > 0
            && self.last_line.saturating_add(1) == seg.start_line
    }

    fn warmup_line(&mut self, raw: &str, buf: &mut String, syntaxes: &SyntaxSet) -> bool {
        let text = safe_text(raw).replace('\t', "    ");
        if text.len() > context::MAX_WARMUP_LINE_BYTES {
            return false;
        }
        buf.clear();
        buf.push_str(&text);
        buf.push('\n');
        let Ok(ops) = self.parse_state.parse_line(buf, syntaxes) else {
            return false;
        };
        let stack =
            match std::mem::replace(&mut self.cursor, HighlightCursor::Warmup(ScopeStack::new())) {
                HighlightCursor::Warmup(stack) => stack,
                HighlightCursor::Active(state) => state.path,
            };
        let mut stack = stack;
        for (_, op) in ops {
            if stack.apply(&op).is_err() {
                self.cursor = HighlightCursor::Warmup(ScopeStack::new());
                return false;
            }
        }
        self.cursor = HighlightCursor::Warmup(stack);
        true
    }

    fn clone_scope_stack(&self) -> ScopeStack {
        self.scope_stack().clone()
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_for_line(
        &mut self,
        target_line: u32,
        side_ctx: Option<&SideContext>,
        definition: &SyntaxReference,
        syntaxes: &SyntaxSet,
        buf: &mut String,
        generation: &AtomicU64,
        expected: u64,
        warmup_budget: Duration,
        warmup_spent: &mut Duration,
        warmup_cache: &mut Option<(Arc<[String]>, ParseState, ScopeStack)>,
    ) {
        if self.is_contiguous(target_line) {
            return;
        }
        if let Some(seg) = side_ctx.and_then(|c| c.segment_for(target_line)) {
            let can_bridge = self.can_bridge(seg);
            if !can_bridge {
                // Reuse warmed state across old/new sides when both share the same
                // warmup segment, avoiding duplicate work and asymmetric warm/cold splits.
                if let Some((cached_lines, cached_parse, cached_stack)) = warmup_cache
                    && Arc::ptr_eq(cached_lines, &seg.lines)
                {
                    self.parse_state = cached_parse.clone();
                    self.cursor = HighlightCursor::Warmup(cached_stack.clone());
                    return;
                }
                if *warmup_spent >= warmup_budget {
                    self.reset(definition);
                    return;
                }
                self.reset(definition);
            } else if *warmup_spent >= warmup_budget {
                self.reset(definition);
                return;
            }
            let started = Instant::now();
            for (idx, line) in seg.lines.iter().enumerate() {
                if idx > 0
                    && idx % 32 == 0
                    && (generation.load(Ordering::Relaxed) != expected
                        || *warmup_spent + started.elapsed() >= warmup_budget)
                {
                    *warmup_spent += started.elapsed();
                    // Never keep half-warmed state after a budget/cancel abort.
                    self.reset(definition);
                    return;
                }
                if !self.warmup_line(line, buf, syntaxes) {
                    *warmup_spent += started.elapsed();
                    self.reset(definition);
                    return;
                }
            }
            *warmup_spent += started.elapsed();
            if !can_bridge {
                *warmup_cache = Some((
                    Arc::clone(&seg.lines),
                    self.parse_state.clone(),
                    self.clone_scope_stack(),
                ));
            }
        } else if self.last_line != 0 {
            self.reset(definition);
        }
    }

    fn highlight_line(
        &mut self,
        text: &str,
        buf: &mut String,
        definition: &SyntaxReference,
        highlighter: &Highlighter<'_>,
        syntaxes: &SyntaxSet,
        palette: &Theme,
    ) -> Line<'static> {
        buf.clear();
        buf.push_str(text);
        buf.push('\n');
        let Ok(ops) = self.parse_state.parse_line(buf, syntaxes) else {
            self.reset(definition);
            return plain_line(text, palette);
        };
        if matches!(self.cursor, HighlightCursor::Warmup(_)) {
            let stack = match std::mem::replace(
                &mut self.cursor,
                HighlightCursor::Warmup(ScopeStack::new()),
            ) {
                HighlightCursor::Warmup(stack) => stack,
                HighlightCursor::Active(state) => state.path,
            };
            self.cursor = HighlightCursor::Active(HighlightState::new(highlighter, stack));
        }
        let HighlightCursor::Active(state) = &mut self.cursor else {
            unreachable!()
        };
        let tokens = HighlightIterator::new(state, &ops, buf, highlighter);
        Line::from(
            tokens
                .filter_map(|(style, content)| {
                    let content = content.trim_end_matches('\n');
                    if content.is_empty() {
                        return None;
                    }
                    let color = [style.foreground.r, style.foreground.g, style.foreground.b];
                    let mut out = Style::default().fg(rgb(color));
                    if style.font_style.contains(FontStyle::UNDERLINE) {
                        out = out.add_modifier(Modifier::UNDERLINED);
                    }
                    Some(Span::styled(content.to_string(), out))
                })
                .collect::<Vec<_>>(),
        )
    }
}

fn plain_line(text: &str, palette: &Theme) -> Line<'static> {
    Line::styled(text.to_string(), Style::default().fg(rgb(palette.fg)))
}

fn materialize_right(left: &SideParser, right: &mut SideParser, sides_synced: &mut bool) {
    if *sides_synced {
        right.parse_state = left.parse_state.clone();
        right.cursor = left.cursor.clone();
        *sides_synced = false;
    }
}

struct Parser {
    syntaxes: SyntaxSet,
    theme: syntect::highlighting::Theme,
    palette: String,
    primed_syntaxes: HashSet<String>,
}

impl Default for Parser {
    fn default() -> Self {
        Self {
            syntaxes: two_face::syntax::extra_newlines(),
            theme: Default::default(),
            palette: String::new(),
            primed_syntaxes: HashSet::new(),
        }
    }
}

impl Parser {
    #[allow(clippy::too_many_arguments)]
    fn highlight_file<F>(
        &mut self,
        file: &ChangedFile,
        context: Option<&FileContext>,
        palette: &Theme,
        generation: &AtomicU64,
        expected: u64,
        budgets: ParseBudgets,
        mut on_progress: F,
    ) -> Vec<HighlightedLine>
    where
        F: FnMut(usize, Vec<HighlightedLine>) -> bool,
    {
        if self.palette != palette.id {
            self.theme = reading_theme(palette);
            self.palette = palette.id.clone();
        }
        let name = std::path::Path::new(&file.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        // Detection is by filename/extension only; never open reviewed repository files.
        let definition = self
            .syntaxes
            .find_syntax_by_extension(name)
            .or_else(|| {
                std::path::Path::new(name)
                    .extension()
                    .and_then(|e| e.to_str())
                    .and_then(|ext| self.syntaxes.find_syntax_by_extension(ext))
            })
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text());
        // Prime lazy grammar compilation outside warmup timing so the first file
        // of a language never blows its warmup budget on one-time regex init.
        if !self.primed_syntaxes.contains(&definition.name) {
            let mut probe = ParseState::new(definition);
            let _ = probe.parse_line("\n", &self.syntaxes);
            self.primed_syntaxes.insert(definition.name.clone());
        }
        let highlighter = Highlighter::new(&self.theme);
        let mut left = SideParser::new(definition);
        let mut right = SideParser::new(definition);
        let mut sides_synced = true;
        let mut warmup_cache: Option<(Arc<[String]>, ParseState, ScopeStack)> = None;
        let mut buf = String::new();
        let mut bytes = 0usize;
        let mut warmup_spent = Duration::ZERO;
        let mut flushed = 0usize;
        let mut last_flush = Instant::now();
        let mut lines = Vec::with_capacity(file.lines.len());

        for (index, line) in file.lines.iter().enumerate() {
            if generation.load(Ordering::Relaxed) != expected {
                break;
            }
            if !matches!(
                line.kind,
                LineKind::Added | LineKind::Removed | LineKind::Context
            ) {
                lines.push(HighlightedLine::default());
                continue;
            }
            let text = safe_text(line.text.get(1..).unwrap_or("")).replace('\t', "    ");
            bytes = bytes.saturating_add(text.len());
            let bytes_exceeded = bytes > MAX_HIGHLIGHT_FILE_BYTES;
            let line_too_long = text.len() > MAX_HIGHLIGHT_LINE_BYTES;
            let mut out = HighlightedLine::default();

            let need_left = line.kind != LineKind::Added
                && !(line.kind == LineKind::Context
                    && line.old_line.is_none()
                    && line.new_line.is_some());
            let need_right = line.kind != LineKind::Removed
                && !(line.kind == LineKind::Context
                    && line.new_line.is_none()
                    && line.old_line.is_some());

            if bytes_exceeded || line_too_long {
                if need_left && need_right {
                    left.reset(definition);
                    right.reset(definition);
                    sides_synced = true;
                    let plain = Arc::new(plain_line(&text, palette));
                    out.left = Some(plain.clone());
                    out.right = Some(plain);
                } else {
                    if need_left {
                        materialize_right(&left, &mut right, &mut sides_synced);
                        left.reset(definition);
                        out.left = Some(Arc::new(plain_line(&text, palette)));
                    }
                    if need_right {
                        sides_synced = false;
                        right.reset(definition);
                        out.right = Some(Arc::new(plain_line(&text, palette)));
                    }
                }
            } else {
                let mut handled_synced = false;
                if need_left && need_right {
                    let synced = sides_synced || left.state_eq(&right);
                    if synced {
                        let left_contig = line.old_line.is_none_or(|n| left.is_contiguous(n));
                        let right_contig = line.new_line.is_none_or(|n| right.is_contiguous(n));
                        let same_prep = if left_contig && right_contig {
                            true
                        } else if !left_contig && !right_contig {
                            if let (Some(old_n), Some(new_n)) = (line.old_line, line.new_line) {
                                match (
                                    context.and_then(|c| c.old.segment_for(old_n)),
                                    context.and_then(|c| c.new.segment_for(new_n)),
                                ) {
                                    (Some(old_seg), Some(new_seg)) => {
                                        Arc::ptr_eq(&old_seg.lines, &new_seg.lines)
                                            && left.can_bridge(old_seg) == right.can_bridge(new_seg)
                                    }
                                    (None, None) => (left.last_line == 0) == (right.last_line == 0),
                                    _ => false,
                                }
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if same_prep {
                            sides_synced = true;
                            if !left_contig && let Some(old_n) = line.old_line {
                                left.prepare_for_line(
                                    old_n,
                                    context.map(|c| &c.old),
                                    definition,
                                    &self.syntaxes,
                                    &mut buf,
                                    generation,
                                    expected,
                                    budgets.warmup,
                                    &mut warmup_spent,
                                    &mut warmup_cache,
                                );
                            }
                            if let Some(n) = line.old_line {
                                left.last_line = n;
                            }
                            if let Some(n) = line.new_line {
                                right.last_line = n;
                            }
                            let colored = Arc::new(left.highlight_line(
                                &text,
                                &mut buf,
                                definition,
                                &highlighter,
                                &self.syntaxes,
                                palette,
                            ));
                            if line.old_line.is_some() && left.last_line == 0 {
                                right.last_line = 0;
                            }
                            out.left = Some(colored.clone());
                            out.right = Some(colored);
                            handled_synced = true;
                        }
                    }
                }
                if !handled_synced {
                    materialize_right(&left, &mut right, &mut sides_synced);
                    if need_left {
                        if let Some(n) = line.old_line {
                            left.prepare_for_line(
                                n,
                                context.map(|c| &c.old),
                                definition,
                                &self.syntaxes,
                                &mut buf,
                                generation,
                                expected,
                                budgets.warmup,
                                &mut warmup_spent,
                                &mut warmup_cache,
                            );
                            left.last_line = n;
                        }
                        out.left = Some(Arc::new(left.highlight_line(
                            &text,
                            &mut buf,
                            definition,
                            &highlighter,
                            &self.syntaxes,
                            palette,
                        )));
                    }
                    if need_right {
                        if let Some(n) = line.new_line {
                            right.prepare_for_line(
                                n,
                                context.map(|c| &c.new),
                                definition,
                                &self.syntaxes,
                                &mut buf,
                                generation,
                                expected,
                                budgets.warmup,
                                &mut warmup_spent,
                                &mut warmup_cache,
                            );
                            right.last_line = n;
                        }
                        out.right = Some(Arc::new(right.highlight_line(
                            &text,
                            &mut buf,
                            definition,
                            &highlighter,
                            &self.syntaxes,
                            palette,
                        )));
                    }
                }
            }
            lines.push(out);
            if index > 0
                && index % 64 == 0
                && index + 1 < file.lines.len()
                && last_flush.elapsed() >= PROGRESS_PUBLISH_INTERVAL
                && lines.len() > flushed
            {
                if !on_progress(flushed, lines[flushed..].to_vec()) {
                    break;
                }
                flushed = lines.len();
                last_flush = Instant::now();
            }
        }

        if lines.len() == file.lines.len() {
            emphasize_replacements(file, &mut lines, palette, generation, expected);
        }
        lines
    }
}

fn reading_theme(palette: &Theme) -> syntect::highlighting::Theme {
    #[derive(serde::Deserialize)]
    struct Rule {
        scope: String,
        foreground: Option<[u8; 3]>,
        underline: Option<bool>,
    }
    #[derive(serde::Deserialize)]
    struct Bundled {
        id: String,
        foreground: [u8; 3],
        rules: Vec<Rule>,
    }
    let themes: Vec<Bundled> = serde_json::from_str(include_str!("../assets/syntax-themes.json"))
        .expect("validated pinned syntax palettes");
    let bundled = themes
        .into_iter()
        .find(|t| t.id == palette.id)
        .expect("every UI palette has a syntax palette");
    let color = |[r, g, b]: [u8; 3]| syntect::highlighting::Color { r, g, b, a: 255 };
    let mut theme = syntect::highlighting::Theme {
        settings: syntect::highlighting::ThemeSettings {
            foreground: Some(color(bundled.foreground)),
            ..Default::default()
        },
        scopes: bundled
            .rules
            .into_iter()
            .map(|rule| ThemeItem {
                scope: rule.scope.parse().expect("validated TextMate selector"),
                style: StyleModifier {
                    foreground: rule.foreground.map(color),
                    font_style: rule.underline.map(|underline| {
                        if underline {
                            FontStyle::UNDERLINE
                        } else {
                            FontStyle::empty()
                        }
                    }),
                    ..Default::default()
                },
            })
            .collect(),
        ..Default::default()
    };
    let scope_style = |scope: &str, color: [u8; 3]| ThemeItem {
        scope: scope.parse().expect("static TextMate selector"),
        style: StyleModifier {
            foreground: Some(syntect::highlighting::Color {
                r: color[0],
                g: color[1],
                b: color[2],
                a: 255,
            }),
            font_style: Some(FontStyle::empty()),
            ..Default::default()
        },
    };
    let string = Highlighter::new(&theme)
        .style_for_stack(&[Scope::new("string.quoted").unwrap()])
        .foreground;
    // Syntect's Python grammar calls invocation names `variable.function`;
    // Shiki's uses `entity.name.function`. Reuse the named theme's function
    // color rather than imposing a different GitHub/default palette.
    let function = Highlighter::new(&theme)
        .style_for_stack(&[Scope::new("entity.name.function").unwrap()])
        .foreground;
    theme.scopes.push(scope_style(
        "variable.function",
        [function.r, function.g, function.b],
    ));
    theme.scopes.push(scope_style(
        "comment.block.documentation, string.quoted.docstring",
        [string.r, string.g, string.b],
    ));
    theme
}

/// Pair replacements in the same changed run; no heuristic source-line remapping.
/// Work stays on the syntax worker and falls back to ordinary row tint on huge input.
fn emphasize_replacements(
    file: &ChangedFile,
    lines: &mut [HighlightedLine],
    palette: &Theme,
    generation: &AtomicU64,
    expected: u64,
) {
    let mut i = 0;
    let mut budget = 512 * 1024usize;
    while i < file.lines.len() && generation.load(Ordering::Relaxed) == expected {
        let mut old = Vec::new();
        let mut new = Vec::new();
        while i < file.lines.len()
            && matches!(file.lines[i].kind, LineKind::Removed | LineKind::Added)
        {
            if file.lines[i].kind == LineKind::Removed {
                old.push(i)
            } else {
                new.push(i)
            }
            i += 1;
        }
        if old.is_empty() && new.is_empty() {
            i += 1;
            continue;
        }
        for (a, b) in old.into_iter().zip(new) {
            if generation.load(Ordering::Relaxed) != expected {
                return;
            }
            let (Some(left), Some(right)) = (
                lines.get(a).and_then(|l| l.left.as_ref()),
                lines.get(b).and_then(|l| l.right.as_ref()),
            ) else {
                return;
            };
            let old = left.to_string();
            let new = right.to_string();
            let bytes = old.len().saturating_add(new.len());
            if bytes > 8192 || bytes > budget {
                continue;
            }
            budget -= bytes;
            let diff = similar::TextDiff::configure()
                .timeout(std::time::Duration::from_millis(2))
                .diff_graphemes(&old, &new);
            let (mut old_offset, mut new_offset) = (0, 0);
            let (mut removed, mut added) = (Vec::new(), Vec::new());
            for change in diff.iter_all_changes() {
                let len = change.value().len();
                match change.tag() {
                    similar::ChangeTag::Equal => {
                        old_offset += len;
                        new_offset += len;
                    }
                    similar::ChangeTag::Delete => {
                        removed.push(old_offset..old_offset + len);
                        old_offset += len;
                    }
                    similar::ChangeTag::Insert => {
                        added.push(new_offset..new_offset + len);
                        new_offset += len;
                    }
                }
            }
            let left = emphasize(left, &removed, rgb(palette.removed_emphasis));
            let right = emphasize(right, &added, rgb(palette.added_emphasis));
            lines[a].left = Some(Arc::new(left));
            lines[b].right = Some(Arc::new(right));
        }
    }
}

fn emphasize(
    line: &Line<'_>,
    ranges: &[std::ops::Range<usize>],
    background: Color,
) -> Line<'static> {
    let mut spans = Vec::new();
    let mut offset = 0;
    let mut range_index = 0;
    for span in &line.spans {
        let end = offset + span.content.len();
        let mut start = offset;
        while range_index < ranges.len() && ranges[range_index].end <= start {
            range_index += 1;
        }
        while start < end {
            let range = ranges.get(range_index);
            let highlighted = range.is_some_and(|r| r.start <= start && start < r.end);
            let until = range.map_or(end, |r| {
                if highlighted {
                    end.min(r.end)
                } else {
                    end.min(r.start)
                }
            });
            let style = line.style.patch(span.style);
            spans.push(Span::styled(
                span.content[start - offset..until - offset].to_string(),
                if highlighted {
                    style.bg(background)
                } else {
                    style
                },
            ));
            start = until;
            if range.is_some_and(|r| r.end <= start) {
                range_index += 1;
            }
        }
        offset = end;
    }
    Line::from(spans)
}

#[cfg(test)]
#[path = "../tests/unit/syntax.rs"]
mod tests;
