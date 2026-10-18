//! Grapheme/cell-aware horizontal windows shared by file names and styled code.
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// A viewport is not a selected row. Rendering never recenters it implicitly.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    pub top: usize,
    pub height: usize,
    /// Reading panes may leave blank space below a top-aligned final file.
    pub trailing_space: bool,
}
impl Scroll {
    fn max_top(&self, len: usize) -> usize {
        len.saturating_sub(if self.trailing_space { 1 } else { self.height })
    }
    pub fn contains(&self, row: usize) -> bool {
        self.height == 0 || (row >= self.top && row < self.top.saturating_add(self.height))
    }
    pub fn resize(&mut self, height: usize, len: usize) {
        self.height = height;
        self.top = self.top.min(self.max_top(len));
    }
    pub fn reveal(&mut self, row: usize, len: usize) {
        if row < self.top {
            self.top = row;
        } else if row >= self.top.saturating_add(self.height.max(1)) {
            self.top = row + 1 - self.height.max(1);
        }
        self.top = self.top.min(self.max_top(len));
    }
    pub fn center(&mut self, row: usize, len: usize) {
        self.top = row.saturating_sub(self.height / 2).min(self.max_top(len));
    }
    pub fn scroll(&mut self, amount: isize, len: usize) {
        self.top = self
            .top
            .saturating_add_signed(amount)
            .min(self.max_top(len));
    }
}

/// Leading edge-marker cells and capacity available for unclipped text.
pub fn window_cells(text_width: usize, offset: usize, width: usize) -> (usize, usize) {
    let left = usize::from(offset > 0).min(width);
    let right = usize::from(text_width > offset.saturating_add(width.saturating_sub(left)));
    (left, width.saturating_sub(left + right))
}
pub fn window(line: &Line<'_>, offset: usize, width: usize, edge: Style) -> Line<'static> {
    if width == 0 {
        return Line::default();
    }
    // Tokens can split a combining sequence/ZWJ cluster. Segment the whole line;
    // a cluster uses the style of its first codepoint.
    let text = line.to_string();
    let (left, capacity) = window_cells(text.width(), offset, width);
    let right = width.saturating_sub(left + capacity);
    let mut spans = Vec::new();
    if left > 0 {
        spans.push(Span::styled("‹", edge));
    }
    let mut column = 0;
    let mut used = 0;
    let mut index = 0;
    let mut span_end = line.spans.first().map_or(0, |s| s.content.len());
    for (byte, grapheme) in text.grapheme_indices(true) {
        while index + 1 < line.spans.len() && byte >= span_end {
            index += 1;
            span_end += line.spans[index].content.len();
        }
        let cells = grapheme.width();
        let end = column + cells;
        let style = line.style.patch(line.spans[index].style);
        if column < offset && end > offset {
            let spaces = (end - offset).min(capacity.saturating_sub(used));
            append(&mut spans, &" ".repeat(spaces), style);
            used += spaces;
        } else if column >= offset {
            if used + cells > capacity {
                break;
            }
            append(&mut spans, grapheme, style);
            used += cells;
        }
        column = end;
        if used >= capacity {
            break;
        }
    }
    if right > 0 && spans.iter().map(Span::width).sum::<usize>() < width {
        let padding = width - 1 - spans.iter().map(Span::width).sum::<usize>();
        spans.push(Span::raw(" ".repeat(padding)));
        spans.push(Span::styled("›", edge));
    }
    Line::from(spans)
}
fn append(spans: &mut Vec<Span<'static>>, text: &str, style: Style) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.style == style
    {
        last.content.to_mut().push_str(text);
    } else {
        spans.push(Span::styled(text.to_string(), style));
    }
}
#[cfg(test)]
#[path = "../tests/unit/viewport.rs"]
mod tests;
