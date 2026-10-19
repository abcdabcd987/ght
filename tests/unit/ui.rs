use super::*;

#[test]
fn git_progress_has_its_own_row_without_hiding_save_failure_at_minimum_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        crate::drafts::DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(crate::demo::pull_request())));
    app.local.enabled = true;
    app.local.status = "Git: Receiving objects: 42%".into();
    app.status = "SAVE FAILED: preserve these words".into();
    app.unsaved = true;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(55, 12)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let text = buffer
        .content
        .iter()
        .map(|c| c.symbol())
        .collect::<String>();
    assert!(text.contains("SAVE FAILED: preserve these words"));
    assert!(text.contains("Git: Receiving objects: 42%"));
    assert!(text.contains("UNSAVED"));
    assert!(!app.input_suspended);
}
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
fn empty_split_cells_keep_a_distinct_gutter_and_selection_retains_source_tint() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    let row = app
        .rows
        .iter()
        .find(|r| r.left.is_none() && r.right.is_some())
        .unwrap();
    let mut terminal = Terminal::new(TestBackend::new(40, 2)).unwrap();
    terminal
        .draw(|f| {
            paint_row(
                f,
                row,
                Rect::new(0, 0, 40, 1),
                false,
                &app,
                app.theme(),
                &mut PaintColors::default(),
            )
        })
        .unwrap();
    assert_eq!(terminal.backend().buffer()[(0, 0)].bg, rgb(app.theme().bg));
    assert_eq!(
        terminal.backend().buffer()[(15, 0)].bg,
        rgb(app.theme().gap)
    );
    assert_eq!(
        terminal.backend().buffer()[(39, 0)].bg,
        rgb(app.theme().added_bg)
    );
    terminal
        .draw(|f| {
            paint_row(
                f,
                row,
                Rect::new(0, 0, 40, 1),
                true,
                &app,
                app.theme(),
                &mut PaintColors::default(),
            )
        })
        .unwrap();
    for (x, bg) in [
        (0, app.theme().bg),
        (15, app.theme().gap),
        (39, app.theme().added_bg),
    ] {
        assert_eq!(
            terminal.backend().buffer()[(x, 0)].bg,
            rgb(app.theme().cursor(bg))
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
fn selected_source_tint_covers_each_half_without_tinting_the_divider() {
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
            let row = &app.rows[app.cursor];
            for x in geometry.content.x..geometry.content.right() {
                let split = app.prefs.layout == DiffLayout::Split;
                let half = geometry.content.width.saturating_sub(1) / 2;
                let divider = geometry.content.x + half;
                let (cell, local_x) = if split {
                    if x == divider {
                        assert_eq!(terminal.backend().buffer()[(x, y)].bg, rgb(app.theme().bg));
                        continue;
                    }
                    if x < divider {
                        (row.left.as_ref(), x - geometry.content.x)
                    } else {
                        (row.right.as_ref(), x - divider - 1)
                    }
                } else {
                    (
                        row.left.as_ref().or(row.right.as_ref()),
                        x - geometry.content.x,
                    )
                };
                let gutter = if split {
                    row.gutter_digits + 2
                } else {
                    row.unified_gutter().len()
                };
                let background = if (local_x as usize) < gutter {
                    app.theme().bg
                } else if let Some(cell) = cell {
                    match cell.kind {
                        LineKind::Added => app.theme().added_bg,
                        LineKind::Removed => app.theme().removed_bg,
                        _ => app.theme().bg,
                    }
                } else {
                    app.theme().gap
                };
                assert_eq!(
                    terminal.backend().buffer()[(x, y)].bg,
                    rgb(app.theme().cursor(background)),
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
        .position(|e| e.directory().is_some())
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
fn sidebar_keyboard_resizing_cannot_accumulate_invisible_width() {
    let (_dir, mut app) = fixture();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    for _ in 0..80 {
        press(&mut app, ']');
    }
    let mut before = Geometry::default();
    terminal.draw(|f| before = draw(f, &mut app)).unwrap();
    assert_eq!(app.prefs.sidebar_width, app.sidebar_width_limit);
    press(&mut app, '[');
    let mut after = Geometry::default();
    terminal.draw(|f| after = draw(f, &mut app)).unwrap();
    assert_eq!(after.divider + 4, before.divider);

    // A previously wide preference must not make narrowing inert after resize.
    app.prefs.sidebar_width = 180;
    terminal.resize(Rect::new(0, 0, 80, 36)).unwrap();
    terminal.draw(|f| before = draw(f, &mut app)).unwrap();
    press(&mut app, '[');
    terminal.draw(|f| after = draw(f, &mut app)).unwrap();
    assert_eq!(after.divider + 4, before.divider);
    assert_eq!(
        crate::preferences::Preferences::load(std::path::Path::new(&app.state_path()))
            .unwrap()
            .sidebar_width,
        app.prefs.sidebar_width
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
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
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
            .filter(|r| r.anchor.is_none() && r.kind == LineKind::Meta && r.band.is_none())
            // Authored demo table rows intentionally exceed prose width.
            .filter(|r| !r.text.starts_with(['┌', '│', '├', '└']))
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
        .position(|e| e.directory() == Some("tests"))
        .unwrap();
    press(&mut app, 'K');
    assert!(!app.collapsed.contains("src"));
    assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(0));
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
            row_text(
                &terminal,
                geometry.sidebar,
                geometry.sidebar.y + (app.sidebar_cursor - geometry.sidebar_start) as u16
            )
            .contains("_PATH_TAIL.rs")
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
            .draw(|f| {
                paint_row(
                    f,
                    row,
                    Rect::new(0, 0, 160, 1),
                    selected,
                    &app,
                    app.theme(),
                    &mut PaintColors::default(),
                )
            })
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
        .filter(|(_, r)| r.is_divider())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        dividers.len(),
        6 + crate::activity::blocks(
            &app.pr.as_ref().unwrap().discussion,
            app.pr.as_ref().unwrap().discussion_state
        )
        .len()
            + app
                .rows
                .iter()
                .filter(|r| matches!(r.band, Some(crate::document::Band::Thread(_))))
                .count()
    );
    let mut terminal = Terminal::new(TestBackend::new(140, 30)).unwrap();
    for index in dividers {
        let row = &app.rows[index];
        for layout in [DiffLayout::Unified, DiffLayout::Split] {
            app.prefs.layout = layout;
            terminal
                .draw(|f| {
                    paint_row(
                        f,
                        row,
                        Rect::new(0, 0, 140, 1),
                        false,
                        &app,
                        app.theme(),
                        &mut PaintColors::default(),
                    )
                })
                .unwrap();
            if row.statistics.is_none() {
                let right_only = row.is_split_right(layout);
                assert_eq!(
                    terminal.backend().buffer()[(139, 0)].symbol(),
                    if right_only && row.width(layout) > 70 {
                        "›"
                    } else {
                        "─"
                    }
                );
                if right_only {
                    // The divider fills only the right column; long metadata
                    // uses the same explicit overflow cue as other prose.
                    assert!((0..70).all(|x| terminal.backend().buffer()[(x, 0)].symbol() == " "));
                    assert_eq!(terminal.backend().buffer()[(70, 0)].symbol(), "─");
                    assert_eq!(terminal.backend().buffer()[(0, 0)].bg, rgb(app.theme().gap));
                } else {
                    assert_eq!(terminal.backend().buffer()[(0, 0)].symbol(), "─");
                }
            }
            assert_eq!(
                terminal.backend().buffer()[(139, 0)].bg,
                rgb(app.theme().panel)
            );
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
        .position(|r| r.is_divider() && r.file == Some(0))
        .unwrap();
    press(&mut app, 'z');
    for _ in 0..100 {
        press(&mut app, 'l');
    }
    terminal.draw(|f| geometry = draw(f, &mut app)).unwrap();
    let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
    let text = row_text(&terminal, geometry.content, y);
    assert!(text.contains("_LONG_FILE_TAIL.rs"), "{text}");
    assert!(text.contains("+5 −1"), "{text}");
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

fn tall_fixture() -> (tempfile::TempDir, App) {
    let (dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.summary.body = "A long source fixture.".into();
    let patch = format!(
        "@@ -1,100 +1,100 @@\n{}",
        (1..=100)
            .map(|i| format!(" source_{i}\n"))
            .collect::<String>()
    );
    pr.files[0].lines = crate::domain::parse_patch(&patch).unwrap();
    pr.files[0].patch = Some(patch);
    app.receive(0, Ok(Response::Loaded(pr)));
    (dir, app)
}
fn click(app: &mut App, g: Geometry, x: u16, y: u16) {
    use crossterm::event::*;
    mouse(
        app,
        g,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
    );
}
#[test]
fn selection_edges_mouse_clicks_and_wheel_have_independent_viewport_contracts() {
    use crossterm::event::*;
    let (_dir, mut app) = tall_fixture();
    let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    press(&mut app, 'd');
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    let top = g.content_start;
    // A stationary pointer selects the visible line; repeated clicks never jump it.
    for _ in 0..3 {
        click(&mut app, g, g.content.x + 15, g.content.y + 8);
        terminal.draw(|f| g = draw(f, &mut app)).unwrap();
        assert_eq!(g.content_start, top);
        assert_eq!(app.cursor, top + 8);
    }
    let anchor = app.current_anchor().unwrap().clone();
    mouse(
        &mut app,
        g,
        MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: g.content.x + 15,
            row: g.content.y + 8,
            modifiers: KeyModifiers::NONE,
        },
    );
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    assert_eq!(g.content_start, top + 3);
    assert_eq!(app.current_anchor(), Some(&anchor));
    let old_top = g.content_start;
    while app.cursor + 1 < old_top + g.content.height as usize {
        press(&mut app, 'j');
        assert_eq!(app.content_view.top, old_top);
    }
    press(&mut app, 'j');
    assert_eq!(app.content_view.top, old_top + 1);
    app.scroll_vertical(100);
    let draft = serde_json::to_string(&app.draft).unwrap();
    press(&mut app, 'c');
    assert!(app.editor.is_none());
    assert!(app.status.contains("off-screen"));
    assert_eq!(serde_json::to_string(&app.draft).unwrap(), draft);
    press(&mut app, 'z');
    press(&mut app, 'c');
    assert!(app.editor.is_some());
}
#[test]
fn late_coloring_preserves_scrolled_offscreen_selection_and_band_viewport() {
    let (_dir, mut app) = tall_fixture();
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    press(&mut app, 'd');
    app.scroll_vertical(30);
    let anchor = app.current_anchor().cloned();
    let top = app.content_view.top;
    finish_syntax(&mut app);
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    assert_eq!(app.content_view.top, top);
    assert_eq!(app.current_anchor(), anchor.as_ref());
    assert!(!app.content_view.contains(app.cursor));
}
#[test]
fn menu_mouse_and_keys_share_actions_without_bypassing_review_preview() {
    use crossterm::event::*;
    let (_dir, mut app) = fixture();
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    click(&mut app, g, g.menus[1].x + 1, 0);
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    click(&mut app, g, g.menu_popup.x + 2, g.menu_popup.y + 2);
    assert_eq!(app.prefs.layout, DiffLayout::Split);
    assert!(app.menu.is_none());
    app.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    for _ in 0..3 {
        app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    }
    for _ in 0..4 {
        app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    }
    assert!(
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .is_none()
    );
    assert!(
        app.editor
            .as_ref()
            .is_some_and(|e| e.target == EditTarget::Review)
    );
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(app.review_dialog.is_some());
    assert!(
        app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE))
            .is_none()
    ); // demo protects final boundary
    assert!(matches!(
        app.draft.as_ref().unwrap().submission,
        SubmissionState::Idle
    ));
}
#[test]
fn chrome_keeps_pr_identity_stats_and_operational_errors_over_preferences_warning() {
    let (_dir, mut app) = fixture();
    app.view_error = Some("corrupt preferences".into());
    let mut terminal = Terminal::new(TestBackend::new(160, 30)).unwrap();
    for message in [
        "SAVE FAILED: disk unavailable",
        "Exported private draft recovery file: /tmp/recovery.json",
    ] {
        app.status = message.into();
        terminal
            .draw(|f| {
                draw(f, &mut app);
            })
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        for expected in [
            "OPEN",
            "Expire cached entries",
            "main ← fix/cache-expiry",
            "2 files",
            message,
        ] {
            assert!(text.contains(expected), "{expected}");
        }
        assert!(!text.contains(&app.state_path()));
    }
    press(&mut app, 'i');
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    let text = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect::<String>();
    assert!(text.contains(&app.state_path()));
    assert!(text.contains("corrupt preferences"));
}
#[test]
fn right_edge_padding_keeps_chrome_stats_and_footer_inside_terminal() {
    let (_dir, mut app) = fixture();
    for width in [55, 90, 120, 213] {
        let mut terminal = Terminal::new(TestBackend::new(width, 30)).unwrap();
        terminal
            .draw(|f| {
                draw(f, &mut app);
            })
            .unwrap();
        assert!(!app.input_suspended);
        for y in 0..30 {
            assert_eq!(
                terminal.backend().buffer()[(width - 1, y)].symbol(),
                " ",
                "width={width},row={y}"
            );
        }
    }
}
#[test]
fn file_jumps_reveal_sidebar_selection_beyond_viewport_and_open_collapsed_ancestors() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    let source = pr.files[0].clone();
    pr.files = (0..45)
        .map(|i| {
            let mut f = source.clone();
            f.path = format!("dir{i:02}/file.rs");
            f
        })
        .collect();
    app.receive(0, Ok(Response::Loaded(pr)));
    press(&mut app, 'f'); // tree
    app.collapsed.insert("dir30".into());
    app.rebuild_sidebar();
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    for _ in 0..30 {
        press(&mut app, 'J');
    }
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    assert_eq!(app.file, 30);
    assert!(!app.collapsed.contains("dir30"));
    assert!(app.sidebar_view.contains(app.sidebar_cursor));
    let y = g.sidebar.y + (app.sidebar_cursor - g.sidebar_start) as u16;
    assert!(row_text(&terminal, g.sidebar, y).contains("file.rs"));
    assert_eq!(terminal.backend().buffer()[(g.sidebar.x, y)].symbol(), "▌");
}
#[test]
fn sidebar_has_fixed_aligned_stats_in_tree_and_flat_and_headers_are_right_aligned() {
    let (_dir, mut app) = fixture();
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    for _ in 0..2 {
        let mut g = Geometry::default();
        terminal.draw(|f| g = draw(f, &mut app)).unwrap();
        for (index, entry) in app
            .sidebar_entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.file().is_some())
        {
            let y = g.sidebar.y + (index - g.sidebar_start) as u16;
            let text = row_text(&terminal, g.sidebar, y);
            let file = &app.pr.as_ref().unwrap().files[entry.file().unwrap()];
            assert!(text.contains(crate::sidebar::status(&file.status)));
            assert!(
                text.ends_with(&format!("+{} −{}", file.additions, file.deletions)),
                "{text:?}"
            );
        }
        press(&mut app, 'f');
    }
}
#[test]
fn blank_draft_tail_cannot_select_an_unpainted_draft() {
    let (_dir, mut app) = fixture();
    app.jump_diff();
    let anchor = app.current_anchor().unwrap().clone();
    app.draft.as_mut().unwrap().comments = (1..30)
        .map(|id| crate::drafts::InlineDraft {
            id,
            anchor: anchor.clone(),
            body: format!("draft {id}"),
            staged: false,
        })
        .collect();
    press(&mut app, 'D');
    let mut terminal = Terminal::new(TestBackend::new(100, 25)).unwrap();
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    assert_eq!(g.sidebar.height % 2, 1);
    click(&mut app, g, g.sidebar.x + 5, g.sidebar.bottom() - 1);
    assert_eq!(app.selected_draft, 0);
    press(&mut app, ' ');
    assert!(
        app.draft
            .as_ref()
            .unwrap()
            .comments
            .iter()
            .all(|c| !c.staged)
    );
}
#[test]
fn diagnostic_recovery_details_are_scrollable_at_minimum_size() {
    let (_dir, mut app) = fixture();
    app.status = format!("SAVE FAILED: {} END_OF_ERROR", "long message ".repeat(40));
    let mut terminal = Terminal::new(TestBackend::new(55, 12)).unwrap();
    press(&mut app, 'i');
    let mut seen = String::new();
    for _ in 0..40 {
        terminal
            .draw(|f| {
                draw(f, &mut app);
            })
            .unwrap();
        seen.push_str(
            &terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>(),
        );
        press(&mut app, 'j');
    }
    assert!(seen.contains("END_OF_ERROR"));
    assert!(seen.contains(&app.state_path()));
    assert!(seen.contains("github-dark-default"));
    assert!(app.diagnostics.is_some());
}
#[test]
fn resizing_preserves_file_hunk_and_gap_at_viewport_top() {
    let (_dir, mut app) = tall_fixture();
    app.pr.as_mut().unwrap().summary.body = "long description ".repeat(60);
    app.rebuild_rows();
    for band in [crate::document::Band::File, crate::document::Band::Hunk] {
        let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
        terminal
            .draw(|f| {
                draw(f, &mut app);
            })
            .unwrap();
        let top = app.rows.iter().position(|r| r.band == Some(band)).unwrap();
        app.content_view.top = top;
        app.cursor = app
            .rows
            .iter()
            .enumerate()
            .skip(top)
            .find(|(_, r)| r.anchor.is_some())
            .unwrap()
            .0;
        let anchor = app.current_anchor().cloned();
        let title = app.rows[top].text.clone();
        let mut narrow = Terminal::new(TestBackend::new(70, 24)).unwrap();
        narrow
            .draw(|f| {
                draw(f, &mut app);
            })
            .unwrap();
        assert_eq!(app.rows[app.content_view.top].text, title);
        assert_eq!(app.current_anchor(), anchor.as_ref());
    }
}
#[test]
fn long_hunk_suffix_remains_reachable_at_maximum_horizontal_scroll() {
    let (_dir, mut app) = fixture();
    let line = app.pr.as_mut().unwrap().files[0]
        .lines
        .iter_mut()
        .find(|l| l.kind == LineKind::Hunk)
        .unwrap();
    line.text
        .push_str(&format!(" {}_HUNK_TAIL", "scope".repeat(40)));
    app.rebuild_rows();
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    let index = app
        .rows
        .iter()
        .position(|r| r.kind == LineKind::Hunk)
        .unwrap();
    app.select_content(index, None);
    app.scroll_horizontal(isize::MAX);
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    let text = row_text(
        &terminal,
        g.content,
        g.content.y + (app.cursor - g.content_start) as u16,
    );
    assert!(text.contains("_HUNK_TAIL"), "{text:?}");
}
#[test]
fn equal_size_context_gaps_keep_distinct_viewport_identity_after_color_and_reflow() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.summary.body = "description wrapping ".repeat(80);
    let patch = format!(
        "@@ -10 +10 @@\n a\n@@ -20,100 +20,100 @@\n{}",
        (0..100).map(|i| format!(" b{i}\n")).collect::<String>()
    );
    pr.files[0].lines = crate::domain::parse_patch(&patch).unwrap();
    pr.files[0].patch = Some(patch);
    app.receive(0, Ok(Response::Loaded(pr)));
    let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
    terminal
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    let gaps = app
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r.band, Some(crate::document::Band::Gap { .. })))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert_eq!(app.rows[gaps[0]].text, app.rows[gaps[1]].text);
    let identity = app.rows[gaps[1]].band;
    app.content_view.top = gaps[1];
    app.cursor = gaps[1] + 2;
    finish_syntax(&mut app);
    assert_eq!(app.rows[app.content_view.top].band, identity);
    let mut narrow = Terminal::new(TestBackend::new(70, 24)).unwrap();
    narrow
        .draw(|f| {
            draw(f, &mut app);
        })
        .unwrap();
    assert_eq!(app.rows[app.content_view.top].band, identity);
}
#[test]
fn intraline_changed_fragments_are_visible_in_real_renderer_and_horizontal_clipping() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    let prefix = "value = ".repeat(15);
    let patch = format!("@@ -1 +1 @@\n-{prefix}old_tail\n+{prefix}new_tail\n");
    pr.files[0].lines = crate::domain::parse_patch(&patch).unwrap();
    pr.files[0].patch = Some(patch);
    app.receive(0, Ok(Response::Loaded(pr)));
    press(&mut app, '2');
    finish_syntax(&mut app);
    let mut terminal = Terminal::new(TestBackend::new(130, 24)).unwrap();
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    app.jump_diff();
    app.scroll_horizontal(isize::MAX);
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    let y = g.content.y + (app.cursor - g.content_start) as u16;
    let text = row_text(&terminal, g.content, y);
    assert!(
        text.contains("old_tail") && text.contains("new_tail"),
        "{text}"
    );
    for expected in [app.theme().added_emphasis, app.theme().removed_emphasis] {
        assert!(
            (g.content.x..g.content.right()).any(
                |x| terminal.backend().buffer()[(x, y)].bg == rgb(app.theme().cursor(expected))
            )
        );
    }
    assert_eq!(app.current_anchor().unwrap().line(), 1);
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
        .draw(|f| {
            paint_row(
                f,
                row,
                Rect::new(0, 0, 120, 1),
                true,
                &app,
                app.theme(),
                &mut PaintColors::default(),
            )
        })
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
fn recolor_preserves_unequal_split_cells_left_context_geometry_and_landmarks() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    press(&mut app, 'v');
    app.side = Side::Left;
    app.cursor = app
        .rows
        .iter()
        .position(|r| r.kind == LineKind::Context)
        .unwrap();
    app.content_view.top = app.cursor.saturating_sub(1);
    let anchor = app.current_anchor().cloned();
    let top = app.content_view.top;
    let shape = |app: &App| {
        app.rows
            .iter()
            .map(|r| {
                (
                    r.text.clone(),
                    r.file,
                    r.band,
                    r.width(app.prefs.layout),
                    r.left.as_ref().map(|c| (c.text.clone(), c.anchor.clone())),
                    r.right.as_ref().map(|c| (c.text.clone(), c.anchor.clone())),
                )
            })
            .collect::<Vec<_>>()
    };
    let before = shape(&app);
    finish_syntax(&mut app);
    assert_eq!(shape(&app), before);
    assert_eq!(app.current_anchor(), anchor.as_ref());
    assert_eq!(app.content_view.top, top);
    assert!(
        app.rows
            .iter()
            .any(|r| r.left.is_none() && r.right.is_some())
    );
    for row in &app.rows {
        for cell in row.left.iter().chain(row.right.iter()) {
            assert_eq!(cell.rich.to_string(), cell.text);
            assert!(cell.text.is_empty() || !cell.rich.spans.is_empty());
        }
    }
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
                &mut PaintColors::default(),
            )
        })
        .unwrap();
    assert!(row_text(&terminal, Rect::new(0, 0, 50, 1), 0).contains("_EMOJI_TAIL"));
}

#[test]
fn github_light_renderer_keeps_named_hues_and_uses_stronger_semantic_rails() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    let patch =
        "@@ -1,2 +1,2 @@\n def calculate(limit=10):\n-    return \"old\"\n+    return \"new\"\n";
    pr.files.truncate(1);
    pr.files[0].path = "palette.py".into();
    pr.files[0].patch = Some(patch.into());
    pr.files[0].lines = crate::domain::parse_patch(patch).unwrap();
    app.receive(0, Ok(Response::Loaded(pr)));
    app.set_theme("github-light").unwrap();
    press(&mut app, '2');
    let mut terminal = Terminal::new(TestBackend::new(160, 30)).unwrap();
    let mut g = Geometry::default();
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    finish_syntax(&mut app);
    app.jump_diff();
    app.focus = Focus::Files; // inspect the ordinary, non-cursor source colors
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    let y = g.content.y + (app.cursor - g.content_start) as u16;
    let content = row_text(&terminal, g.content, y);
    for (token, color) in [
        ("def", [215, 58, 73]),
        ("calculate", [111, 66, 193]),
        ("limit", [227, 98, 9]),
        ("10", [0, 92, 197]),
    ] {
        // The preceding UTF-8 rail means byte positions are not screen columns.
        let before = &content[..content.find(token).unwrap()];
        let x = g.content.x + unicode_width::UnicodeWidthStr::width(before) as u16;
        assert_eq!(
            terminal.backend().buffer()[(x, y)].fg,
            rgb(color),
            "{token}"
        );
    }
    let raw = app.rows[app.cursor].right.as_ref().unwrap().rich.clone();
    app.focus = Focus::Content;
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    assert_eq!(
        app.rows[app.cursor].right.as_ref().unwrap().rich.spans,
        raw.spans
    );
    let row = app
        .rows
        .iter()
        .position(|r| r.left.as_ref().is_some_and(|c| c.kind == LineKind::Removed))
        .unwrap();
    app.select_content(row, Some(Side::Right));
    terminal.draw(|f| g = draw(f, &mut app)).unwrap();
    let y = g.content.y + (row - g.content_start) as u16;
    let half = g.content.width.saturating_sub(1) / 2;
    let digits = app.rows[row].gutter_digits as u16;
    for (x, sign) in [(g.content.x, "-"), (g.content.x + half + 1, "+")] {
        assert_eq!(terminal.backend().buffer()[(x + digits, y)].symbol(), sign);
        assert_eq!(
            terminal.backend().buffer()[(x + digits + 1, y)].symbol(),
            "▌"
        );
    }
    assert_eq!(
        terminal.backend().buffer()[(g.content.x + half + 1 + digits + 1, y)].fg,
        rgb(app.theme().accent)
    );
}
