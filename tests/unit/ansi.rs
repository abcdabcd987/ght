use super::*;

#[test]
fn typed_styles_are_continuous_and_reset_without_terminal_effects() {
    let text = Text::parse(
        b"\x1b[1;32mgreen\nstill\x1b[22;39m plain \x1b[38;2;2;3;4mRGB\x1b[0m!\x1b]52;c;secret\x07\x1b[2J\x1b[999D",
        Style::default(),
    );
    assert_eq!(text.text, "green\nstill plain RGB!");
    assert_eq!(text.runs[0].style.fg, Some(Color::Indexed(2)));
    assert!(text.runs[0].style.bold);
    assert_eq!(text.runs[1].style.fg, Some(Color::Rgb(2, 3, 4)));
    assert_eq!(text.style, Style::default());
}

#[test]
fn streaming_encoding_is_chunk_invariant_and_line_seekable() {
    let raw = "\x1b[38:2::12:34:56m界\né\x1b[0m!\n";
    let mut expected = Writer::new(Vec::new());
    expected.write_all(raw.as_bytes()).unwrap();
    let expected = expected.sink.out;
    for split in 0..raw.len() {
        let mut writer = Writer::new(Vec::new());
        writer.write_all(&raw.as_bytes()[..split]).unwrap();
        writer.write_all(&raw.as_bytes()[split..]).unwrap();
        assert_eq!(writer.sink.out, expected, "split {split}");
    }
    for line in expected.split(|b| *b == b'\n').take(2) {
        let parsed = Text::parse(line, Style::default());
        assert_eq!(parsed.runs[0].style.fg, Some(Color::Rgb(12, 34, 56)));
    }
}

#[test]
fn hostile_control_strings_and_invalid_color_tuples_are_not_styling_or_text() {
    let mut writer = Writer::new(Vec::new());
    writer.write_all(b"before\x1b]").unwrap();
    for _ in 0..2048 {
        writer.write_all(&[b'x'; 1024]).unwrap();
    }
    writer
        .write_all(b"\x07after\x1bPdiscard\x1b\\\x1b[38;2;999;1;0mplain")
        .unwrap();
    let text = Text::parse(&writer.sink.out, Style::default());
    assert_eq!(text.text, "beforeafterplain");
    assert!(text.runs.is_empty());
    assert!(writer.sink.bytes.capacity() <= 8192);
}

#[test]
fn unsupported_underline_color_consumes_its_payload_without_changing_other_styles() {
    let text = Text::parse(
        b"\x1b[31mred\x1b[58;5;1mstill\x1b[58;2;0;255;0mred",
        Style::default(),
    );
    assert_eq!(text.runs.len(), 1);
    assert_eq!(text.runs[0].style.fg, Some(Color::Indexed(1)));
    assert!(!text.runs[0].style.bold);
}
