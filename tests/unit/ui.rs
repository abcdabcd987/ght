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
            .filter(|r| r.anchor.is_none() && r.kind == LineKind::Meta && !r.divider)
            .all(|r| r.text.chars().count() <= geometry.content.width as usize)
    );
}

fn row_text(terminal: &Terminal<TestBackend>, rect: Rect, y: u16) -> String {
    (rect.x..rect.right())
        .map(|x| terminal.backend().buffer()[(x, y)].symbol())
        .collect()
}

#[test]
fn tab_is_two_pane_navigation_and_file_jumps_do_not_visit_drafts() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let (_dir, mut app) = fixture();
    app.jump_diff();
    app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(app.focus, Focus::Files);
    app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_eq!(app.file, 1);
    app.key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(app.focus, Focus::Content);
    assert_eq!(app.current_anchor().unwrap().path(), "tests/cache.rs");
    press(&mut app, 'K');
    assert_eq!(app.file, 0);
    assert_eq!(app.focus, Focus::Content);
    press(&mut app, 'J');
    assert_eq!(app.file, 1);
    assert_eq!(app.focus, Focus::Content);
    press(&mut app, 'D');
    assert_eq!(app.focus, Focus::Drafts);
    app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(app.focus, Focus::Content);
    assert!(app.editor.is_none());
    assert!(app.draft.as_ref().unwrap().comments.is_empty());
    press(&mut app, 'f');
    app.collapsed.insert("src".into());
    app.rebuild_sidebar();
    app.sidebar_cursor = app
        .sidebar_entries
        .iter()
        .position(|e| e.directory.as_deref() == Some("tests"))
        .unwrap();
    press(&mut app, 'K');
    assert!(!app.collapsed.contains("src"));
    assert_eq!(app.sidebar_entries[app.sidebar_cursor].file, Some(0));
    assert_eq!(app.current_anchor().unwrap().path(), "src/cache.rs");
}

#[test]
fn long_code_and_paths_are_reachable_with_independent_offsets_and_stable_anchors() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    let source = format!(
        "let message = \"世界e\u{301}{}_CODE_TAIL\";",
        "long_".repeat(45)
    );
    let patch = format!("@@ -1 +1 @@\n-{source}\n+{source}\n");
    pr.files[0].path = format!("deep/{}_PATH_TAIL.rs", "segment_".repeat(12));
    pr.files[0].lines = crate::domain::parse_patch(&patch).unwrap();
    pr.files[0].patch = Some(patch);
    app.receive(0, Ok(Response::Loaded(pr)));
    app.prefs.sidebar_width = 28;
    let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();
    let mut geometry = Geometry::default();
    for layout in ['1', '2'] {
        app.focus = Focus::Content;
        press(&mut app, '0');
        press(&mut app, layout);
        app.jump_diff();
        let expected = app.current_anchor().cloned();
        terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
        let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
        assert!(row_text(&terminal, geometry.content, y).contains('›'));
        assert!(!row_text(&terminal, geometry.content, y).contains("_CODE_TAIL"));
        for _ in 0..100 {
            press(&mut app, 'l');
        }
        terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
        assert!(
            row_text(&terminal, geometry.content, y).contains("_CODE_TAIL"),
            "layout {layout}: {}",
            row_text(&terminal, geometry.content, y)
        );
        assert_eq!(app.current_anchor(), expected.as_ref());
        let content_offset = app.horizontal;
        app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        for _ in 0..40 {
            app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::ALT));
        }
        terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
        assert!(
            row_text(&terminal, geometry.sidebar, geometry.sidebar.y).contains("_PATH_TAIL.rs")
        );
        assert_eq!(app.horizontal, content_offset);
        let sidebar_offset = app.sidebar_horizontal;
        mouse(
            &mut app,
            geometry,
            MouseEvent {
                kind: MouseEventKind::ScrollUp,
                column: geometry.content.x + 12,
                row: y,
                modifiers: KeyModifiers::SHIFT,
            },
        );
        assert!(app.horizontal < content_offset);
        assert_eq!(app.sidebar_horizontal, sidebar_offset);
        assert_eq!(app.current_anchor(), expected.as_ref());
        mouse(
            &mut app,
            geometry,
            MouseEvent {
                kind: MouseEventKind::ScrollLeft,
                column: geometry.sidebar.x + 3,
                row: geometry.sidebar.y,
                modifiers: KeyModifiers::NONE,
            },
        );
        assert!(app.sidebar_horizontal < sidebar_offset);
    }
    // Horizontal reading never changes the source that a new comment binds to.
    app.focus = Focus::Content;
    let expected = app.current_anchor().cloned().unwrap();
    press(&mut app, 'c');
    assert_eq!(app.draft.as_ref().unwrap().comments[0].anchor, expected);
}

#[test]
fn split_source_tokens_keep_their_x_position_on_selection_and_side_changes() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    let row = app
        .rows
        .iter()
        .find(|r| r.left.as_ref().is_some_and(|c| c.kind == LineKind::Removed))
        .unwrap();
    let mut terminal = Terminal::new(TestBackend::new(160, 3)).unwrap();
    let mut positions = Vec::new();
    for (selected, side) in [(false, Side::Left), (true, Side::Left), (true, Side::Right)] {
        app.side = side;
        terminal
            .draw(|f| paint_row(f, row, Rect::new(0, 0, 160, 1), selected, &app, app.theme()))
            .unwrap();
        positions.push(
            (0..160)
                .filter(|&x| terminal.backend().buffer()[(x, 0)].symbol() == "s")
                .collect::<Vec<_>>(),
        );
    }
    assert!(!positions[0].is_empty());
    assert_eq!(positions[0], positions[1]);
    assert_eq!(positions[1], positions[2]);
}

#[test]
fn dividers_fill_the_view_separate_files_and_never_acquire_source_anchors() {
    let (_dir, mut app) = fixture();
    app.prefs.all_files = true;
    app.rebuild_rows();
    let dividers: Vec<_> = app
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.divider)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(dividers.len(), 4); // description→changes, two files, discussion
    let mut terminal = Terminal::new(TestBackend::new(140, 30)).unwrap();
    for index in dividers {
        let row = &app.rows[index];
        for layout in [DiffLayout::Unified, DiffLayout::Split] {
            app.prefs.layout = layout;
            terminal
                .draw(|f| paint_row(f, row, Rect::new(0, 0, 140, 1), false, &app, app.theme()))
                .unwrap();
            assert_eq!(terminal.backend().buffer()[(139, 0)].symbol(), "─");
            assert!(row.selected_anchor(layout, Side::Left).is_none());
            assert!(row.selected_anchor(layout, Side::Right).is_none());
        }
        app.cursor = index;
        press(&mut app, 'c');
        assert!(app.editor.is_none());
    }
}

#[test]
fn long_divider_suffix_is_visible_at_max_scroll() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.files[0].path = format!("{}_LONG_FILE_TAIL.rs", "segment_".repeat(30));
    app.receive(0, Ok(Response::Loaded(pr)));
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    app.cursor = app
        .rows
        .iter()
        .position(|r| r.divider && r.file == Some(0))
        .unwrap();
    for _ in 0..100 {
        press(&mut app, 'l');
    }
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
    let text = row_text(&terminal, geometry.content, y);
    assert!(text.contains("_LONG_FILE_TAIL.rs"), "{text}");
    assert!(text.contains("+5 -1"), "{text}");
}

fn finish_syntax(app: &mut App) {
    let start = std::time::Instant::now();
    while app.syntax_status().is_some() {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            app.syntax_status()
        );
        app.poll_syntax();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
#[test]
fn late_syntax_colors_real_cells_without_touching_active_review_or_source_selection() {
    let (_dir, mut app) = fixture();
    app.jump_diff();
    let expected = app.current_anchor().cloned();
    press(&mut app, 'c');
    for c in "keep this draft".chars() {
        press(&mut app, c);
    }
    finish_syntax(&mut app);
    assert_eq!(app.current_anchor(), expected.as_ref());
    assert_eq!(
        app.editor.as_ref().unwrap().text.lines(),
        &["keep this draft"]
    );
    assert_eq!(
        app.draft.as_ref().unwrap().comments[0].body,
        "keep this draft"
    );
    app.key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::NONE,
    ));
    let row = &app.rows[app.cursor];
    let mut terminal = Terminal::new(TestBackend::new(120, 3)).unwrap();
    terminal
        .draw(|f| paint_row(f, row, Rect::new(0, 0, 120, 1), true, &app, app.theme()))
        .unwrap();
    let mut colors: Vec<_> = (16..95)
        .filter(|&x| terminal.backend().buffer()[(x, 0)].symbol() != " ")
        .map(|x| format!("{:?}", terminal.backend().buffer()[(x, 0)].fg))
        .collect();
    colors.sort();
    colors.dedup();
    assert!(colors.len() >= 3, "rendered syntax colors: {colors:?}");
}
#[test]
fn accepted_same_identity_snapshot_replaces_both_text_and_syntax() {
    let (_dir, mut app) = fixture();
    finish_syntax(&mut app);
    let mut pr = demo::pull_request(); // same PR, path, base and head
    let patch = "@@ -0,0 +1,2 @@\n+// updated source\n+let changed = \"NEW\";\n";
    pr.files[0].lines = crate::domain::parse_patch(patch).unwrap();
    pr.files[0].patch = Some(patch.into());
    app.receive(0, Ok(Response::Loaded(pr)));
    finish_syntax(&mut app);
    let sources: Vec<_> = app.rows.iter().filter_map(|r| r.right.as_ref()).collect();
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[1].text, "let changed = \"NEW\";");
    assert_eq!(sources[1].rich.to_string(), sources[1].text);
    assert_eq!(sources[1].anchor.line(), 2);
}
#[test]
fn token_style_boundaries_cannot_shrink_scroll_extent_or_hide_emoji_suffix() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    let source = format!("{}_EMOJI_TAIL", "❤️".repeat(40));
    let patch = format!("@@ -0,0 +1 @@\n+{source}\n");
    pr.files[0].lines = crate::domain::parse_patch(&patch).unwrap();
    pr.files[0].patch = Some(patch);
    app.receive(0, Ok(Response::Loaded(pr)));
    let index = app.rows.iter().position(|r| r.right.is_some()).unwrap();
    let plain_width = app.rows[index].width(DiffLayout::Unified);
    let mut spans = Vec::new();
    for _ in 0..40 {
        spans.push(Span::styled("❤", Style::default().fg(Color::Red)));
        spans.push(Span::styled("\u{fe0f}", Style::default().fg(Color::Blue)));
    }
    spans.push(Span::raw("_EMOJI_TAIL"));
    // Functional styled-token input at the document/renderer boundary.
    app.rows[index].right.as_mut().unwrap().rich = std::sync::Arc::new(Line::from(spans));
    assert_eq!(app.rows[index].width(DiffLayout::Unified), plain_width);
    app.horizontal = plain_width - 50 + 2;
    let mut terminal = Terminal::new(TestBackend::new(50, 2)).unwrap();
    terminal
        .draw(|f| {
            paint_row(
                f,
                &app.rows[index],
                Rect::new(0, 0, 50, 1),
                true,
                &app,
                app.theme(),
            )
        })
        .unwrap();
    assert!(row_text(&terminal, Rect::new(0, 0, 50, 1), 0).contains("_EMOJI_TAIL"));
}
