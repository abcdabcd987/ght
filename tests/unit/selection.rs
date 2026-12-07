use super::*;
use crate::{
    app::{Page, Response},
    domain::{DiffLine, LineKind},
    drafts::DraftStore,
    preferences::DiffLayout,
};
use ratatui::{Terminal, backend::TestBackend};

fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    let mut pr = crate::demo::pull_request();
    pr.files[0].lines = vec![
        DiffLine {
            kind: LineKind::Context,
            old_line: Some(1),
            new_line: Some(1),
            text: " \tlet α = \"界e\u{301}👩‍💻\";  ".into(),
        },
        DiffLine {
            kind: LineKind::Removed,
            old_line: Some(2),
            new_line: None,
            text: "-old();".into(),
        },
        DiffLine {
            kind: LineKind::Added,
            old_line: None,
            new_line: Some(2),
            text: "+new();".into(),
        },
        DiffLine {
            kind: LineKind::Context,
            old_line: Some(3),
            new_line: Some(3),
            text: " tail();".into(),
        },
    ];
    pr.discussion.clear();
    app.receive(0, Ok(Response::Loaded(pr)));
    app.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    (dir, app)
}
fn render(app: &mut App, width: u16, height: u16) -> (Terminal<TestBackend>, Geometry) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut geometry = Geometry::default();
    terminal
        .draw(|f| geometry = crate::ui::draw(f, app))
        .unwrap();
    (terminal, geometry)
}
fn event(app: &mut App, g: Geometry, kind: MouseEventKind, x: u16, y: u16) {
    assert!(
        mouse(
            app,
            g,
            MouseEvent {
                kind,
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE
            }
        )
        .is_none()
    );
}
fn drag(app: &mut App, g: Geometry, a: (u16, u16), b: (u16, u16)) {
    event(app, g, MouseEventKind::Down(MouseButton::Left), a.0, a.1);
    event(app, g, MouseEventKind::Drag(MouseButton::Left), b.0, b.1);
    event(app, g, MouseEventKind::Up(MouseButton::Left), b.0, b.1);
}
fn hit(app: &App, text: &str, owner: Owner) -> Rect {
    app.selection
        .latest
        .as_ref()
        .unwrap()
        .map
        .hits
        .iter()
        .find(|h| h.text.as_ref() == text && h.owner == owner)
        .unwrap()
        .area
}
fn selected(map: Map, a: (u16, u16), b: (u16, u16)) -> Result<String, &'static str> {
    let (_dir, mut app) = fixture();
    let g = Geometry::default();
    app.selection.capture(
        Buffer::empty(Rect::new(0, 0, 80, 24)),
        map,
        g,
        click_stamp(&app),
    );
    drag(&mut app, g, a, b);
    app.selection.selected_text()
}

fn click(app: &mut App, g: Geometry, x: u16, y: u16) {
    event(app, g, MouseEventKind::Down(MouseButton::Left), x, y);
    event(app, g, MouseEventKind::Up(MouseButton::Left), x, y);
}

#[test]
fn click_away_dismisses_logical_selection_without_activating_underlying_content() {
    for location in 0..3 {
        let (_dir, mut app) = fixture();
        let (_, g) = render(&mut app, 100, 30);
        let area = hit(&app, "new();", Owner::Source(0, Side::Right));
        drag(&mut app, g, (area.x, area.y), (area.x + 2, area.y));
        let before = (
            app.cursor,
            app.content_view.top,
            app.side,
            serde_json::to_value(&app.draft).unwrap(),
        );
        let (x, y) = match location {
            0 => (area.x + 5, area.y), // Unselected text in the same logical line.
            1 => (g.content.right() - 2, g.content.bottom() - 2), // Empty space.
            _ => (g.menus[0].x, g.menus[0].y), // Would ordinarily open a menu.
        };
        click(&mut app, g, x, y);
        assert!(!app.selection.active());
        assert!(app.menu.is_none() && app.editor.is_none() && app.selection.clipboard.is_none());
        assert_eq!(
            before,
            (
                app.cursor,
                app.content_view.top,
                app.side,
                serde_json::to_value(&app.draft).unwrap()
            )
        );
        render(&mut app, 100, 30);
        assert!(!app.selection.active());
    }
}

#[test]
fn inside_click_preserves_highlight_but_dragging_elsewhere_reselects() {
    let (_dir, mut app) = fixture();
    let (_, g) = render(&mut app, 100, 30);
    let a = hit(&app, "new();", Owner::Source(0, Side::Right));
    let b = hit(&app, "tail();", Owner::Source(0, Side::Right));
    drag(&mut app, g, (a.x + 5, a.y), (a.x, a.y)); // Reverse selection.
    assert_eq!(app.selection.selected_text().unwrap(), "new();");
    click(&mut app, g, a.x + 2, a.y);
    assert_eq!(app.selection.selected_text().unwrap(), "new();");
    drag(&mut app, g, (b.x, b.y), (b.x + 6, b.y));
    assert!(app.selection.active());
    assert_eq!(app.selection.selected_text().unwrap(), "tail();");
}

#[test]
fn literal_screen_selection_and_empty_screen_mode_exit_on_click_away() {
    for selected in [false, true] {
        let (_dir, mut app) = fixture();
        let (_, g) = render(&mut app, 80, 24);
        app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
        if selected {
            drag(&mut app, g, (2, 0), (5, 0));
            let text = app.selection.selected_text().unwrap();
            click(&mut app, g, 3, 0);
            assert_eq!(app.selection.selected_text().unwrap(), text);
        }
        click(&mut app, g, 20, 1);
        assert!(!app.selection.active());
        assert!(app.menu.is_none() && app.selection.clipboard.is_none());
    }
}

#[test]
fn click_away_after_background_replacement_only_dismisses() {
    let (_dir, mut app) = fixture();
    let (_, g) = render(&mut app, 100, 30);
    let a = hit(&app, "new();", Owner::Source(0, Side::Right));
    drag(&mut app, g, (a.x, a.y), (a.x + 5, a.y));
    event(
        &mut app,
        g,
        MouseEventKind::Down(MouseButton::Left),
        g.menus[0].x,
        g.menus[0].y,
    );
    let mut updated = app.pr.as_ref().unwrap().clone();
    updated.summary.head_sha = "replacement".into();
    app.receive(app.generation, Ok(Response::Loaded(updated)));
    event(
        &mut app,
        g,
        MouseEventKind::Up(MouseButton::Left),
        g.menus[0].x,
        g.menus[0].y,
    );
    assert!(!app.selection.active());
    assert!(app.menu.is_none() && app.selection.clipboard.is_none());
    assert_eq!(app.pr.as_ref().unwrap().summary.head_sha, "replacement");
}
#[test]
fn logical_wrap_retains_whitespace_and_hard_breaks_in_both_directions() {
    for reverse in [false, true] {
        let mut map = Map::default();
        let text: Arc<str> = "alpha  beta   gamma".into();
        map.line(
            Owner::Prose,
            7,
            text.clone(),
            0..5,
            "",
            Rect::new(2, 2, 20, 1),
            0,
            false,
            false,
        );
        map.line(
            Owner::Prose,
            7,
            text.clone(),
            7..11,
            "",
            Rect::new(2, 3, 20, 1),
            0,
            false,
            false,
        );
        map.line(
            Owner::Prose,
            7,
            text,
            14..19,
            "",
            Rect::new(2, 4, 20, 1),
            0,
            false,
            false,
        );
        map.line(
            Owner::Prose,
            8,
            "next  ".into(),
            0..6,
            "",
            Rect::new(2, 5, 20, 1),
            0,
            false,
            false,
        );
        let (a, b) = if reverse {
            ((21, 5), (2, 2))
        } else {
            ((2, 2), (21, 5))
        };
        assert_eq!(selected(map, a, b).unwrap(), "alpha  beta   gamma\nnext  ");
    }
}
#[test]
fn source_copy_uses_raw_tabs_one_side_and_original_line_breaks() {
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        let (_dir, mut app) = fixture();
        app.prefs.layout = layout;
        app.rebuild_rows();
        let (_, g) = render(&mut app, 160, 48);
        let first = hit(
            &app,
            "\tlet α = \"界e\u{301}👩‍💻\";  ",
            Owner::Source(0, Side::Right),
        );
        let last = hit(&app, "tail();", Owner::Source(0, Side::Right));
        let before = (app.cursor, app.content_view.top, app.side, app.generation);
        drag(&mut app, g, (first.x, first.y), (last.right() - 1, last.y));
        assert_eq!(
            app.selection.selected_text().unwrap(),
            "\tlet α = \"界e\u{301}👩‍💻\";  \nnew();\ntail();"
        );
        assert_eq!(
            before,
            (app.cursor, app.content_view.top, app.side, app.generation)
        );
        assert!(
            app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE))
                .is_none()
        );
        assert_eq!(
            app.selection.clipboard.as_deref(),
            Some("\tlet α = \"界e\u{301}👩‍💻\";  \nnew();\ntail();")
        );
        assert!(app.editor.is_none());
    }
}
#[test]
fn unified_context_can_start_or_end_a_left_side_selection() {
    let (_dir, mut app) = fixture();
    app.prefs.layout = DiffLayout::Unified;
    app.rebuild_rows();
    let (_, g) = render(&mut app, 100, 30);
    let a = hit(
        &app,
        "\tlet α = \"界e\u{301}👩‍💻\";  ",
        Owner::Source(0, Side::Left),
    );
    let b = hit(&app, "old();", Owner::Source(0, Side::Left));
    drag(&mut app, g, (a.x, a.y), (b.right() - 1, b.y));
    assert_eq!(
        app.selection.selected_text().unwrap(),
        "\tlet α = \"界e\u{301}👩‍💻\";  \nold();"
    );
}

#[test]
fn unified_side_choice_stays_locked_through_later_context() {
    let (_dir, mut app) = fixture();
    app.prefs.layout = DiffLayout::Unified;
    app.rebuild_rows();
    let (_, g) = render(&mut app, 100, 30);
    let a = hit(
        &app,
        "\tlet α = \"界e\u{301}👩‍💻\";  ",
        Owner::Source(0, Side::Right),
    );
    let b = hit(&app, "old();", Owner::Source(0, Side::Left));
    let c = hit(&app, "tail();", Owner::Source(0, Side::Left));
    event(
        &mut app,
        g,
        MouseEventKind::Down(MouseButton::Left),
        a.x,
        a.y,
    );
    event(
        &mut app,
        g,
        MouseEventKind::Drag(MouseButton::Left),
        b.right() - 1,
        b.y,
    );
    event(
        &mut app,
        g,
        MouseEventKind::Drag(MouseButton::Left),
        c.right() - 1,
        c.y,
    );
    event(
        &mut app,
        g,
        MouseEventKind::Up(MouseButton::Left),
        c.right() - 1,
        c.y,
    );
    assert_eq!(
        app.selection.selected_text().unwrap(),
        "\tlet α = \"界e\u{301}👩‍💻\";  \nold();\ntail();"
    );
}

#[test]
fn actual_wrapped_document_retains_original_spacing() {
    let (_dir, mut app) = fixture();
    let text = "alpha  beta   gamma delta  epsilon zeta eta theta iota kappa lambda mu";
    app.pr.as_mut().unwrap().summary.body = text.into();
    app.prefs.markdown = false;
    app.rebuild_rows();
    app.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    let (_, g) = render(&mut app, 80, 24);
    let rows = app
        .selection
        .latest
        .as_ref()
        .unwrap()
        .map
        .hits
        .iter()
        .filter(|h| h.text.as_ref() == text)
        .map(|h| h.area)
        .collect::<Vec<_>>();
    assert!(rows.len() > 1);
    let (a, b) = (rows[0], *rows.last().unwrap());
    drag(&mut app, g, (a.x, a.y), (b.right() - 1, b.y));
    assert_eq!(app.selection.selected_text().unwrap(), text);
}

#[test]
fn ctrl_y_and_dragged_confirmation_buttons_never_publish_or_change_journals() {
    for conversation in [false, true] {
        let (_dir, mut app) = fixture();
        app.demo = false;
        app.key(KeyEvent::new(
            KeyCode::Char(if conversation { 'T' } else { 'r' }),
            KeyModifiers::NONE,
        ));
        app.paste("synthetic local draft");
        app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert!(if conversation {
            app.conversation.dialog.is_some()
        } else {
            app.review_dialog.is_some()
        });
        let draft = serde_json::to_vec(&app.draft).unwrap();
        let book = serde_json::to_vec(&app.conversation.book).unwrap();
        let (_, g) = render(&mut app, 120, 36);
        assert!(
            app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL))
                .is_none()
        );
        assert!(!app.selection.active());
        let button = g
            .shortcuts
            .iter()
            .flatten()
            .find(|h| h.key.code == KeyCode::Char('y'))
            .map(|h| h.area)
            .unwrap_or(g.review_preview);
        drag(
            &mut app,
            g,
            (button.x, button.y),
            (button.x + 2, button.y + 1),
        );
        assert_eq!(draft, serde_json::to_vec(&app.draft).unwrap());
        assert_eq!(book, serde_json::to_vec(&app.conversation.book).unwrap());
        assert!(app.selection.clipboard.is_none());
        assert!(
            app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::ALT))
                .is_none()
        );
        assert_eq!(book, serde_json::to_vec(&app.conversation.book).unwrap());
        // The deliberate unmodified approval still uses the normal effect path.
        let effect = app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(if conversation {
            matches!(effect, Some(crate::app::Effect::Conversation(_)))
        } else {
            matches!(effect, Some(crate::app::Effect::Submit(_)))
        });
    }
}

#[test]
fn local_source_snapshot_never_borrows_main_pr_text() {
    let (_dir, mut app) = fixture();
    let original = app.pr.as_ref().unwrap().clone();
    let mut files = original.files.clone();
    files[0].lines[2].text = "+local snapshot only".into();
    let document = crate::local::LocalDocument {
        title: "Synthetic local snapshot".into(),
        files,
        line: Some((Side::Right, 2)),
        syntax_contexts: Default::default(),
    };
    app.local.show_document(
        document,
        &original,
        &app.prefs.clone(),
        &app.theme().clone(),
    );
    let (_, g) = render(&mut app, 120, 36);
    let area = hit(&app, "local snapshot only", Owner::Source(0, Side::Right));
    drag(&mut app, g, (area.x, area.y), (area.right() - 1, area.y));
    assert_eq!(
        app.selection.selected_text().unwrap(),
        "local snapshot only"
    );
    assert_eq!(app.pr.as_ref().unwrap().files[0].lines[2].text, "+new();");
}

#[test]
fn second_drag_in_frozen_frame_gets_its_own_side_choice() {
    let (_dir, mut app) = fixture();
    let (_, g) = render(&mut app, 120, 36);
    let start = hit(
        &app,
        "\tlet α = \"界e\u{301}👩‍💻\";  ",
        Owner::Source(0, Side::Right),
    );
    let added = hit(&app, "new();", Owner::Source(0, Side::Right));
    drag(
        &mut app,
        g,
        (start.x, start.y),
        (added.right() - 1, added.y),
    );
    assert!(app.selection.selected_text().unwrap().ends_with("new();"));
    let f = app.selection.frozen.as_ref().unwrap();
    let removed = f
        .snapshot
        .map
        .hits
        .iter()
        .find(|h| h.owner == Owner::Source(0, Side::Left) && h.text.as_ref() == "old();")
        .unwrap()
        .area;
    drag(
        &mut app,
        g,
        (start.x, start.y),
        (removed.right() - 1, removed.y),
    );
    assert!(app.selection.selected_text().unwrap().ends_with("old();"));
}

fn ci_app() -> (
    tempfile::TempDir,
    App,
    crate::ci::OutputId,
    crate::ci::JobKey,
) {
    let (dir, mut app) = fixture();
    app.key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    for _ in 0..8 {
        let Some(request) = app.ci_next() else { break };
        app.ci_receive(request.clone(), crate::demo::ci_reply(&request));
    }
    let job = app.ci.detail.as_ref().unwrap().jobs[0].clone();
    let output = crate::ci::OutputId::Step {
        number: job.steps[0].number,
        position: 0,
    };
    app.ci.select_job(Some(job.key));
    app.ci.next = None;
    let view = app.ci.view.as_mut().unwrap();
    view.follow = false;
    view.groups.insert(output.group(), true);
    (dir, app, output, job.key)
}
fn spool_pages(
    job: crate::ci::JobKey,
    output: crate::ci::OutputId,
    bytes: &[u8],
    boundary: usize,
) -> crate::ci::OutputBuffer {
    use std::io::Write;
    let mut spool = tempfile::NamedTempFile::new().unwrap();
    spool.write_all(bytes).unwrap();
    let request = crate::ci::OutputRequest {
        job,
        output,
        start: 0,
        end: Some(boundary as u64),
        expected: None,
        refresh: false,
    };
    let first =
        crate::github::ci_logs::page(&spool, request, None, false, "fixture".into(), [1; 32])
            .unwrap();
    let second = crate::github::ci_logs::page(
        &spool,
        crate::ci::OutputRequest {
            start: boundary as u64,
            end: None,
            ..request
        },
        None,
        false,
        "fixture".into(),
        [1; 32],
    )
    .unwrap();
    let mut buffer = crate::ci::OutputBuffer::new(first);
    assert!(buffer.receive(second));
    assert!(buffer.promote(false, &std::collections::BTreeSet::new(), false));
    buffer
}
#[test]
fn real_byte_cursor_pages_copy_continuations_without_timestamp_gutter_or_newline() {
    let (_dir, mut app, output, job) = ci_app();
    let buffer = spool_pages(job, output, b"first\nsplit tail\nlast  \n", 12);
    app.ci
        .view
        .as_mut()
        .unwrap()
        .output_pages
        .insert(output, buffer);
    app.ci.revision += 1;
    let (_, g) = render(&mut app, 160, 48);
    let first = hit(&app, "first", Owner::Log(output));
    let last = hit(&app, "last  ", Owner::Log(output));
    drag(
        &mut app,
        g,
        (first.x + 2, first.y),
        (last.right() - 1, last.y),
    );
    assert_eq!(
        app.selection.selected_text().unwrap(),
        "first\nsplit tail\nlast  "
    );
}
#[test]
fn expanded_group_closers_are_proven_omissions_but_folded_body_is_a_barrier() {
    for folded in [false, true] {
        let (_dir, mut app, output, job) = ci_app();
        let bytes = b"first\n##[group]Group\ninside\n##[endgroup]\nlast\n";
        let buffer = spool_pages(job, output, bytes, 6);
        let group = output.line(6);
        let view = app.ci.view.as_mut().unwrap();
        view.output_pages.insert(output, buffer);
        view.groups.insert(group, !folded);
        app.ci.revision += 1;
        let (_, g) = render(&mut app, 160, 48);
        let first = hit(&app, "first", Owner::Log(output));
        let last = hit(&app, "last", Owner::Log(output));
        drag(
            &mut app,
            g,
            (first.x + 2, first.y),
            (last.right() - 1, last.y),
        );
        if folded {
            assert!(
                app.selection
                    .selected_text()
                    .unwrap_err()
                    .contains("omitted")
            );
        } else {
            assert_eq!(
                app.selection.selected_text().unwrap(),
                "first\nGroup\ninside\nlast"
            );
        }
    }
}

#[test]
fn log_copy_uses_painted_position_not_old_same_number_cache_entry() {
    let (_dir, mut app, old, job) = ci_app();
    let crate::ci::OutputId::Step { number, .. } = old else {
        unreachable!()
    };
    let current = crate::ci::OutputId::Step {
        number,
        position: 1,
    };
    let metadata = app
        .ci
        .detail
        .as_mut()
        .unwrap()
        .jobs
        .iter_mut()
        .find(|j| j.key == job)
        .unwrap();
    let mut extra = metadata.steps[0].clone();
    extra.number = 999;
    extra.name = "Inserted step".into();
    metadata.steps.insert(0, extra);
    let view = app.ci.view.as_mut().unwrap();
    view.output_pages
        .insert(old, spool_pages(job, old, b"old only\nstale\n", 9));
    view.output_pages
        .insert(current, spool_pages(job, current, b"new only\nfresh\n", 9));
    app.ci.revision += 1;
    let (_, g) = render(&mut app, 160, 48);
    let new = hit(&app, "new only", Owner::Log(current));
    assert!(
        !app.selection
            .latest
            .as_ref()
            .unwrap()
            .map
            .hits
            .iter()
            .any(|h| h.text.contains("old only"))
    );
    drag(&mut app, g, (new.x + 2, new.y), (new.right() - 1, new.y));
    assert_eq!(app.selection.selected_text().unwrap(), "new only");
}
#[test]
fn parser_clipped_physical_log_line_cannot_bridge_to_later_output() {
    let (_dir, mut app, output, job) = ci_app();
    let mut bytes = b"first\n".to_vec();
    bytes.extend(vec![b'x'; crate::github::ci_logs::PAGE_BYTES + 20]);
    bytes.extend_from_slice(b"\nlast\n");
    // Request explicit bounded pages from the real production spool decoder.
    let mut spool = tempfile::NamedTempFile::new().unwrap();
    std::io::Write::write_all(&mut spool, &bytes).unwrap();
    let mut request = crate::ci::OutputRequest {
        job,
        output,
        start: 0,
        end: Some(6),
        expected: None,
        refresh: false,
    };
    let first =
        crate::github::ci_logs::page(&spool, request, None, false, "fixture".into(), [1; 32])
            .unwrap();
    let mut buffer = crate::ci::OutputBuffer::new(first);
    while let Some(start) = buffer.next() {
        request.start = start;
        request.end = None;
        let page =
            crate::github::ci_logs::page(&spool, request, None, false, "fixture".into(), [1; 32])
                .unwrap();
        assert!(buffer.receive(page));
        assert!(buffer.promote(false, &Default::default(), false));
    }
    assert!(buffer.composed.0.truncated);
    app.ci
        .view
        .as_mut()
        .unwrap()
        .output_pages
        .insert(output, buffer);
    app.ci.revision += 1;
    let (_, g) = render(&mut app, 160, 48);
    let first = hit(&app, "first", Owner::Log(output));
    let last = hit(&app, "last", Owner::Log(output));
    drag(
        &mut app,
        g,
        (first.x + 2, first.y),
        (last.right() - 1, last.y),
    );
    assert!(
        app.selection
            .selected_text()
            .unwrap_err()
            .contains("omitted")
    );
}

#[test]
fn authored_truncation_words_stay_literal_beside_a_genuinely_clipped_line() {
    let (_dir, mut app, output, job) = ci_app();
    let prefix = "literal … [line truncated]\nfollowing\n";
    let mut bytes = prefix.as_bytes().to_vec();
    bytes.extend(vec![b'x'; crate::ci::LOG_LINE_CHARS + 1]);
    bytes.push(b'\n');
    let buffer = spool_pages(job, output, &bytes, prefix.len());
    assert_eq!(buffer.composed.0.clipped_line(0), Some(false));
    assert_eq!(buffer.composed.0.clipped_line(2), Some(true));
    app.ci
        .view
        .as_mut()
        .unwrap()
        .output_pages
        .insert(output, buffer);
    app.ci.revision += 1;
    let (_, g) = render(&mut app, 160, 48);
    let first = hit(&app, "literal … [line truncated]", Owner::Log(output));
    let next = hit(&app, "following", Owner::Log(output));
    drag(
        &mut app,
        g,
        (first.x + 2, first.y),
        (next.right() - 1, next.y),
    );
    assert_eq!(
        app.selection.selected_text().unwrap(),
        "literal … [line truncated]\nfollowing"
    );
}

#[test]
fn short_selection_from_large_line_and_large_copy_rejection_are_distinct() {
    let text: Arc<str> = "a".repeat(COPY_LIMIT + 100).into();
    let mut map = Map::default();
    assert!(map.line(
        Owner::Prose,
        1,
        text.clone(),
        0..text.len(),
        "",
        Rect::new(2, 2, 30, 1),
        0,
        false,
        false
    ));
    assert_eq!(selected(map, (2, 2), (6, 2)).unwrap(), "aaaaa");
    let mut map = Map::default();
    map.line(
        Owner::Source(0, Side::Right),
        1,
        text.clone(),
        0..text.len(),
        "",
        Rect::new(2, 2, 30, 1),
        0,
        false,
        true,
    );
    map.line(
        Owner::Source(0, Side::Right),
        2,
        "end".into(),
        0..3,
        "",
        Rect::new(2, 3, 30, 1),
        0,
        false,
        true,
    );
    assert!(
        selected(map, (2, 2), (6, 3))
            .unwrap_err()
            .contains("64 KiB")
    );
}
#[test]
fn wide_glyph_clipping_padding_and_overflow_markers_have_no_source_bytes() {
    let mut map = Map::default();
    let text: Arc<str> = "abc世界e\u{301}👩‍💻_TAIL".into();
    map.line(
        Owner::Prose,
        1,
        text.clone(),
        0..text.len(),
        "",
        Rect::new(2, 2, 7, 1),
        4,
        false,
        false,
    );
    assert!(map.point(2, 2, None).is_none()); // left overflow arrow
    assert!(map.point(3, 2, None).is_none()); // clipped half of 世
    assert!(map.point(8, 2, None).is_none()); // right overflow arrow
    assert_eq!(selected(map, (4, 2), (6, 2)).unwrap(), "界e\u{301}");
}
#[test]
fn missing_source_or_log_lines_are_not_silently_joined() {
    for owner in [
        Owner::Source(0, Side::Right),
        Owner::Log(crate::ci::OutputId::Job),
    ] {
        let mut map = Map::default();
        map.line(
            owner,
            1,
            "before".into(),
            0..6,
            "",
            Rect::new(2, 2, 15, 1),
            0,
            false,
            true,
        );
        map.line(
            owner,
            100,
            "after".into(),
            0..5,
            "",
            Rect::new(2, 3, 15, 1),
            0,
            false,
            true,
        );
        assert!(
            selected(map, (2, 2), (15, 3))
                .unwrap_err()
                .contains("omitted")
        );
    }
}
#[test]
fn filename_drag_copies_complete_path_and_not_tree_or_badges() {
    let (_dir, mut app) = fixture();
    let path = "nested/very/long/目录/filename_that_is_clipped.rs";
    app.pr.as_mut().unwrap().files[0].path = path.into();
    app.rebuild_rows();
    let (_, g) = render(&mut app, 55, 12);
    let area = app
        .selection
        .latest
        .as_ref()
        .unwrap()
        .map
        .hits
        .iter()
        .find(|h| h.owner == Owner::Path(0))
        .unwrap()
        .area;
    drag(&mut app, g, (area.x, area.y), (area.x + 2, area.y));
    assert_eq!(app.selection.selected_text().unwrap(), path);
}
#[test]
fn source_controls_copy_visible_replacements_not_hidden_escapes() {
    let (_dir, mut app) = fixture();
    app.pr.as_mut().unwrap().files[0].lines[0].text = " \x1b\x07data".into();
    app.rebuild_rows();
    let (_, g) = render(&mut app, 100, 30);
    let area = hit(&app, "\u{fffd}\u{fffd}data", Owner::Source(0, Side::Right));
    drag(&mut app, g, (area.x, area.y), (area.right() - 1, area.y));
    assert_eq!(
        app.selection.selected_text().unwrap(),
        "\u{fffd}\u{fffd}data"
    );
}
#[test]
fn frozen_drag_survives_real_reprojection_without_retargeting_or_effects() {
    let (_dir, mut app) = fixture();
    let (_, g) = render(&mut app, 100, 30);
    let area = hit(&app, "new();", Owner::Source(0, Side::Right));
    drag(&mut app, g, (area.x, area.y), (area.right() - 1, area.y));
    app.pr.as_mut().unwrap().files[0].lines[2].text = "+REPLACED".into();
    app.rebuild_rows();
    app.busy = true;
    let generation = app.generation;
    let (t, _) = render(&mut app, 100, 30);
    assert!(
        t.backend()
            .buffer()
            .content
            .iter()
            .any(|c| c.symbol() == "n")
    );
    assert_eq!(app.selection.selected_text().unwrap(), "new();");
    assert!(
        app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE))
            .is_none()
    );
    assert!(app.busy);
    assert_eq!(generation, app.generation);
    let page = app.page;
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.selection.active());
    assert_eq!(page, app.page);
}
#[test]
fn delayed_click_is_rejected_after_document_or_list_replacement() {
    let (_dir, mut app) = fixture();
    let (_, g) = render(&mut app, 100, 30);
    let area = hit(&app, "new();", Owner::Source(0, Side::Right));
    event(
        &mut app,
        g,
        MouseEventKind::Down(MouseButton::Left),
        area.x,
        area.y,
    );
    app.rebuild_rows();
    let cursor = app.cursor;
    event(
        &mut app,
        g,
        MouseEventKind::Up(MouseButton::Left),
        area.x,
        area.y,
    );
    assert_eq!(cursor, app.cursor);
    assert!(app.status.contains("changed during click"));
    app.page = Page::List;
    app.prs = vec![app.pr.as_ref().unwrap().summary.clone()];
    let (_, g) = render(&mut app, 100, 30);
    event(&mut app, g, MouseEventKind::Down(MouseButton::Left), 10, 5);
    app.prs[0].number += 99;
    event(&mut app, g, MouseEventKind::Up(MouseButton::Left), 10, 5);
    assert_eq!(app.page, Page::List);
    assert!(app.status.contains("changed during click"));
}
#[test]
fn original_resize_grab_zone_and_normal_click_still_work() {
    for delta in [-1i16, 0, 1] {
        let (_dir, mut app) = fixture();
        let (_, g) = render(&mut app, 100, 30);
        let x = (g.divider as i16 + delta) as u16;
        event(
            &mut app,
            g,
            MouseEventKind::Down(MouseButton::Left),
            x,
            g.sidebar.y + 2,
        );
        assert!(app.resizing_sidebar);
        assert!(!app.selection.active());
        event(
            &mut app,
            g,
            MouseEventKind::Drag(MouseButton::Left),
            x + 3,
            g.sidebar.y + 2,
        );
        event(
            &mut app,
            g,
            MouseEventKind::Up(MouseButton::Left),
            x + 3,
            g.sidebar.y + 2,
        );
        assert!(!app.resizing_sidebar);
    }
}
#[test]
fn literal_mode_freezes_actual_keypress_frame_and_resize_clears_it() {
    let (_dir, mut app) = fixture();
    let (terminal, g) = render(&mut app, 80, 24);
    let text = (g.content.x..g.content.x + 8)
        .map(|x| terminal.backend().buffer()[(x, g.content.y)].symbol())
        .collect::<String>();
    app.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
    app.pr.as_mut().unwrap().summary.title = "late new title".into();
    app.rebuild_rows();
    render(&mut app, 80, 24);
    drag(
        &mut app,
        g,
        (g.content.x, g.content.y),
        (g.content.x + 7, g.content.y),
    );
    assert_eq!(app.selection.selected_text().unwrap(), text);
    render(&mut app, 100, 30);
    assert!(!app.selection.active());
    assert!(app.status.contains("resize"));
}
#[test]
fn clipboard_envelope_is_fixed_write_only_and_bounded() {
    let mut out = Vec::new();
    write_clipboard(&mut out, "hello").unwrap();
    assert_eq!(out, b"\x1b]52;c;aGVsbG8=\x1b\\");
    out.clear();
    write_clipboard(&mut out, "\x1b]52;?;bad\x07\n").unwrap();
    assert!(out.starts_with(b"\x1b]52;c;"));
    assert!(out.ends_with(b"\x1b\\"));
    assert!(
        out[7..out.len() - 2]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(b))
    );
    out.clear();
    assert!(write_clipboard(&mut out, "").is_err());
    assert!(write_clipboard(&mut out, &"x".repeat(COPY_LIMIT + 1)).is_err());
    assert!(out.is_empty());
    struct Broken;
    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert!(write_clipboard(&mut Broken, "hello").is_err());
}
