use super::*;
use crate::{demo, drafts::DraftStore};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use tui_textarea::{CursorMove, TextArea, WrapMode};

#[derive(Clone, Copy, Debug)]
enum Composer {
    Inline,
    Review,
    Pr,
    Thread,
}

fn fixture(dir: &std::path::Path) -> App {
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app
}

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    assert!(app.key(KeyEvent::new(code, modifiers)).is_none());
}

fn open(app: &mut App, owner: Composer) {
    match owner {
        Composer::Inline => {
            key(app, KeyCode::Char('d'), KeyModifiers::NONE);
            key(app, KeyCode::Char('c'), KeyModifiers::NONE);
        }
        Composer::Review => key(app, KeyCode::Char('r'), KeyModifiers::NONE),
        Composer::Pr => key(app, KeyCode::Char('T'), KeyModifiers::NONE),
        Composer::Thread => {
            let band = crate::document::Band::Activity(crate::domain::ActivityKey::Remote(
                crate::domain::ActivitySource::Inline,
                2,
            ));
            let row = app.rows.iter().position(|r| r.band == Some(band)).unwrap();
            app.select_content(row, None);
            key(app, KeyCode::Char('R'), KeyModifiers::NONE);
        }
    }
    assert_eq!(textarea(app).wrap_mode(), WrapMode::WordOrGlyph);
}

fn textarea(app: &App) -> &TextArea<'static> {
    app.editor
        .as_ref()
        .map(|e| &e.text)
        .unwrap_or_else(|| &app.conversation.editor.as_ref().unwrap().text)
}

fn render(app: &mut App, width: u16, height: u16) -> (Terminal<TestBackend>, Rect) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, app)).unwrap();
    let area = if app.editor.is_some() {
        geometry.editor
    } else {
        geometry.conversation
    };
    let body = textarea(app).block().map_or(area, |b| b.inner(area));
    (terminal, body)
}

fn rows(terminal: &Terminal<TestBackend>, area: Rect) -> Vec<String> {
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                .collect()
        })
        .collect()
}

fn saved(app: &App, owner: Composer) -> String {
    match owner {
        Composer::Inline => app.draft.as_ref().unwrap().comments[0].body.clone(),
        Composer::Review => app.draft.as_ref().unwrap().review_body.clone(),
        Composer::Pr | Composer::Thread => app.conversation.book.as_ref().unwrap().drafts[0]
            .body
            .clone(),
    }
}

#[test]
fn all_composers_wrap_long_tokens_and_preserve_drafts_through_resize_and_restart() {
    for owner in [
        Composer::Inline,
        Composer::Review,
        Composer::Pr,
        Composer::Thread,
    ] {
        for (width, height) in [(55, 12), (80, 24), (150, 30)] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = fixture(dir.path());
            open(&mut app, owner);
            let (_, body) = render(&mut app, width, height);
            assert!(
                body.width >= 5 && body.height >= 2,
                "{owner:?} {width}x{height}: {body:?}"
            );
            let text = format!("HEAD{}TAIL", "x".repeat(body.width as usize - 4));
            app.paste(&text);
            key(&mut app, KeyCode::Home, KeyModifiers::CONTROL);
            let (terminal, body) = render(&mut app, width, height);
            let painted = rows(&terminal, body);
            let head = painted
                .iter()
                .position(|r| r.contains("HEAD"))
                .unwrap_or_else(|| panic!("{owner:?} {width}x{height}: {painted:?}"));
            let tail = painted
                .iter()
                .position(|r| r.contains("TAIL"))
                .unwrap_or_else(|| panic!("{owner:?} {width}x{height}: {painted:?}"));
            assert!(head < tail, "{owner:?}: {painted:?}");
            assert_eq!(textarea(&app).lines(), std::slice::from_ref(&text));
            assert_eq!(saved(&app, owner), text);
            key(&mut app, KeyCode::Down, KeyModifiers::NONE);
            assert_eq!(textarea(&app).cursor().0, 0); // Same logical line.
            assert!(textarea(&app).cursor().1 > 0);
            key(&mut app, KeyCode::Up, KeyModifiers::NONE);
            assert_eq!(textarea(&app).cursor(), (0, 0));
            let identity = app.editor.as_ref().map(|e| (e.target, e.anchor.clone()));
            for (w, h) in [(60, 14), (160, 40), (width, height)] {
                render(&mut app, w, h);
                assert_eq!(textarea(&app).lines(), std::slice::from_ref(&text));
                assert_eq!(textarea(&app).cursor(), (0, 0));
                assert_eq!(
                    app.editor.as_ref().map(|e| (e.target, e.anchor.clone())),
                    identity
                );
            }
            key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
            assert_eq!(saved(&app, owner), text);
            assert!(matches!(
                app.draft.as_ref().unwrap().submission,
                SubmissionState::Idle
            ));
            let mut reopened = fixture(dir.path());
            open(&mut reopened, owner);
            assert_eq!(textarea(&reopened).lines(), &[text]);
        }
    }
}

#[test]
fn wrapping_never_inserts_newlines_and_undo_keeps_original_text_for_each_owner() {
    let original = "alpha  beta\tgamma 世界 e\u{301} 👩‍💻  \n\nexplicit hard line  ";
    for owner in [
        Composer::Inline,
        Composer::Review,
        Composer::Pr,
        Composer::Thread,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = fixture(dir.path());
        open(&mut app, owner);
        render(&mut app, 80, 24);
        app.paste(original);
        render(&mut app, 55, 12);
        assert_eq!(textarea(&app).lines().join("\n"), original);
        key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
        assert_eq!(textarea(&app).lines().join("\n"), "");
        key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
        assert_eq!(textarea(&app).lines().join("\n"), original);
        key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        app.paste("new hard line");
        let expected = format!("{original}\nnew hard line");
        render(&mut app, 80, 24);
        assert_eq!(saved(&app, owner), expected);
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        let mut reopened = fixture(dir.path());
        open(&mut reopened, owner);
        assert_eq!(textarea(&reopened).lines().join("\n"), expected);
        assert!(reopened.review_dialog.is_none() && reopened.conversation.dialog.is_none());
    }
}

#[test]
fn wrapping_handles_words_wide_text_tabs_and_exact_width_cursor_without_text_changes() {
    use ratatui::{buffer::Buffer, widgets::Widget};
    for original in [
        "alpha beta gamma",
        "世界你好世界",
        "\talpha beta",
        "e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}",
        "👩‍💻👩‍💻👩‍💻",
        "abcdefgh",
    ] {
        let mut text = crate::app::editor_text(original);
        let area = Rect::new(0, 0, 5, 12); // Four text cells plus upstream's caret cell.
        let mut buffer = Buffer::empty(area);
        (&text).render(area, &mut buffer);
        text.move_cursor(CursorMove::Bottom);
        text.move_cursor(CursorMove::End);
        let mut buffer = Buffer::empty(area);
        (&text).render(area, &mut buffer);
        assert_eq!(text.lines().join("\n"), original);
        assert!(
            buffer
                .content
                .iter()
                .any(|cell| cell.modifier.contains(Modifier::REVERSED)),
            "missing cursor for {original:?}"
        );
        let expected = match original {
            "世界你好世界" => Some((4, 2)),
            "abcdefgh" => Some((4, 1)),
            "e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}" => Some((1, 1)),
            "👩‍💻👩‍💻👩‍💻" => Some((2, 1)),
            _ => None,
        };
        if let Some(cell) = expected {
            assert!(
                buffer[cell].modifier.contains(Modifier::REVERSED),
                "{original:?} expected caret {cell:?}"
            );
        }
    }
}

#[test]
fn full_width_end_caret_uses_reserved_cell_and_remains_editable() {
    use ratatui::{buffer::Buffer, widgets::Widget};
    for width in [1, 4, 8] {
        let original = "x".repeat(width as usize * 2);
        let mut text = crate::app::editor_text(&original);
        let area = Rect::new(0, 0, width + 1, 4);
        (&text).render(area, &mut Buffer::empty(area));
        text.move_cursor(CursorMove::Bottom);
        text.move_cursor(CursorMove::End);
        let mut buffer = Buffer::empty(area);
        (&text).render(area, &mut buffer);
        assert!(buffer[(width, 1)].modifier.contains(Modifier::REVERSED));
        assert_eq!(text.lines(), std::slice::from_ref(&original));
        text.move_cursor(CursorMove::Back);
        text.insert_str("!");
        assert_eq!(
            text.lines().join("\n"),
            format!("{}!x", "x".repeat(original.len() - 1))
        );
        let hard = format!("{original}\nnext");
        let mut text = crate::app::editor_text(&hard);
        (&text).render(area, &mut Buffer::empty(area));
        text.move_cursor(CursorMove::Jump(1, 0));
        text.input(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(text.lines().join("\n"), format!("{original}next"));
        assert!(text.undo());
        assert_eq!(text.lines().join("\n"), hard);
    }
}

#[test]
fn unicode_vertical_movement_round_trips_in_wrapped_editor() {
    use ratatui::{buffer::Buffer, widgets::Widget};
    for (original, visual_column) in [
        ("x世界z\nabcdefgh", 5),
        ("xe\u{301}z\nabcdefgh", 2),
        ("x👩‍💻z\nabcdefgh", 3),
        ("x👩‍💻\tz\nabcdefgh", 4),
    ] {
        let mut text = crate::app::editor_text(original);
        let area = Rect::new(0, 0, 10, 5);
        (&text).render(area, &mut Buffer::empty(area));
        let col = original.lines().next().unwrap().chars().count() - 1;
        text.move_cursor(CursorMove::Jump(0, col as u16));
        let before = text.cursor();
        let mut painted = Buffer::empty(area);
        (&text).render(area, &mut painted);
        assert_eq!(painted[(visual_column, 0)].symbol(), "z");
        assert!(
            painted[(visual_column, 0)]
                .modifier
                .contains(Modifier::REVERSED)
        );
        text.move_cursor(CursorMove::Down);
        assert_eq!(text.cursor(), (1, visual_column as usize));
        text.move_cursor(CursorMove::Up);
        assert_eq!(text.cursor(), before, "{original:?}");
    }
}
