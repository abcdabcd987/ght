use super::*;
use crate::{demo, drafts::DraftStore};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    (dir, app)
}
fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    assert!(app.key(KeyEvent::new(code, modifiers)).is_none());
}
fn press(app: &mut App, c: char) {
    key(app, KeyCode::Char(c), KeyModifiers::NONE);
}
fn render(terminal: &mut Terminal<TestBackend>, app: &mut App) -> Geometry {
    let mut geometry = Geometry::default();
    terminal.draw(|frame| geometry = draw(frame, app)).unwrap();
    geometry
}
fn text(terminal: &Terminal<TestBackend>, area: Rect) -> String {
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn select_replacement(app: &mut App, side: Side) {
    let index = app
        .rows
        .iter()
        .position(|r| match side {
            Side::Left => r.left.as_ref().is_some_and(|c| c.kind == LineKind::Removed),
            Side::Right => r.right.as_ref().is_some_and(|c| c.kind == LineKind::Added),
        })
        .unwrap();
    app.select_content(index, Some(side));
    app.focus = Focus::Content;
    app.content_view.top = index.saturating_sub(2);
}

#[test]
fn inline_composition_is_source_anchored_in_both_layouts_sides_and_themes() {
    for theme in ["github-light", "github-dark-default"] {
        for layout in ['1', '2'] {
            for side in [Side::Left, Side::Right] {
                let (_dir, mut app) = fixture();
                app.set_theme(theme).unwrap();
                press(&mut app, layout);
                let mut terminal = Terminal::new(TestBackend::new(150, 24)).unwrap();
                render(&mut terminal, &mut app);
                select_replacement(&mut app, side);
                let anchor = app.current_anchor().unwrap().clone();
                let len = app.rows.len();
                press(&mut app, 'c');
                app.paste("Check the exact boundary.\nPreserve 世界 and 👩‍💻.");
                let g = render(&mut terminal, &mut app);
                let editor = app.editor.as_ref().unwrap();
                let row = editor.row.unwrap();
                assert_eq!(editor.anchor.as_ref(), Some(&anchor));
                assert_eq!(app.current_anchor(), Some(&anchor));
                assert_eq!(app.rows.len(), len);
                assert_eq!(g.editor.y, g.content.y + (row - g.content_start + 1) as u16);
                assert!(text(&terminal, g.editor).contains("Check the exact boundary."));
                assert!(text(&terminal, g.editor).contains(&format!(
                    "{}{}",
                    if side == Side::Left { "L" } else { "R" },
                    anchor.line()
                )));
                if layout == '2' {
                    let half = g.content.width.saturating_sub(1) / 2;
                    assert_eq!(
                        g.editor.x,
                        if side == Side::Left {
                            g.content.x
                        } else {
                            g.content.x + half + 1
                        }
                    );
                    assert!(g.editor.width < g.content.width);
                    let opposite = Rect::new(
                        if side == Side::Left {
                            g.content.x + half + 1
                        } else {
                            g.content.x
                        },
                        g.editor.y,
                        half,
                        g.editor.height,
                    );
                    assert!(text(&terminal, opposite).trim().is_empty());
                } else {
                    assert_eq!(g.editor.x, g.content.x);
                    assert_eq!(g.editor.width, g.content.width);
                }
                // The row below the inserted editor is exactly the next source
                // row, not an editor-space offset interpreted as a source index.
                assert!(g.editor.bottom() < g.content.bottom());
                let mut reference = Terminal::new(TestBackend::new(g.content.width, 1)).unwrap();
                reference
                    .draw(|frame| {
                        paint_row(
                            frame,
                            &app.rows[row + 1],
                            Rect::new(0, 0, g.content.width, 1),
                            false,
                            &app,
                            app.theme(),
                            &mut PaintColors::default(),
                        )
                    })
                    .unwrap();
                assert_eq!(
                    text(
                        &terminal,
                        Rect::new(g.content.x, g.editor.bottom(), g.content.width, 1)
                    ),
                    text(&reference, Rect::new(0, 0, g.content.width, 1))
                );
                let body = app.draft.as_ref().unwrap().comments[0].body.clone();
                key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
                assert!(app.editor.is_none());
                assert!(!app.draft.as_ref().unwrap().comments[0].staged);
                assert_eq!(app.draft.as_ref().unwrap().comments[0].body, body);
                assert_eq!(app.current_anchor(), Some(&anchor));
            }
        }
    }
}

#[test]
fn inline_growth_at_bottom_and_minimum_size_keeps_source_input_and_status_visible() {
    for (width, height) in [(55, 12), (120, 18), (160, 36)] {
        let (_dir, mut app) = fixture();
        app.local.enabled = true;
        app.local.status = "Git: Receiving objects: 42%".into();
        press(&mut app, '2');
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        render(&mut terminal, &mut app);
        select_replacement(&mut app, Side::Right);
        app.content_view.top = app.cursor.saturating_sub(app.content_view.height - 1);
        press(&mut app, 'c');
        let anchor = app.current_anchor().unwrap().clone();
        let first = render(&mut terminal, &mut app);
        app.paste(
            &(0..30)
                .map(|i| format!("line {i}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let g = render(&mut terminal, &mut app);
        assert!(!app.input_suspended);
        assert!(g.editor.height >= first.editor.height && g.editor.height <= 10);
        assert!(g.editor.y > g.content.y);
        assert!(g.editor.bottom() <= g.content.bottom());
        assert!(
            text(&terminal, g.editor).contains("line 29"),
            "{}",
            text(&terminal, g.editor)
        );
        assert!(
            text(&terminal, Rect::new(0, 0, width, height)).contains("Git: Receiving objects: 42%")
        );
        assert_eq!(app.current_anchor(), Some(&anchor));
        let top = app.content_view.top;
        render(&mut terminal, &mut app);
        assert_eq!(app.content_view.top, top); // stable redraw, no recenter loop
        if width == 55 {
            assert_eq!(g.editor.width, g.content.width); // narrow inline fallback, not popup
        }
        key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert!(app.editor.is_none());
        assert!(app.draft.as_ref().unwrap().comments[0].staged);
        assert!(app.review_dialog.is_none()); // stage is not publish
    }
}

#[test]
fn reopening_a_saved_comment_reveals_its_file_and_original_side_without_changing_preferences() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    let mut terminal = Terminal::new(TestBackend::new(130, 30)).unwrap();
    render(&mut terminal, &mut app);
    select_replacement(&mut app, Side::Left);
    let anchor = app.current_anchor().unwrap().clone();
    press(&mut app, 'c');
    app.paste("Saved on the old side.");
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    press(&mut app, 'J');
    assert_eq!(app.file, 1);
    app.collapsed.insert("src".into());
    press(&mut app, 'D');
    app.selected_draft = 1;
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let g = render(&mut terminal, &mut app);
    assert_eq!(app.file, 0);
    assert!(!app.collapsed.contains("src"));
    assert_eq!(app.prefs.layout, DiffLayout::Split);
    assert!(!app.prefs.all_files);
    assert_eq!(app.side, Side::Left);
    assert_eq!(app.current_anchor(), Some(&anchor));
    assert!(app.editor.as_ref().unwrap().row.is_some());
    assert!(text(&terminal, g.editor).contains("Saved on the old side."));
}

#[test]
fn old_revision_and_missing_source_drafts_detach_instead_of_attaching_to_nearby_lines() {
    for missing in [false, true] {
        let (_dir, mut app) = fixture();
        let mut terminal = Terminal::new(TestBackend::new(130, 30)).unwrap();
        render(&mut terminal, &mut app);
        select_replacement(&mut app, Side::Right);
        press(&mut app, 'c');
        app.paste("Keep this recovered draft.");
        let anchor = app.editor.as_ref().unwrap().anchor.clone().unwrap();
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        let mut replacement = demo::pull_request();
        if missing {
            replacement.files[0].lines.clear();
            replacement.files[0].coverage = crate::domain::PatchCoverage::Missing;
        } else {
            replacement.summary.head_sha = "f".repeat(40); // same path/side/line, different identity
        }
        app.receive(0, Ok(Response::Loaded(replacement)));
        press(&mut app, 'D');
        app.selected_draft = 1;
        key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        let g = render(&mut terminal, &mut app);
        assert!(app.editor.as_ref().unwrap().row.is_none());
        assert_eq!(app.editor.as_ref().unwrap().anchor.as_ref(), Some(&anchor));
        assert!(text(&terminal, g.editor).contains("DETACHED"));
        assert!(text(&terminal, g.editor).contains("Keep this recovered draft."));
        key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert!(app.editor.is_none());
        press(&mut app, 's');
        assert!(app.review_dialog.is_none());
        assert!(
            crate::domain::ReviewRequest::checked(
                app.pr.as_ref().unwrap(),
                &app.pr.as_ref().unwrap().summary.head_sha,
                &app.pr.as_ref().unwrap().base_sha,
                String::new(),
                crate::domain::ReviewDecision::Comment,
                vec![(anchor, "Keep this recovered draft.".into())],
            )
            .is_err()
        );
    }
}

#[test]
fn inline_failed_save_survives_reflow_late_color_and_discussion_with_immutable_target() {
    let (dir, mut app) = fixture();
    let mut terminal = Terminal::new(TestBackend::new(150, 30)).unwrap();
    render(&mut terminal, &mut app);
    select_replacement(&mut app, Side::Right);
    press(&mut app, 'c');
    let anchor = app.editor.as_ref().unwrap().anchor.clone();
    let target = app.editor.as_ref().unwrap().target;
    let root = std::path::PathBuf::from(app.state_path());
    let parked = dir.path().join("parked");
    std::fs::rename(&root, &parked).unwrap();
    std::fs::write(&root, "not a directory").unwrap();
    app.paste("Cannot lose 世界 👩‍💻.\nMore input.");
    let before = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    for code in [KeyCode::Esc, KeyCode::Char('s')] {
        key(
            &mut app,
            code,
            if code == KeyCode::Esc {
                KeyModifiers::NONE
            } else {
                KeyModifiers::CONTROL
            },
        );
        assert!(app.editor.is_some());
        assert!(app.unsaved);
    }
    // Ctrl+s may stage in memory before failed persistence, as before. Keep
    // the entire in-memory state stable through presentation-only arrivals.
    let staged = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    assert_eq!(before["comments"][0]["body"], staged["comments"][0]["body"]);
    let start = std::time::Instant::now();
    while app.syntax_status().is_some() {
        assert!(start.elapsed().as_secs() < 10);
        app.poll_syntax();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    app.set_sidebar_width(65);
    let pr = app.pr.as_ref().unwrap();
    app.receive(
        0,
        Ok(Response::Discussion(crate::github::DiscussionUpdate {
            number: pr.summary.number,
            head_sha: pr.summary.head_sha.clone(),
            base_sha: pr.base_sha.clone(),
            entries: vec![crate::domain::DiscussionEntry {
                author: "reviewer".into(),
                body: "late discussion".into(),
                ..Default::default()
            }],
            warnings: vec!["late warning".into()],
        })),
    );
    let g = render(&mut terminal, &mut app);
    assert!(text(&terminal, g.editor).contains("Cannot lose"));
    assert_eq!(app.editor.as_ref().unwrap().anchor, anchor);
    assert_eq!(app.editor.as_ref().unwrap().target, target);
    assert_eq!(
        serde_json::to_value(app.draft.as_ref().unwrap()).unwrap(),
        staged
    );
    assert!(app.unsaved);
    std::fs::remove_file(&root).unwrap();
    std::fs::rename(&parked, &root).unwrap();
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.editor.is_none());
    assert!(!app.unsaved);
}

#[test]
fn late_recovery_inserts_source_before_the_active_composer_without_retargeting_it() {
    use crate::{
        domain::PatchCoverage,
        local::{Recovery, Snapshot},
        local_worker::{Event, Reply},
    };
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.base_sha = "b".repeat(40);
    let mut recovered = pr.files[0].clone();
    recovered.coverage = PatchCoverage::Local;
    recovered.review_lines = Some(Vec::new());
    pr.files[0].coverage = PatchCoverage::Missing;
    pr.files[0].lines.clear();
    app.receive(0, Ok(Response::Loaded(pr)));
    app.prefs.all_files = true;
    app.rebuild_rows();
    let mut terminal = Terminal::new(TestBackend::new(150, 30)).unwrap();
    render(&mut terminal, &mut app);
    let row = app
        .rows
        .iter()
        .position(|r| r.file == Some(1) && r.right.is_some())
        .unwrap();
    app.select_content(row, Some(Side::Right));
    press(&mut app, 'c');
    app.paste("Bound to the test, not recovered source.");
    let g = render(&mut terminal, &mut app);
    let anchor = app.editor.as_ref().unwrap().anchor.clone();
    let draft = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    let mut projected = app.pr.as_ref().unwrap().clone();
    projected.files[0] = recovered.clone();
    let prepared = crate::projection::PreparedView::build(&projected, app.view_spec());
    app.receive_local(Event {
        snapshot: Snapshot::from_pr(app.pr.as_ref().unwrap()).unwrap(),
        id: 0,
        revision: None,
        result: Ok(Reply::Recovered(
            app.local.revision,
            Recovery {
                files: vec![recovered],
                notes: Vec::new(),
                projection: Some(Box::new(prepared)),
                syntax_contexts: Default::default(),
            },
        )),
    });
    let updated = render(&mut terminal, &mut app);
    assert!(app.editor.as_ref().unwrap().row.unwrap() > row);
    assert_eq!(app.editor.as_ref().unwrap().anchor, anchor);
    assert_eq!(app.current_anchor(), anchor.as_ref());
    assert_eq!(updated.editor.y, g.editor.y);
    assert!(text(&terminal, updated.editor).contains("Bound to the test"));
    assert_eq!(
        serde_json::to_value(app.draft.as_ref().unwrap()).unwrap(),
        draft
    );
}

#[test]
fn inline_space_and_outside_mouse_never_become_source_hits_or_change_the_comment_target() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    let mut terminal = Terminal::new(TestBackend::new(150, 30)).unwrap();
    render(&mut terminal, &mut app);
    select_replacement(&mut app, Side::Right);
    press(&mut app, 'c');
    app.paste("Text in the editor.");
    let g = render(&mut terminal, &mut app);
    let anchor = app.current_anchor().cloned();
    let view = app.content_view;
    let draft = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    for (column, row) in [
        (g.content.x, g.editor.y + 1),    // reserved opposite half
        (g.content.x, g.editor.bottom()), // source below insertion
        (g.sidebar.x + 2, g.sidebar.y),
        (g.editor.x + 2, g.editor.y + 1),
    ] {
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::ScrollDown,
        ] {
            assert!(
                mouse(
                    &mut app,
                    g,
                    MouseEvent {
                        kind,
                        column,
                        row,
                        modifiers: KeyModifiers::NONE
                    }
                )
                .is_none()
            );
        }
    }
    assert_eq!(app.current_anchor(), anchor.as_ref());
    assert_eq!(app.content_view, view);
    assert_eq!(
        serde_json::to_value(app.draft.as_ref().unwrap()).unwrap(),
        draft
    );
    press(&mut app, 'q');
    assert!(!app.quit);
    assert!(
        app.editor
            .as_ref()
            .unwrap()
            .text
            .lines()
            .join("\n")
            .ends_with('q')
    );
}

#[test]
fn light_and_dark_composer_borders_have_explicit_theme_surfaces_and_overall_stays_separate() {
    for theme in ["github-light", "github-dark-default"] {
        for inline in [false, true] {
            let (_dir, mut app) = fixture();
            app.set_theme(theme).unwrap();
            let mut terminal = Terminal::new(TestBackend::new(130, 30)).unwrap();
            render(&mut terminal, &mut app);
            select_replacement(&mut app, Side::Right);
            press(&mut app, if inline { 'c' } else { 'r' });
            let g = render(&mut terminal, &mut app);
            let border = if inline { g.editor } else { g.review_composer };
            for y in border.y..border.bottom() {
                for x in [border.x, border.right() - 1] {
                    let cell = &terminal.backend().buffer()[(x, y)];
                    assert_eq!(cell.bg, rgb(app.theme().panel));
                    assert_eq!(cell.fg, rgb(app.theme().accent));
                }
            }
            if !inline {
                assert!(app.editor.as_ref().unwrap().anchor.is_none());
                assert!(g.editor.x < g.content.x);
                assert!(text(&terminal, g.review_composer).contains("Finish your review"));
            }
            assert!(
                text(
                    &terminal,
                    Rect::new(
                        g.editor.x + 1,
                        g.editor.y + 1,
                        g.editor.width - 2,
                        g.editor.height - 2
                    )
                )
                .trim()
                .is_empty(),
                "underlying source must not bleed into the empty composer"
            );
        }
    }
}

#[test]
fn narrow_unsaved_inline_editor_keeps_export_and_reload_meanings_local() {
    for width in [55, 96] {
        let (_dir, mut app) = fixture();
        app.prefs.layout = DiffLayout::Split;
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        render(&mut terminal, &mut app);
        select_replacement(&mut app, Side::Right);
        press(&mut app, 'c');
        app.unsaved = true;
        let g = render(&mut terminal, &mut app);
        let controls = text(
            &terminal,
            Rect::new(g.editor.x, g.editor.bottom() - 1, g.editor.width, 1),
        );
        assert!(
            controls.contains("export") && controls.contains("reload"),
            "{controls}"
        );
        assert!(
            controls.contains("^X") || controls.contains("Ctrl+x"),
            "{controls}"
        );
        assert!(
            controls.contains("^R") || controls.contains("Ctrl+r"),
            "{controls}"
        );
        let global = text(&terminal, Rect::new(0, 23, width, 1));
        assert!(
            !global.contains("export") && !global.contains("reload") && !global.contains("Esc")
        );
    }
}
