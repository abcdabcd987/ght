//! Presentation for explicitly authored shortcut segments, never remote prose.
use crate::theme::{Theme, blend, rgb};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

pub fn key(theme: &Theme, label: &'static str) -> Span<'static> {
    Span::styled(
        format!(" {label} "),
        Style::default()
            .fg(rgb(theme.fg))
            .bg(rgb(blend(theme.panel, theme.fg, 16)))
            .add_modifier(Modifier::BOLD),
    )
}

/// Backticks mark keycaps in compile-time UI copy only. Dynamic content is
/// appended as ordinary spans by the caller, not passed through this formatter.
pub fn hints(theme: &Theme, text: &'static str) -> Line<'static> {
    Line::from(
        text.split('`')
            .enumerate()
            .map(|(i, part)| {
                if i % 2 == 1 {
                    key(theme, part)
                } else {
                    Span::raw(part)
                }
            })
            .collect::<Vec<_>>(),
    )
}
