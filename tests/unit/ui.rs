use super::*;
use crate::{demo, drafts::DraftStore};
use ratatui::{Terminal, backend::TestBackend};
fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    (dir, app)
}
fn press(app: &mut App, c: char) {
    app.key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char(c),
        crossterm::event::KeyModifiers::NONE,
    ));
}
#[test]
fn empty_split_cells_are_neutral_until_the_full_row_is_selected() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    let row = app
        .rows
        .iter()
        .find(|r| r.left.is_none() && r.right.is_some())
        .unwrap();
    let mut terminal = Terminal::new(TestBackend::new(40, 2)).unwrap();
    terminal
        .draw(|f| paint_row(f, row, Rect::new(0, 0, 40, 1), false, &app, app.theme()))
        .unwrap();
    assert_eq!(terminal.backend().buffer()[(0, 0)].bg, rgb(app.theme().bg));
    assert_eq!(
        terminal.backend().buffer()[(39, 0)].bg,
        rgb(app.theme().added_bg)
    );
    terminal
        .draw(|f| paint_row(f, row, Rect::new(0, 0, 40, 1), true, &app, app.theme()))
        .unwrap();
    for x in 0..40 {
        assert_eq!(
            terminal.backend().buffer()[(x, 0)].bg,
            rgb(app.theme().selection)
        );
    }
}
#[test]
fn unified_mouse_click_does_not_invent_split_side_geometry() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = fixture();
    app.jump_diff();
    app.side = Side::Left;
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    let expected = app.current_anchor().cloned();
    for column in [geometry.content.x + 12, geometry.content.right() - 1] {
        let row = geometry.content.y + (app.cursor - geometry.content_start) as u16;
        mouse(
            &mut app,
            geometry,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            },
        );
        assert_eq!(app.current_anchor(), expected.as_ref());
    }
}
#[test]
fn selected_diff_background_covers_full_width_in_both_layouts_and_light_dark_themes() {
    let (_dir, mut app) = fixture();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    for theme in ["github-dark-default", "github-light-default"] {
        app.set_theme(theme).unwrap();
        for layout in ['1', '2'] {
            press(&mut app, layout);
            app.jump_diff();
            let mut geometry = Geometry::default();
            terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
            let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
            for x in geometry.content.x..geometry.content.right() {
                assert_eq!(
                    terminal.backend().buffer()[(x, y)].bg,
                    rgb(app.theme().selection),
                    "{theme}, {layout}, x={x}"
                );
            }
        }
    }
}
#[test]
fn rendered_split_mouse_hit_posts_the_clicked_source_side_not_the_screen_coordinate() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    app.cursor = app
        .rows
        .iter()
        .position(|r| {
            r.left.as_ref().is_some_and(|c| c.kind == LineKind::Removed) && r.right.is_some()
        })
        .unwrap();
    let expected = app.rows[app.cursor].left.as_ref().unwrap().anchor.clone();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
    mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: geometry.content.x + 10,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
    );
    press(&mut app, 'c');
    assert_eq!(app.draft.as_ref().unwrap().comments[0].anchor, expected);
}
#[test]
fn sidebar_drag_and_tree_hits_use_rendered_geometry_and_persist_width() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = fixture();
    press(&mut app, 'f');
    press(&mut app, 'v');
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    for (kind, column) in [
        (MouseEventKind::Down(MouseButton::Left), geometry.divider),
        (MouseEventKind::Drag(MouseButton::Left), 43),
        (MouseEventKind::Up(MouseButton::Left), 43),
    ] {
        mouse(
            &mut app,
            geometry,
            MouseEvent {
                kind,
                column,
                row: geometry.sidebar.y + 1,
                modifiers: KeyModifiers::NONE,
            },
        );
    }
    assert_eq!(app.prefs.sidebar_width, 44);
    assert_eq!(
        crate::preferences::Preferences::load(std::path::Path::new(&app.state_path()))
            .unwrap()
            .sidebar_width,
        44
    );
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    assert_eq!(geometry.divider, 43);
    let directory = app
        .sidebar_entries
        .iter()
        .position(|e| e.directory.is_some())
        .unwrap();
    let before = app.sidebar_entries.len();
    mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: geometry.sidebar.x + 4,
            row: geometry.sidebar.y + (directory - geometry.sidebar_start) as u16,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert!(app.sidebar_entries.len() < before);
    assert_eq!(
        app.rows
            .iter()
            .filter_map(|r| r.file)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        app.pr.as_ref().unwrap().files.len()
    );
}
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
