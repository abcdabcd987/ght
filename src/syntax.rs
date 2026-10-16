//! Owned syntax worker and snapshot cache; coordinates never depend on tokens.
use crate::{
    domain::{ChangedFile, LineKind, safe_text},
    theme::{Theme, rgb},
};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};
use syntect::{
    easy::HighlightLines,
    highlighting::{FontStyle, Highlighter, StyleModifier, ThemeItem},
    parsing::{Scope, SyntaxSet},
};
use two_face::theme::{EmbeddedLazyThemeSet, EmbeddedThemeName as Name};

#[derive(Default, Clone)]
pub struct HighlightedLine {
    pub left: Option<Arc<Line<'static>>>,
    pub right: Option<Arc<Line<'static>>>,
}
pub struct Syntax {
    files: HashMap<String, Vec<HighlightedLine>>,
    pending: HashSet<String>,
    palette: String,
    generation: Arc<AtomicU64>,
    send: Option<mpsc::Sender<Work>>,
    receive: mpsc::Receiver<ColoredFile>,
    worker: Option<JoinHandle<()>>,
    error: Option<String>,
}
struct Work {
    generation: u64,
    file: ChangedFile,
    palette: Theme,
}
struct ColoredFile {
    generation: u64,
    path: String,
    lines: Vec<HighlightedLine>,
}
impl Default for Syntax {
    fn default() -> Self {
        let (send, requests) = mpsc::channel::<Work>();
        let (results, receive) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        let worker = std::thread::Builder::new()
            .name("ght-syntax".into())
            .spawn(move || {
                let mut parser = Parser::default();
                while let Ok(work) = requests.recv() {
                    if current.load(Ordering::Relaxed) != work.generation {
                        continue;
                    }
                    parser.clear(); // only the UI owns the completed-file cache
                    let lines = parser.file(&work.file, &work.palette, &current, work.generation);
                    if current.load(Ordering::Relaxed) == work.generation
                        && results
                            .send(ColoredFile {
                                generation: work.generation,
                                path: work.file.path,
                                lines: lines.to_vec(),
                            })
                            .is_err()
                    {
                        break;
                    }
                }
            });
        let (worker, error) = match worker {
            Ok(handle) => (Some(handle), None),
            Err(e) => (None, Some(format!("Syntax unavailable; plain text: {e}"))),
        };
        Self {
            files: HashMap::new(),
            pending: HashSet::new(),
            palette: String::new(),
            generation,
            send: Some(send),
            receive,
            worker,
            error,
        }
    }
}
impl Syntax {
    pub fn cached(&self, path: &str) -> Option<&[HighlightedLine]> {
        self.files.get(path).map(Vec::as_slice)
    }
    pub fn clear(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.files.clear();
        self.pending.clear();
    }
    pub fn file(&mut self, file: &ChangedFile, palette: &Theme) -> &[HighlightedLine] {
        if self.palette != palette.id {
            self.clear();
            self.palette = palette.id.clone();
        }
        self.files.entry(file.path.clone()).or_insert_with(|| {
            if self.error.is_none() {
                let work = Work {
                    generation: self.generation.load(Ordering::Relaxed),
                    file: file.clone(),
                    palette: palette.clone(),
                };
                if self.send.as_ref().unwrap().send(work).is_ok() {
                    self.pending.insert(file.path.clone());
                } else {
                    self.error = Some("Syntax unavailable; plain text".into());
                }
            }
            // Source text remains immediately readable/commentable while pure
            // presentation work runs off the terminal event thread.
            vec![HighlightedLine::default(); file.lines.len()]
        })
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.receive.try_recv() {
                Ok(result) => {
                    changed |= self.apply(result);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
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
        self.pending.remove(&result.path);
        self.files.insert(result.path, result.lines);
        true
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
        drop(self.send.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
struct Parser {
    syntaxes: SyntaxSet,
    themes: EmbeddedLazyThemeSet,
    palette: String,
    files: HashMap<String, Vec<HighlightedLine>>,
    colors: HashMap<[u8; 3], Color>,
}
impl Default for Parser {
    fn default() -> Self {
        Self {
            syntaxes: two_face::syntax::extra_newlines(),
            themes: two_face::theme::extra(),
            palette: String::new(),
            files: HashMap::new(),
            colors: HashMap::new(),
        }
    }
}
impl Parser {
    /// Called when a newly loaded PR snapshot replaces the old one, even if SHAs match.
    pub fn clear(&mut self) {
        self.files.clear();
    }
    fn file(
        &mut self,
        file: &ChangedFile,
        palette: &Theme,
        generation: &AtomicU64,
        expected: u64,
    ) -> &[HighlightedLine] {
        if self.palette != palette.id {
            self.clear();
            self.colors.clear();
            self.palette = palette.id.clone();
        }
        self.files.entry(file.path.clone()).or_insert_with(|| {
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
            let theme = reading_theme(self.themes.get(syntax_theme(palette)), palette);
            let mut left = Some(HighlightLines::new(definition, &theme));
            let mut right = Some(HighlightLines::new(definition, &theme));
            let mut bytes = 0usize;
            let mut lines: Vec<_> = file
                .lines
                .iter()
                .take_while(|_| generation.load(Ordering::Relaxed) == expected)
                .map(|line| {
                    if line.kind == LineKind::Hunk {
                        left = Some(HighlightLines::new(definition, &theme));
                        right = Some(HighlightLines::new(definition, &theme));
                        return HighlightedLine::default();
                    }
                    if !matches!(
                        line.kind,
                        LineKind::Added | LineKind::Removed | LineKind::Context
                    ) {
                        return HighlightedLine::default();
                    }
                    let text = safe_text(line.text.get(1..).unwrap_or("")).replace('\t', "    ");
                    bytes = bytes.saturating_add(text.len());
                    // Very long/minified lines and large files stay readable without
                    // spending unbounded work on regex highlighting.
                    if text.len() > 16_384 || bytes > 512 * 1024 {
                        left = None;
                        right = None;
                    }
                    let mut out = HighlightedLine::default();
                    if line.kind != LineKind::Added {
                        out.left = Some(Arc::new(highlight(
                            &text,
                            &mut left,
                            &self.syntaxes,
                            palette,
                            &mut self.colors,
                        )));
                    }
                    if line.kind != LineKind::Removed {
                        out.right = Some(Arc::new(highlight(
                            &text,
                            &mut right,
                            &self.syntaxes,
                            palette,
                            &mut self.colors,
                        )));
                    }
                    out
                })
                .collect();
            emphasize_replacements(file, &mut lines, palette, generation, expected);
            lines
        })
    }
}
fn syntax_theme(theme: &Theme) -> Name {
    match theme.id.as_str() {
        "catppuccin-frappe" => Name::CatppuccinFrappe,
        "catppuccin-latte" => Name::CatppuccinLatte,
        "catppuccin-macchiato" => Name::CatppuccinMacchiato,
        "catppuccin-mocha" => Name::CatppuccinMocha,
        "dracula" | "dracula-soft" => Name::Dracula,
        "nord" => Name::Nord,
        "solarized-dark" => Name::SolarizedDark,
        "solarized-light" => Name::SolarizedLight,
        id if id.starts_with("gruvbox-dark") => Name::GruvboxDark,
        id if id.starts_with("gruvbox-light") => Name::GruvboxLight,
        _ if theme.appearance == "light" => Name::Github,
        _ => Name::Base16OceanDark,
    }
}
fn reading_theme(
    base: &syntect::highlighting::Theme,
    palette: &Theme,
) -> syntect::highlighting::Theme {
    let mut theme = base.clone();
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
    if palette.id.starts_with("github-") {
        let light = palette.appearance == "light";
        for (scope, day, night) in [
            ("keyword, storage", [207, 34, 46], [255, 123, 114]),
            (
                "entity.name.function, support.function, variable.function",
                [130, 80, 223],
                [210, 168, 255],
            ),
            ("variable.parameter", [149, 56, 0], [255, 166, 87]),
            ("string", [10, 48, 105], [165, 214, 255]),
            ("comment", [87, 96, 106], [139, 148, 158]),
        ] {
            theme
                .scopes
                .push(scope_style(scope, if light { day } else { night }));
        }
    }
    let string = Highlighter::new(&theme)
        .style_for_stack(&[Scope::new("string.quoted").unwrap()])
        .foreground;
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
fn highlight(
    text: &str,
    state: &mut Option<HighlightLines<'_>>,
    syntaxes: &SyntaxSet,
    palette: &Theme,
    colors: &mut HashMap<[u8; 3], Color>,
) -> Line<'static> {
    let Some(parser) = state else {
        return Line::styled(text.to_string(), Style::default().fg(rgb(palette.fg)));
    };
    let input = format!("{text}\n");
    let Ok(tokens) = parser.highlight_line(&input, syntaxes) else {
        *state = None;
        return Line::styled(text.to_string(), Style::default().fg(rgb(palette.fg)));
    };
    Line::from(
        tokens
            .into_iter()
            .filter_map(|(style, content)| {
                let content = content.trim_end_matches('\n');
                if content.is_empty() {
                    return None;
                }
                let color = [style.foreground.r, style.foreground.g, style.foreground.b];
                let mut out = Style::default().fg(*colors
                    .entry(color)
                    .or_insert_with(|| readable_color(color, palette)));
                if style.font_style.contains(FontStyle::UNDERLINE) {
                    out = out.add_modifier(Modifier::UNDERLINED);
                }
                Some(Span::styled(content.to_string(), out))
            })
            .collect::<Vec<_>>(),
    )
}
fn luminance(color: [u8; 3]) -> f64 {
    color
        .into_iter()
        .zip([0.2126, 0.7152, 0.0722])
        .map(|(v, w)| {
            let v = v as f64 / 255.;
            w * if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
        .sum()
}
fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
fn readable_color(color: [u8; 3], palette: &Theme) -> Color {
    // Keep token hues, but do not make light/dark/focus/diff backgrounds unreadable.
    for step in 0..=10 {
        let candidate = std::array::from_fn(|i| {
            ((color[i] as u16 * (10 - step) + palette.fg[i] as u16 * step) / 10) as u8
        });
        if [
            palette.bg,
            palette.added_bg,
            palette.removed_bg,
            palette.selection,
            palette.added_emphasis,
            palette.removed_emphasis,
        ]
        .iter()
        .all(|bg| contrast(candidate, *bg) >= 4.5)
        {
            return rgb(candidate);
        }
    }
    rgb(palette.fg)
}
#[cfg(test)]
#[path = "../tests/unit/syntax.rs"]
mod tests;
