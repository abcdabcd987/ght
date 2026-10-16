use super::*;
use crate::{demo, drafts::DraftStore};
use ratatui::{Terminal, backend::TestBackend};
#[test]
fn real_renderer_shows_diff_gutters_and_permanent_chrome() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app.jump_diff();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    let screen = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect::<String>();
    assert!(screen.contains("ght"));
    assert!(screen.contains("src/cache.rs"));
    assert!(screen.contains("saved locally"));
    assert!(screen.contains("expires_at"));
    assert!(screen.contains("│"));
}
#[test]
fn tiny_terminal_keeps_exit_and_state_safe() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "e/d".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    let screen = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect::<String>();
    assert!(screen.contains("Terminal too small"));
}
#[test]
fn small_screen_pauses_hidden_editor_and_publication_input() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        false,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    app.key(key('A'));
    let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    assert!(app.key(key('y')).is_none());
    assert!(matches!(
        app.draft.as_ref().unwrap().submission,
        SubmissionState::Idle
    ));
    app.review_dialog = None;
    app.input_suspended = false;
    app.key(key('r'));
    app.paste("visible text");
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    app.key(key('z'));
    assert_eq!(app.draft.as_ref().unwrap().review_body, "visible text");
    app.key(key('q'));
    assert!(app.quit);
}

#[test]
fn rendered_draft_hit_targets_and_pointer_motion_preserve_focus() {
    use crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app.jump_diff();
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
    app.paste("comment");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.focus = Focus::Drafts;
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Moved,
            column: geometry.content.x + 1,
            row: geometry.content.y + 1,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app.focus, Focus::Drafts);
    mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: geometry.sidebar.x + 1,
            row: geometry.sidebar.y + 2,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app.selected_draft, 1);
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(matches!(
        app.editor.as_ref().unwrap().target,
        EditTarget::Inline(_)
    ));
}

#[test]
fn resizing_wraps_prose_but_keeps_source_anchor() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app.jump_diff();
    let before = app.rows[app.cursor].anchor.clone();
    let mut terminal = Terminal::new(TestBackend::new(60, 24)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    assert_eq!(app.rows[app.cursor].anchor, before);
    assert!(
        app.rows
            .iter()
            .filter(|r| r.anchor.is_none() && r.kind == LineKind::Meta)
            .all(|r| r.text.chars().count() <= geometry.content.width as usize)
    );
}
