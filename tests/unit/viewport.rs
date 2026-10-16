use super::*;
use ratatui::style::Color;
#[test]
fn graphemes_crossing_token_styles_are_not_dropped_or_split() {
    for fragments in [vec!["e", "\u{301}"], vec!["👩", "\u{200d}", "💻"]] {
        let line = Line::from(
            fragments
                .iter()
                .enumerate()
                .map(|(i, text)| {
                    Span::styled(
                        *text,
                        Style::default().fg(if i == 0 { Color::Red } else { Color::Green }),
                    )
                })
                .collect::<Vec<_>>(),
        );
        let text = fragments.concat();
        let clipped = window(&line, 0, text.width(), Style::default());
        assert_eq!(clipped.to_string(), text);
        assert_eq!(clipped.spans.len(), 1);
        assert_eq!(clipped.spans[0].style.fg, Some(Color::Red));
    }
}
#[test]
fn overflow_arrows_unicode_cells_and_styles_survive_horizontal_windows() {
    let line = Line::from(vec![
        Span::styled("abc世界", Style::default().fg(Color::Red)),
        Span::styled("e\u{301}👩‍💻_TAIL", Style::default().fg(Color::Green)),
    ]);
    let edge = Style::default().fg(Color::Blue);
    assert_eq!(window(&line, 0, 7, edge).to_string(), "abc世 ›");
    assert_eq!(window(&line, 4, 7, edge).to_string(), "‹ 界e\u{301} ›");
    let tail = window(&line, 10, 8, edge);
    assert_eq!(tail.to_string(), "‹_TAIL");
    assert_eq!(tail.spans.last().unwrap().style.fg, Some(Color::Green));
    for width in 0..25 {
        for offset in 0..25 {
            assert!(window(&line, offset, width, edge).width() <= width);
        }
    }
}
#[test]
fn scrolling_is_not_limited_to_u16_or_a_split_multibyte_character() {
    let line = Line::raw(format!("{}世界_TAIL", "x".repeat(70_000)));
    assert_eq!(
        window(&line, 70_004, 12, Style::default()).to_string(),
        "‹_TAIL"
    );
}
