use super::*;
use crate::{
    demo,
    document::{Band, Section},
    drafts::DraftStore,
};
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
fn press(app: &mut App, c: char) {
    assert!(
        app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
            .is_none()
    );
}
fn render(t: &mut Terminal<TestBackend>, app: &mut App) -> Geometry {
    let mut geometry = Geometry::default();
    t.draw(|f| geometry = draw(f, app)).unwrap();
    geometry
}
fn text(t: &Terminal<TestBackend>, r: Rect) -> String {
    (r.y..r.bottom())
        .map(|y| {
            (r.x..r.right())
                .map(|x| t.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn assert_section(app: &App, section: Section) {
    assert_eq!(app.rows[app.cursor].band, Some(Band::Section(section)));
    assert_eq!(
        app.sidebar_entries[app.sidebar_cursor].section(),
        Some(section)
    );
    assert!(app.current_anchor().is_none());
}

#[test]
fn semantic_sidebar_destinations_survive_tree_layout_and_source_navigation() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
    render(&mut t, &mut app);
    assert_eq!(app.sidebar_entries[0].section(), Some(Section::Description));
    for (key, section) in [('p', Section::Description), ('P', Section::Discussion)] {
        press(&mut app, key);
        assert_section(&app, section);
        let file = app.file;
        for c in ['f', 'v', '2', '1'] {
            press(&mut app, c);
            render(&mut t, &mut app);
            assert_section(&app, section);
            assert_eq!(app.file, file);
        }
        press(&mut app, 'c');
        assert!(app.editor.is_none());
        press(&mut app, 'd');
        assert!(app.current_anchor().is_some());
        assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(file));
    }
    press(&mut app, 'p');
    press(&mut app, 'J');
    assert_eq!(app.file, 1);
    assert!(app.sidebar_entries[app.sidebar_cursor].file().is_some());
    app.select_sidebar(0);
    assert_section(&app, Section::Description);
}

#[test]
fn section_shortcuts_are_text_in_editor_and_query_and_never_retarget_drafts() {
    let (_dir, mut app) = fixture();
    press(&mut app, 'd');
    let anchor = app.current_anchor().cloned();
    press(&mut app, 'c');
    press(&mut app, 'p');
    press(&mut app, 'P');
    assert_eq!(app.editor.as_ref().unwrap().text.lines(), ["pP"]);
    assert_eq!(app.editor.as_ref().unwrap().anchor, anchor);
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.local.enabled = true;
    app.local.ready = true;
    app.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    press(&mut app, 'p');
    press(&mut app, 'P');
    assert!(matches!(&app.local.pane, Some(crate::reading::Pane::Query(q)) if q == "pP"));
    assert_eq!(app.current_anchor(), anchor.as_ref());
}

#[test]
fn split_seam_is_blank_non_source_and_stays_blank_beside_inline_composer() {
    let (_dir, mut app) = fixture();
    press(&mut app, '2');
    press(&mut app, 'd');
    let mut t = Terminal::new(TestBackend::new(150, 30)).unwrap();
    let g = render(&mut t, &mut app);
    let x = g.content.x + (g.content.width - 1) / 2;
    let y = g.content.y + (app.cursor - g.content_start) as u16;
    let anchor = app.current_anchor().cloned();
    assert_eq!(t.backend().buffer()[(x, y)].symbol(), " ");
    assert_eq!(t.backend().buffer()[(x, y)].bg, rgb(app.theme().bg));
    mouse(
        &mut app,
        g,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app.current_anchor(), anchor.as_ref());
    press(&mut app, 'c');
    app.paste("literal `p` and `o` remain draft text");
    let g = render(&mut t, &mut app);
    for y in g.editor.y..g.editor.bottom() {
        assert_eq!(t.backend().buffer()[(x, y)].symbol(), " ");
    }
    assert_eq!(app.editor.as_ref().unwrap().anchor, anchor);
}

#[test]
fn compact_theme_picker_scrolls_and_cancel_retains_source_and_initial_theme() {
    for (width, height) in [(150, 36), (55, 12)] {
        let (_dir, mut app) = fixture();
        app.local.enabled = true;
        press(&mut app, 'd');
        let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
        render(&mut t, &mut app);
        let anchor = app.current_anchor().cloned();
        let theme = app.theme_index;
        press(&mut app, 't');
        app.key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(
            app.theme_picker.as_ref().unwrap().selected,
            *app.theme_picker
                .as_ref()
                .unwrap()
                .indices(&app.themes)
                .last()
                .unwrap()
        );
        let g = render(&mut t, &mut app);
        assert!(!app.input_suspended);
        assert!(g.theme_picker.width <= 43 && g.theme_picker.height <= 14);
        assert!(g.theme_picker.right() < width);
        assert!(text(&t, g.theme_picker).contains(&app.theme().id));
        assert_eq!(app.current_anchor(), anchor.as_ref());
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.theme_index, theme);
        assert!(app.theme_picker.is_none());
        assert_eq!(app.current_anchor(), anchor.as_ref());
    }
}

#[test]
fn keycaps_are_consistent_but_source_and_remote_error_backticks_are_literal() {
    let (_dir, mut app) = fixture();
    app.status = "SAVE FAILED: path `p` with literal `Ctrl+s`".into();
    let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
    let g = render(&mut t, &mut app);
    let screen = text(&t, Rect::new(0, 0, 120, 30));
    assert!(screen.contains("Unified") && screen.contains("Split"));
    assert!(screen.contains("PR Description") && screen.contains("Activity"));
    assert!(screen.contains("path `p` with literal `Ctrl+s`"));
    let cap = key(app.theme(), "p").style;
    let sidebar_p = &t.backend().buffer()[(g.sidebar.right() - 3, g.sidebar.y)];
    assert!(sidebar_p.modifier.contains(Modifier::BOLD));
    assert_eq!(Some(sidebar_p.bg), cap.bg);
    assert!(
        t.backend()
            .buffer()
            .content
            .iter()
            .any(|c| c.symbol() == "1"
                && c.modifier.contains(Modifier::BOLD)
                && Some(c.bg) == cap.bg)
    );
    assert!(
        t.backend()
            .buffer()
            .content
            .iter()
            .any(|c| c.symbol() == "2"
                && c.modifier.contains(Modifier::BOLD)
                && Some(c.bg) == cap.bg)
    );
    assert_eq!(status_line(&app, app.theme()).to_string(), app.status);
}

#[test]
fn gap_hint_is_presentation_only_and_discloses_git_readiness() {
    let (_dir, mut app) = fixture();
    let gap = app
        .rows
        .iter()
        .position(|r| matches!(r.band, Some(Band::Gap { .. })))
        .unwrap();
    let identity = (app.rows[gap].band, app.rows[gap].text.clone());
    let mut t = Terminal::new(TestBackend::new(180, 30)).unwrap();
    for (enabled, qualified, expected) in [
        (false, false, "Git disabled"),
        (true, false, "Git not ready"),
        (true, true, "+30 lines / full file"),
    ] {
        app.local.enabled = enabled;
        app.local.qualified = qualified;
        app.select_content(gap, None);
        app.content_view.top = gap;
        let g = render(&mut t, &mut app);
        assert!(text(&t, g.content).contains(expected));
        assert!(app.current_anchor().is_none());
        assert_eq!((app.rows[gap].band, app.rows[gap].text.clone()), identity);
    }
}

#[test]
fn final_short_file_stays_at_top_after_jump_move_and_resize() {
    let (_dir, mut app) = fixture();
    app.prefs.all_files = true;
    app.rebuild_rows();
    let mut t = Terminal::new(TestBackend::new(120, 60)).unwrap();
    render(&mut t, &mut app);
    press(&mut app, 'J');
    let file = app.file;
    let g = render(&mut t, &mut app);
    let header = app
        .rows
        .iter()
        .position(|r| r.file == Some(file) && r.band == Some(Band::File))
        .unwrap();
    assert_eq!(g.content_start, header);
    assert!(
        text(&t, Rect::new(g.content.x, g.content.y, g.content.width, 1))
            .contains(&app.pr.as_ref().unwrap().files[file].path)
    );
    press(&mut app, 'j');
    assert_eq!(render(&mut t, &mut app).content_start, header);
    t.backend_mut().resize(100, 65);
    let g = render(&mut t, &mut app);
    assert_eq!(app.rows[g.content_start].band, Some(Band::File));
    assert_eq!(app.rows[g.content_start].file, Some(file));
    press(&mut app, 'p');
    let entry = app
        .sidebar_entries
        .iter()
        .position(|e| e.file() == Some(file))
        .unwrap();
    app.select_sidebar(entry);
    let g = render(&mut t, &mut app);
    assert_eq!(app.rows[g.content_start].file, Some(file));
}

#[test]
fn per_file_source_traversal_and_search_leave_section_selection() {
    let (_dir, mut app) = fixture();
    assert!(!app.prefs.all_files);
    for section in ['p', 'P'] {
        press(&mut app, section);
        let source = app.rows.iter().position(|r| r.anchor.is_some()).unwrap();
        app.select_content(source, None);
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].file(),
            Some(app.file)
        );
        press(&mut app, section);
        press(&mut app, '/');
        // Search unique canonical source, not the recorded inline-comment
        // excerpt that legitimately also contains expires_at.
        app.paste("pub fn len");
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.current_anchor().is_some());
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].file(),
            Some(app.file)
        );
    }
}

#[test]
fn folds_preserve_canonical_data_and_draft_reopen_unfolds_exact_source() {
    let (_dir, mut app) = fixture();
    press(&mut app, 'd');
    let anchor = app.current_anchor().cloned().unwrap();
    press(&mut app, 'c');
    app.paste("kept across folds");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let before = app.pr.as_ref().unwrap().files[0].lines.clone();
    let draft = serde_json::to_value(&app.draft).unwrap();
    press(&mut app, 'F');
    assert!(app.folded.contains(anchor.path()));
    assert!(app.current_anchor().is_none());
    assert!(
        app.rows
            .iter()
            .filter(|r| r.file == Some(0))
            .all(|r| r.band == Some(Band::File))
    );
    assert_eq!(app.pr.as_ref().unwrap().files[0].lines.len(), before.len());
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
    assert!(app.pr.as_ref().unwrap().allows_review_anchor(&anchor));
    let prepared =
        crate::projection::PreparedView::build(app.pr.as_ref().unwrap(), app.view_spec());
    assert!(
        prepared
            .rows
            .iter()
            .filter(|r| r.file == Some(0))
            .all(|r| r.band == Some(Band::File))
    );
    press(&mut app, '2');
    assert!(app.folded.contains(anchor.path()));
    press(&mut app, 'D');
    app.selected_draft = 1;
    press(&mut app, 'e');
    assert!(!app.folded.contains(anchor.path()));
    assert_eq!(app.editor.as_ref().unwrap().anchor.as_ref(), Some(&anchor));
    assert!(app.editor.as_ref().unwrap().row.is_some());
    assert_eq!(
        app.editor.as_ref().unwrap().text.lines(),
        ["kept across folds"]
    );
    press(&mut app, 'F');
    press(&mut app, 'V');
    assert!(app.editor.as_ref().unwrap().text.lines()[0].contains("FV"));
}

#[test]
fn reviewed_marks_persist_atomically_reset_on_revisions_and_never_stage() {
    let (dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(55, 12)).unwrap();
    press(&mut app, 'd');
    let draft = serde_json::to_value(&app.draft).unwrap();
    press(&mut app, 'V');
    assert_eq!(app.reviewed_count(), 1);
    assert_header_marker(&mut t, &mut app, 0, "✓");
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
    assert!(app.review_dialog.is_none());
    let path = crate::progress::Progress::path(&dir.path().join("state"), &app.repo, 42);
    let bytes = std::fs::read(&path).unwrap();
    let backup = path.with_extension("saved");
    std::fs::rename(&path, &backup).unwrap();
    std::fs::create_dir(&path).unwrap();
    press(&mut app, 'V');
    assert_eq!(app.reviewed_count(), 1);
    assert!(app.status.contains("marker unchanged"));
    assert_header_marker(&mut t, &mut app, 0, "✓");
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&backup, &path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    assert_eq!(app.reviewed_count(), 1);
    assert_header_marker(&mut t, &mut app, 0, "✓");
    let mut changed = demo::pull_request();
    changed.base_sha.push_str("-new");
    app.receive(0, Ok(Response::Loaded(changed)));
    assert_eq!(app.reviewed_count(), 0);
    assert_header_marker(&mut t, &mut app, 0, "○");
    assert_eq!(std::fs::read(&path).unwrap(), bytes); // no auto-rewrite/reset
}

#[test]
fn unknown_progress_is_preserved_and_does_not_block_draft_editing() {
    let (dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(55, 12)).unwrap();
    press(&mut app, 'd');
    press(&mut app, 'V');
    let path = crate::progress::Progress::path(&dir.path().join("state"), &app.repo, 42);
    for corruption in [false, true] {
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["future_field"] = serde_json::json!({"keep":true});
        let bytes = if corruption {
            b"{broken".to_vec()
        } else {
            serde_json::to_vec(&value).unwrap()
        };
        std::fs::write(&path, &bytes).unwrap();
        app.receive(0, Ok(Response::Loaded(demo::pull_request())));
        assert!(app.progress_error.is_some());
        assert_header_marker(&mut t, &mut app, 0, "?");
        press(&mut app, 'd');
        press(&mut app, 'V');
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(app.reviewed_count(), 0);
        press(&mut app, 'r');
        app.paste("drafts remain independent");
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(
            app.draft
                .as_ref()
                .unwrap()
                .review_body
                .contains("drafts remain independent")
        );
    }
}

#[test]
fn libfabric_real_crlf_body_has_no_replacement_artifacts_in_both_modes() {
    let (_dir, mut app) = fixture();
    let value: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/libfabric-11915-body.json")).unwrap();
    let body = value["body"].as_str().unwrap();
    assert_eq!(body.matches("\r\n").count(), 97);
    let mut pr = demo::pull_request();
    pr.summary.body = body.into();
    pr.discussion[0].body = "first\r\nsecond\r\n".into();
    app.receive(0, Ok(Response::Loaded(pr)));
    for markdown in [true, false] {
        app.prefs.markdown = markdown;
        app.rebuild_rows();
        let projected = app
            .rows
            .iter()
            .map(|r| r.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(projected.contains("smr_handle_signal"));
        assert!(!projected.contains('\u{fffd}'));
        assert!(!projected.contains('\r'));
        assert!(app.pr.as_ref().unwrap().summary.body.contains("\r\n"));
    }
    assert_eq!(safe_text("a\r\nb\rc\u{1b}[2J"), "a\nb\u{fffd}c\u{fffd}[2J");
}

#[test]
fn basic_html_is_styled_inert_and_code_and_raw_mode_remain_literal() {
    let (_dir, mut app) = fixture();
    let body = "<details><summary>More &amp; facts</summary><p><strong>strong</strong><br><em>italic</em></p><script>EXECUTE_ME()</script><style>HIDE_ME</style></details>\n\n`<b>literal</b>`\n\n```rust\nlet x = \"<tag>\";\n```\n\n<div>&#x1b;[2J &#13; &#x9b;</div>\n";
    let mut pr = demo::pull_request();
    pr.summary.body = body.into();
    pr.discussion[0].body = "<p>Comment<br>next &amp; line</p>".into();
    app.receive(0, Ok(Response::Loaded(pr)));
    let projected = app
        .rows
        .iter()
        .map(|r| r.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(projected.contains("More & facts"), "{projected}");
    assert!(projected.contains("<b>literal</b>"));
    assert!(projected.contains("<tag>"));
    assert!(!projected.contains("EXECUTE_ME") && !projected.contains("HIDE_ME"));
    assert!(
        app.rows
            .iter()
            .filter_map(|r| r.rich.as_ref())
            .flat_map(|l| &l.spans)
            .any(|s| s.content.contains("strong") && s.style.add_modifier.contains(Modifier::BOLD))
    );
    for span in app
        .rows
        .iter()
        .filter_map(|r| r.rich.as_ref())
        .flat_map(|l| &l.spans)
    {
        assert!(
            span.content
                .chars()
                .all(|c| !c.is_control() || c == '\n' || c == '\t')
        );
    }
    assert_eq!(app.pr.as_ref().unwrap().summary.body, body);
    press(&mut app, 'm');
    assert!(app.rows.iter().any(|r| r.text.contains("<details>")));
}

#[test]
fn reviewed_sidebar_marker_progress_and_colored_totals_render_together() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(150, 32)).unwrap();
    press(&mut app, 'd');
    press(&mut app, 'V');
    let g = render(&mut t, &mut app);
    assert!(text(&t, Rect::new(0, 1, 150, 1)).contains("1/2 local"));
    assert!(text(&t, g.sidebar).contains("✓"));
    let cells = t.backend().buffer();
    assert!(
        (0..150)
            .any(|x| cells[(x, 1)].symbol() == "+" && cells[(x, 1)].fg == rgb(app.theme().added))
    );
    assert!(
        (0..150)
            .any(|x| cells[(x, 1)].symbol() == "−" && cells[(x, 1)].fg == rgb(app.theme().removed))
    );
}

fn assert_header_marker(
    t: &mut Terminal<TestBackend>,
    app: &mut App,
    file: usize,
    marker: &str,
) -> String {
    render(t, app);
    let header = app
        .rows
        .iter()
        .position(|r| r.band == Some(Band::File) && r.file == Some(file))
        .unwrap();
    app.select_content(header, None);
    app.focus = Focus::Content;
    app.content_view.top = header;
    let g = render(t, app);
    assert_eq!(
        t.backend().buffer()[(g.content.x, g.content.y)].symbol(),
        marker
    );
    text(t, Rect::new(g.content.x, g.content.y, g.content.width, 1))
}

#[test]
fn scrolling_pins_the_visible_file_without_moving_or_retargeting_source() {
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        let (_dir, mut app) = fixture();
        app.prefs.layout = layout;
        app.prefs.all_files = true;
        app.prefs.show_comments = true;
        app.rebuild_rows();
        let mut t = Terminal::new(TestBackend::new(148, 18)).unwrap();
        let g = render(&mut t, &mut app);
        let bar = Rect::new(g.content.x, g.content.y - 1, g.content.width, 1);
        let first = app
            .rows
            .iter()
            .position(|r| r.band == Some(Band::File))
            .unwrap();
        let second = app
            .rows
            .iter()
            .rposition(|r| r.band == Some(Band::File))
            .unwrap();
        app.focus = Focus::Content;
        app.content_view.top = first;
        let source = app.rows.iter().position(|r| r.right.is_some()).unwrap();
        app.select_content(source, Some(Side::Right));
        let anchor = app.current_anchor().cloned().unwrap();
        render(&mut t, &mut app);
        assert!(!text(&t, bar).contains("src/cache.rs"));
        app.scroll_vertical((source - first) as isize);
        let g = render(&mut t, &mut app);
        assert_eq!(g.content_start, source);
        assert_eq!(g.content.y, bar.y + 1);
        let label = text(&t, bar);
        assert!(
            label.contains("src/cache.rs") && label.contains("+5 −1") && label.contains("Comment"),
            "{label}"
        );
        assert!(
            text(&t, Rect::new(g.content.x, g.content.y, g.content.width, 1))
                .contains("pub fn get")
        );
        let thread = app
            .rows
            .iter()
            .position(|r| matches!(r.band, Some(Band::Thread(_))))
            .unwrap();
        app.content_view.top = thread;
        render(&mut t, &mut app);
        assert!(text(&t, bar).contains("src/cache.rs"));
        assert!(app.rows[thread].file.is_none());
        app.content_view.top = second;
        render(&mut t, &mut app);
        assert!(!text(&t, bar).contains("cache.rs"));
        app.scroll_vertical(1);
        render(&mut t, &mut app);
        let label = text(&t, bar);
        assert!(
            label.contains("tests/cache.rs") && label.contains("+8 −0"),
            "{label}"
        );
        assert!(!label.contains("reviewed") && !label.contains("Comment"));
        assert_eq!(app.current_anchor(), Some(&anchor));
        app.content_view.top = app
            .rows
            .iter()
            .position(|r| r.band == Some(Band::Section(Section::Discussion)))
            .unwrap();
        render(&mut t, &mut app);
        assert!(!text(&t, bar).contains("cache.rs"));
    }
}

#[test]
fn narrow_file_bar_keeps_unicode_basename_and_never_creates_path_shortcuts() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.files[0].path = format!("{}`x`/末尾.rs", "nested/".repeat(30));
    app.receive(0, Ok(Response::Loaded(pr)));
    let mut t = Terminal::new(TestBackend::new(55, 12)).unwrap();
    render(&mut t, &mut app);
    let row = app
        .rows
        .iter()
        .position(|r| r.file == Some(0) && r.right.is_some())
        .unwrap();
    app.content_view.top = row;
    app.select_content(row, Some(Side::Right));
    let g = render(&mut t, &mut app);
    let bar = Rect::new(g.content.x, g.content.y - 1, g.content.width, 1);
    let title = text(&t, bar);
    // TestBackend retains a continuation cell after each wide grapheme.
    let buffer = t.backend().buffer();
    let first = (bar.x..bar.right())
        .find(|&x| buffer[(x, bar.y)].symbol() == "末")
        .unwrap();
    assert_eq!(buffer[(first + 2, bar.y)].symbol(), "尾");
    assert!(title.contains(".rs"), "{title}");
    assert!(
        g.shortcuts
            .iter()
            .flatten()
            .all(|hit| hit.area.y != bar.y || hit.key.code != KeyCode::Char('x'))
    );
}

#[test]
fn main_file_review_markers_are_pinned_per_file_through_toggle_fold_and_scroll() {
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        for width in [55, 160] {
            let (_dir, mut app) = fixture();
            let mut pr = demo::pull_request();
            pr.files[0].path = format!("世界/{}/TAIL_FILE.rs", "component/".repeat(24));
            app.receive(0, Ok(Response::Loaded(pr)));
            app.prefs.layout = layout;
            app.prefs.all_files = true;
            app.rebuild_rows();
            let mut t = Terminal::new(TestBackend::new(width, 36)).unwrap();
            assert_header_marker(&mut t, &mut app, 0, "○");
            let canonical_label = app.rows[app.cursor].text.clone();
            let generation = app.view_spec().generation;
            let draft = serde_json::to_value(&app.draft).unwrap();
            press(&mut app, 'V');
            assert_eq!(app.view_spec().generation, generation);
            assert_eq!(app.rows[app.cursor].text, canonical_label);
            assert_header_marker(&mut t, &mut app, 0, "✓");
            press(&mut app, 'V');
            assert_header_marker(&mut t, &mut app, 0, "○");
            press(&mut app, 'F');
            press(&mut app, 'V');
            app.horizontal = usize::MAX;
            let line = assert_header_marker(&mut t, &mut app, 0, "✓");
            assert!(line.contains("folded") && !line.contains('›'), "{line}");
            assert!(line.contains("+5 −1"), "{line}");
            // At minimum width the filename and folded suffix cannot both fit;
            // each remains reachable while the marker and counts stay pinned.
            let path = &app.pr.as_ref().unwrap().files[0].path;
            app.horizontal =
                unicode_width::UnicodeWidthStr::width(path.as_str()).saturating_sub(15);
            let line = assert_header_marker(&mut t, &mut app, 0, "✓");
            assert!(
                line.contains("TAIL_FILE.rs") && line.contains("+5 −1"),
                "{line}"
            );
            assert!(app.rows[app.cursor].text.ends_with("folded"));
            assert!(app.current_anchor().is_none());
            assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
            assert_header_marker(&mut t, &mut app, 1, "○");
            assert_eq!(app.reviewed_count(), 1);
        }
    }
}

#[test]
fn alternate_local_file_headers_never_inherit_main_review_progress() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(140, 36)).unwrap();
    assert_header_marker(&mut t, &mut app, 0, "○");
    press(&mut app, 'V');
    assert_header_marker(&mut t, &mut app, 0, "✓");
    let original = app.pr.as_ref().unwrap().clone();
    let mut file = original.files[0].clone();
    file.coverage = crate::domain::PatchCoverage::Local;
    file.review_lines = Some(Vec::new());
    let theme = app.theme().clone();
    app.local.show_document(
        crate::local::LocalDocument {
            title: "Alternate read-only comparison".into(),
            files: vec![file],
            line: None,
            syntax_contexts: Default::default(),
        },
        &original,
        &app.prefs,
        &theme,
    );
    let g = render(&mut t, &mut app);
    let local = text(&t, g.local);
    assert!(local.contains("src/cache.rs"), "{local}");
    assert!(!local.contains('✓') && !local.contains('○'), "{local}");
    assert_eq!(app.reviewed_count(), 1);
}

#[test]
fn folded_unicode_filename_tail_remains_reachable_and_blank_tail_is_not_selectable() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.files[0].path = format!("世界/{}/_LAST.rs", "component".repeat(20));
    app.receive(0, Ok(Response::Loaded(pr)));
    app.prefs.sidebar_width = 30;
    press(&mut app, 'd');
    press(&mut app, 'F');
    let mut t = Terminal::new(TestBackend::new(120, 96)).unwrap();
    render(&mut t, &mut app);
    app.focus = Focus::Files;
    app.sidebar_horizontal = app.sidebar_horizontal_limit;
    let g = render(&mut t, &mut app);
    let y = g.sidebar.y + (app.sidebar_cursor - g.sidebar_start) as u16;
    assert!(text(&t, Rect::new(g.sidebar.x, y, g.sidebar.width, 1)).contains("_LAST.rs"));
    press(&mut app, 'J');
    let g = render(&mut t, &mut app);
    let cursor = app.cursor;
    let side = app.side;
    mouse(
        &mut app,
        g,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: g.content.x + 2,
            row: g.content.bottom() - 1,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!((app.cursor, app.side), (cursor, side));
}

#[test]
fn sidebar_section_click_keeps_keyboard_ownership_and_modal_hints_are_passive() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(120, 32)).unwrap();
    let g = render(&mut t, &mut app);
    mouse(
        &mut app,
        g,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: g.sidebar.x + 3,
            row: g.sidebar.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app.focus, Focus::Files);
    assert_section(&app, Section::Description);
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(app.focus, Focus::Files);
    press(&mut app, 'j');
    press(&mut app, 'j'); // CI loading section is a real typed section before files.
    assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(0));
    press(&mut app, '/');
    let g = render(&mut t, &mut app);
    assert!(!text(&t, Rect::new(0, 2, 120, 1)).contains("Split"));
    assert!(
        !t.backend()
            .buffer()
            .content
            .iter()
            .any(|c| c.symbol() == "1" && c.modifier.contains(Modifier::UNDERLINED))
    );
    assert!(!text(&t, Rect::new(g.sidebar.right() - 4, g.sidebar.y, 3, 1)).contains('p'));
    press(&mut app, '1');
    assert_eq!(app.search.as_deref(), Some("1"));
}

#[test]
fn compact_gap_hints_retain_unavailable_state_and_paused_git_is_not_advertised_ready() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(55, 12)).unwrap();
    let gap = app
        .rows
        .iter()
        .position(|r| matches!(r.band, Some(Band::Gap { .. })))
        .unwrap();
    let band = app.rows[gap].band;
    for (enabled, qualified, paused, expected) in [
        (false, false, false, "Git off"),
        (true, false, false, "Git waiting"),
        (true, true, true, "Git paused"),
    ] {
        app.local.enabled = enabled;
        app.local.qualified = qualified;
        app.local.paused = paused;
        render(&mut t, &mut app);
        let gap = app.rows.iter().position(|r| r.band == band).unwrap();
        app.select_content(gap, None);
        app.content_view.top = gap;
        let g = render(&mut t, &mut app);
        assert!(
            text(&t, g.content).contains(expected),
            "{}",
            text(&t, g.content)
        );
    }
}

#[test]
fn ordinary_markdown_entities_cannot_recreate_terminal_controls() {
    let (_dir, mut app) = fixture();
    let mut pr = demo::pull_request();
    pr.summary.body = "plain &#x1b;[2J &#13; &#x9b; &amp; `literal <tag>`".into();
    app.receive(0, Ok(Response::Loaded(pr)));
    for span in app
        .rows
        .iter()
        .filter_map(|r| r.rich.as_ref())
        .flat_map(|l| &l.spans)
    {
        assert!(
            span.content
                .chars()
                .all(|c| !c.is_control() || c == '\n' || c == '\t')
        );
    }
}

#[test]
fn local_progress_isolates_pr_repo_profile_head_and_unknown_version() {
    use crate::progress::Progress;
    let (dir, mut app) = fixture();
    press(&mut app, 'd');
    press(&mut app, 'V');
    let root = dir.path().join("state");
    let pr = demo::pull_request();
    let empty =
        |root: &std::path::Path, repo: &crate::domain::Repo, pr: &crate::domain::PullRequest| {
            assert!(Progress::load(root, repo, pr).unwrap().reviewed.is_empty())
        };
    let mut other = pr.clone();
    other.summary.head_sha.push('f');
    empty(&root, &app.repo, &other);
    other = pr.clone();
    other.summary.number += 1;
    empty(&root, &app.repo, &other);
    empty(&root, &"example/another".parse().unwrap(), &pr);
    empty(&dir.path().join("other-profile"), &app.repo, &pr);
    let path = Progress::path(&root, &app.repo, 42);
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    json["version"] = serde_json::json!(2);
    let bytes = serde_json::to_vec(&json).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    assert!(Progress::load(&root, &app.repo, &pr).is_err());
    app.receive(0, Ok(Response::Loaded(pr)));
    press(&mut app, 'd');
    press(&mut app, 'V');
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
