use super::*;
use crate::{
    demo, document::Band, domain::*, drafts::DraftStore, github::DiscussionUpdate, sidebar,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

fn fixture() -> (tempfile::TempDir, App, Terminal<TestBackend>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    (dir, app, Terminal::new(TestBackend::new(160, 36)).unwrap())
}
fn key(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn render(t: &mut Terminal<TestBackend>, app: &mut App) -> Geometry {
    let mut g = Geometry::default();
    t.draw(|f| g = draw(f, app)).unwrap();
    g
}
fn text(t: &Terminal<TestBackend>, area: Rect) -> String {
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| t.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn mouse_at(app: &mut App, g: Geometry, x: u16, y: u16, kind: MouseEventKind) {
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
fn update(app: &mut App, entries: Vec<DiscussionEntry>) {
    let pr = app.pr.as_ref().unwrap();
    let update = DiscussionUpdate {
        number: pr.summary.number,
        head_sha: pr.summary.head_sha.clone(),
        base_sha: pr.base_sha.clone(),
        entries,
        warnings: vec![],
    };
    app.receive(0, Ok(Response::Discussion(update)));
}
fn inline(
    app: &mut App,
    patch: Option<&str>,
    side: Option<Side>,
    line: Option<u32>,
    original: Option<u32>,
) -> ActivityKey {
    let event = DiscussionEntry {
        id: Some(701),
        author: "reader".into(),
        body: "Please retain this message.".into(),
        posted_at: Some("2026-10-15T09:12:00Z".parse().unwrap()),
        kind: DiscussionKind::Inline(InlineLocation {
            path: Some("historical.rs".into()),
            side,
            line,
            original_line: original,
            diff_hunk: patch.map(str::to_owned),
            ..Default::default()
        }),
    };
    let target = event.key(0);
    update(app, vec![event]);
    let index = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity() == Some(target))
        .unwrap();
    app.select_sidebar(index);
    target
}

#[test]
fn three_lines_share_a_card_surface_and_all_click_to_the_same_activity() {
    for theme in ["github-light", "github-dark-default"] {
        let (_dir, mut app, mut t) = fixture();
        app.set_theme(theme).unwrap();
        let target = inline(
            &mut app,
            Some("@@ -1 +1 @@\n-old\n+new\n"),
            Some(Side::Right),
            Some(1),
            Some(1),
        );
        let g = render(&mut t, &mut app);
        let range = sidebar::row_range(&app.sidebar_entries, app.sidebar_cursor);
        assert_eq!(range.len(), 3);
        let y = g.sidebar.y + (range.start - g.sidebar_start) as u16;
        for (offset, rail) in ["╭", "│", "╰"].into_iter().enumerate() {
            let y = y + offset as u16;
            assert_eq!(t.backend().buffer()[(g.sidebar.x, y)].symbol(), "▌");
            assert_eq!(t.backend().buffer()[(g.sidebar.x + 1, y)].symbol(), rail);
            assert_eq!(
                t.backend().buffer()[(g.sidebar.x + 3, y)].bg,
                rgb(app.theme().active_panel())
            );
            mouse_at(
                &mut app,
                g,
                g.sidebar.x + 4,
                y,
                MouseEventKind::Down(MouseButton::Left),
            );
            assert_eq!(
                app.sidebar_entries[app.sidebar_cursor].activity(),
                Some(target)
            );
            assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(target)));
            assert_eq!(app.focus, Focus::Files);
        }
        assert!(text(&t, Rect::new(g.sidebar.x, y, g.sidebar.width, 1)).contains("@reader"));
        assert!(text(&t, Rect::new(g.sidebar.x, y + 1, g.sidebar.width, 1)).contains("2026-10"));
        assert!(
            t.backend().buffer()[(g.sidebar.x + 3, y)]
                .modifier
                .contains(Modifier::BOLD)
        );
        assert!(
            text(&t, Rect::new(g.sidebar.x, y + 2, g.sidebar.width, 1)).contains("Please retain")
        );
        assert!(!text(&t, g.sidebar).contains("historical.rs"));
    }
}

#[test]
fn timestamps_are_right_aligned_pinned_when_fitting_and_reachable_in_narrow_cards() {
    for theme in ["github-light", "github-dark-default"] {
        let (_dir, mut app, mut t) = fixture();
        app.set_theme(theme).unwrap();
        let mut event = demo::pull_request().discussion[0].clone();
        event.author = format!("{}-name", "long".repeat(30));
        event.body = format!("{} preview-suffix", "preview ".repeat(30));
        update(&mut app, vec![event]);
        let index = app
            .sidebar_entries
            .iter()
            .position(|e| e.activity().is_some())
            .unwrap();
        app.select_sidebar(index);
        app.focus = Focus::Files;
        for width in [60, 18, 60] {
            app.set_sidebar_width(width);
            let g = render(&mut t, &mut app);
            let range = sidebar::row_range(&app.sidebar_entries, index);
            let y = g.sidebar.y + (range.start - g.sidebar_start) as u16 + 1;
            let timestamp = app.sidebar_entries[index].lines()[1].clone();
            for offset in [0, isize::MAX] {
                if offset == 0 {
                    app.sidebar_horizontal = 0;
                } else {
                    app.scroll_horizontal(offset);
                }
                let g = render(&mut t, &mut app);
                let area = Rect::new(g.sidebar.x + 3, y, g.sidebar.width - 4, 1);
                let painted = text(&t, area);
                if Line::raw(&timestamp).width() <= area.width as usize {
                    assert!(painted.ends_with(&timestamp), "{painted:?}");
                    assert_eq!(painted.trim_start(), timestamp);
                } else if offset == 0 {
                    assert!(painted.ends_with('›'));
                } else {
                    assert!(painted.starts_with('‹'));
                    let suffix: String = timestamp.chars().rev().take(3).collect();
                    let suffix: String = suffix.chars().rev().collect();
                    assert!(painted.ends_with(&suffix), "{painted:?}");
                    assert!(!painted.contains('›'));
                }
                assert_eq!(
                    t.backend().buffer()[(area.right() - 1, y)].fg,
                    rgb(app.theme().muted)
                );
                assert!(
                    !t.backend().buffer()[(area.right() - 1, y)]
                        .modifier
                        .contains(Modifier::BOLD)
                );
                mouse_at(
                    &mut app,
                    g,
                    area.right() - 1,
                    y,
                    MouseEventKind::Down(MouseButton::Left),
                );
                assert_eq!(app.sidebar_cursor, index);
                assert!(app.current_anchor().is_none());
            }
        }
        let mut unknown = app.pr.as_ref().unwrap().discussion[0].clone();
        unknown.posted_at = None;
        update(&mut app, vec![unknown]);
        app.scroll_horizontal(isize::MAX);
        let g = render(&mut t, &mut app);
        let row = sidebar::row_range(&app.sidebar_entries, index).start;
        let y = g.sidebar.y + (row - g.sidebar_start) as u16 + 1;
        let area = Rect::new(g.sidebar.x + 3, y, g.sidebar.width - 4, 1);
        assert_eq!(text(&t, area).trim_start(), "Date unavailable");
    }
}

#[test]
fn physical_row_scrolling_clipped_card_hits_and_draft_view_are_independent() {
    let (_dir, mut app, mut t) = fixture();
    let template = demo::pull_request().discussion[0].clone();
    update(
        &mut app,
        (1..=40)
            .map(|id| DiscussionEntry {
                id: Some(id),
                author: format!("person-{id}"),
                body: format!("message-{id}"),
                ..template.clone()
            })
            .collect(),
    );
    t.backend_mut().resize(100, 14);
    render(&mut t, &mut app);
    app.focus = Focus::Files;
    key(&mut app, KeyCode::End);
    let g = render(&mut t, &mut app);
    let selected = app.sidebar_cursor;
    let range = sidebar::row_range(&app.sidebar_entries, selected);
    assert!(
        range.start >= g.sidebar_start && range.end <= g.sidebar_start + g.sidebar.height as usize
    );
    assert!(text(&t, g.sidebar).contains("message-40"));
    let top = app.sidebar_view.top;
    key(&mut app, KeyCode::Char('D'));
    render(&mut t, &mut app);
    key(&mut app, KeyCode::Tab);
    render(&mut t, &mut app);
    assert_eq!(app.sidebar_view.top, top);
    assert_eq!(app.sidebar_cursor, selected);
    let first = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity().is_some())
        .unwrap();
    let range = sidebar::row_range(&app.sidebar_entries, first);
    app.sidebar_view.top = range.start + 1;
    let g = render(&mut t, &mut app);
    assert_eq!(
        t.backend().buffer()[(g.sidebar.x + 1, g.sidebar.y)].symbol(),
        "│"
    );
    mouse_at(
        &mut app,
        g,
        g.sidebar.x + 4,
        g.sidebar.y,
        MouseEventKind::Down(MouseButton::Left),
    );
    assert_eq!(app.sidebar_cursor, first);
    let selected = app.sidebar_cursor;
    let g = render(&mut t, &mut app);
    mouse_at(
        &mut app,
        g,
        g.sidebar.x + 4,
        g.sidebar.y,
        MouseEventKind::ScrollDown,
    );
    assert_eq!(app.sidebar_cursor, selected);
    let g = render(&mut t, &mut app);
    let bottom = g.sidebar.bottom() - 1;
    let expected = sidebar::entry_at_row(
        &app.sidebar_entries,
        g.sidebar_start + g.sidebar.height as usize - 1,
    )
    .unwrap();
    mouse_at(
        &mut app,
        g,
        g.sidebar.x + 4,
        bottom,
        MouseEventKind::Down(MouseButton::Left),
    );
    assert_eq!(app.sidebar_cursor, expected);
    for code in [
        KeyCode::PageDown,
        KeyCode::PageUp,
        KeyCode::Home,
        KeyCode::End,
    ] {
        key(&mut app, code);
        let g = render(&mut t, &mut app);
        let range = sidebar::row_range(&app.sidebar_entries, app.sidebar_cursor);
        assert!(
            range.start >= g.sidebar_start
                && range.end <= g.sidebar_start + g.sidebar.height as usize
        );
        assert!(app.sidebar_entries[app.sidebar_cursor].selectable());
    }
    t.backend_mut().resize(55, 12);
    render(&mut t, &mut app);
    key(&mut app, KeyCode::End);
    let g = render(&mut t, &mut app);
    let range = sidebar::row_range(&app.sidebar_entries, app.sidebar_cursor);
    assert!(
        range.start >= g.sidebar_start && range.end <= g.sidebar_start + g.sidebar.height as usize
    );
}

#[test]
fn previews_are_bounded_readable_inert_and_do_not_mutate_bodies() {
    use crate::activity::preview;
    assert_eq!(preview(""), "(No message)");
    assert_eq!(
        preview("**Keep**\r\n`<tags>` &amp; text"),
        "Keep <tags> & text"
    );
    assert_eq!(
        preview("<p>Hello <strong>world</strong></p><script>bad()</script>"),
        "Hello world"
    );
    assert_eq!(preview("🇺🇸 👩‍💻 e\u{301}"), "🇺🇸 👩‍💻 e\u{301}");
    for body in [
        "&#x1b;[2J",
        "<p>&#13;&#x1b;[2J</p>",
        "x\u{1b}[2J",
        "<style>bad</style><p>safe</p>",
    ] {
        assert!(!preview(body).chars().any(char::is_control));
    }
    let long = format!("{}TAIL", "word ".repeat(5000));
    assert!(preview(&long).len() < 600);
    assert!(!preview(&long).contains("TAIL"));
    let (_dir, mut app, mut t) = fixture();
    let mut events = demo::pull_request().discussion;
    events[0].body = "<p>Body &#x1b;[2J</p>".into();
    let raw = events[0].body.clone();
    update(&mut app, events);
    render(&mut t, &mut app);
    assert_eq!(app.pr.as_ref().unwrap().discussion[0].body, raw);
}

#[test]
fn recorded_diff_has_lines_colors_and_no_source_authority_in_either_layout() {
    const PATCH: &str = "@@ -8,3 +8,3 @@ historical\n context\n-old token\n+new token\n tail\n";
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        for side in [Side::Left, Side::Right] {
            let (_dir, mut app, mut t) = fixture();
            app.prefs.layout = layout;
            let target = inline(&mut app, Some(PATCH), Some(side), Some(19), Some(9));
            app.local.enabled = true;
            app.local.qualified = true;
            let g = render(&mut t, &mut app);
            let painted = text(&t, g.content);
            assert!(painted.contains("@@ -8,3 +8,3 @@"));
            assert!(painted.contains("-old token") && painted.contains("+new token"));
            let header = app.cursor;
            let excerpt: Vec<_> = app
                .rows
                .iter()
                .enumerate()
                .skip(header + 1)
                .filter(|(_, r)| {
                    r.kind == LineKind::Hunk
                        || matches!(r.kind, LineKind::Added | LineKind::Removed)
                })
                .map(|(i, _)| i)
                .collect();
            assert_eq!(excerpt.len(), 3);
            let marked = app.rows.iter().find(|r| r.text.starts_with('▶')).unwrap();
            assert!(marked.text.ends_with(if side == Side::Left {
                "-old token"
            } else {
                "+new token"
            }));
            let draft = serde_json::to_value(&app.draft).unwrap();
            let folded = app.folded.clone();
            for index in excerpt {
                let row = &app.rows[index];
                assert!(
                    row.anchor.is_none()
                        && row.file.is_none()
                        && row.left.is_none()
                        && row.right.is_none()
                        && row.band.is_none()
                );
                let y = g.content.y + (index - g.content_start) as u16;
                if row.kind == LineKind::Added {
                    assert_eq!(
                        t.backend().buffer()[(g.content.right() - 1, y)].bg,
                        rgb(app.theme().added_bg)
                    );
                }
                mouse_at(
                    &mut app,
                    g,
                    g.content.x + 2,
                    y,
                    MouseEventKind::Down(MouseButton::Left),
                );
                assert_eq!(
                    app.sidebar_entries[app.sidebar_cursor].activity(),
                    Some(target)
                );
                assert!(app.current_anchor().is_none());
                assert_eq!(app.action_file(), None);
                for c in ['c', 'o', 'F', 'V'] {
                    key(&mut app, KeyCode::Char(c));
                }
                assert!(app.editor.is_none());
                assert!(app.local.request.is_none());
                assert_eq!(app.folded, folded);
                assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
            }
            key(&mut app, KeyCode::Char('/'));
            app.paste("new token");
            key(&mut app, KeyCode::Enter);
            assert!(app.rows[app.cursor].text.contains("new token"));
            assert_eq!(
                app.sidebar_entries[app.sidebar_cursor].activity(),
                Some(target)
            );
            t.backend_mut().resize(55, 12);
            render(&mut t, &mut app);
            assert!(app.current_anchor().is_none());
            assert_eq!(
                app.sidebar_entries[app.sidebar_cursor].activity(),
                Some(target)
            );
        }
    }
}

#[test]
fn missing_malformed_partial_outdated_and_oversized_recorded_context_are_explicit() {
    let (_dir, mut app, mut t) = fixture();
    let oversized = format!("@@ -1 +1 @@\n-{}\n+x\n", "x".repeat(65536));
    for (patch, expected) in [
        (None, "Recorded diff context unavailable."),
        (Some("@@ broken @@\n+value"), "malformed hunk"),
        (Some("@@ -4294967295,2 +1 @@\n a\n b"), "malformed hunk"),
        (Some(oversized.as_str()), "exceeds preview limits"),
        (
            Some("@@ -1,3 +1,3 @@\n context\n-old\n+new"),
            "partial hunk",
        ),
    ] {
        inline(&mut app, patch, Some(Side::Right), None, Some(2));
        let g = render(&mut t, &mut app);
        assert!(text(&t, g.content).contains(expected), "{expected}");
        assert!(
            app.rows
                .iter()
                .skip(app.cursor)
                .all(|r| r.anchor.is_none() && r.file.is_none())
        );
    }
    let partial = "@@ -1,3 +1,3 @@\n context\n-old\n+new";
    assert!(
        parse_patch(partial).is_err(),
        "canonical review parser must remain strict"
    );
    inline(&mut app, Some(partial), None, None, None);
    let g = render(&mut t, &mut app);
    assert!(text(&t, g.content).contains("current line unavailable"));
    assert!(
        !app.rows
            .iter()
            .skip(app.cursor)
            .any(|r| r.text.starts_with('▶'))
    );
    let patch = format!(
        "@@ -1,40 +1,40 @@\n{}",
        (1..=40)
            .map(|i| format!(" context {i}\n"))
            .collect::<String>()
    );
    inline(
        &mut app,
        Some(&patch),
        Some(Side::Right),
        Some(20),
        Some(20),
    );
    render(&mut t, &mut app);
    assert_eq!(
        app.rows
            .iter()
            .skip(app.cursor)
            .filter(|r| r.kind == LineKind::Context)
            .count(),
        9
    );
    assert!(
        app.rows
            .iter()
            .any(|r| r.text.contains("earlier context lines omitted"))
    );
    assert!(
        app.rows
            .iter()
            .any(|r| r.text.contains("later context lines omitted"))
    );
}

#[test]
fn historical_excerpt_ownership_survives_real_prepared_recovery_and_refresh() {
    use crate::{
        local::{Recovery, Snapshot},
        local_worker::{Event, Reply},
    };
    let (_dir, mut app, mut t) = fixture();
    let mut pr = demo::pull_request();
    pr.base_sha = "b".repeat(40);
    let mut recovered = pr.files[0].clone();
    recovered.coverage = PatchCoverage::Local;
    recovered.review_lines = Some(vec![]);
    pr.files[0].coverage = PatchCoverage::Missing;
    pr.files[0].lines.clear();
    app.receive(0, Ok(Response::Loaded(pr)));
    let target = inline(
        &mut app,
        Some("@@ -1 +1 @@\n-old historical\n+new historical\n"),
        Some(Side::Right),
        Some(1),
        Some(1),
    );
    render(&mut t, &mut app);
    let row = app
        .rows
        .iter()
        .position(|r| r.text.ends_with("+new historical"))
        .unwrap();
    app.select_content(row, None);
    app.content_view.top = row;
    let draft = serde_json::to_value(&app.draft).unwrap();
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
                notes: vec![],
                projection: Some(Box::new(prepared)),
            },
        )),
    });
    render(&mut t, &mut app);
    assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(target)));
    assert_eq!(
        app.rows[app.content_view.top].band,
        Some(Band::Activity(target))
    );
    assert!(app.current_anchor().is_none());
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
    let events = app.pr.as_ref().unwrap().discussion.clone();
    update(&mut app, events);
    render(&mut t, &mut app);
    assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(target)));
}

#[test]
fn wide_table_in_activity_scrolls_to_complete_right_edge_without_source_authority() {
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        let (_dir, mut app, mut t) = fixture();
        app.prefs.layout = layout;
        let event = DiscussionEntry {
            id: Some(701),
            author: "table-reader".into(),
            body: include_str!("../fixtures/ownership-table.md").into(),
            ..Default::default()
        };
        let target = event.key(0);
        update(&mut app, vec![event]);
        t.backend_mut().resize(55, 12);
        render(&mut t, &mut app);
        let index = app
            .rows
            .iter()
            .position(|r| r.text.contains("Approval policy"))
            .unwrap();
        app.select_content(index, None);
        app.content_view.top = index;
        app.focus = Focus::Content;
        let g = render(&mut t, &mut app);
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(target)
        );
        assert!(text(&t, g.content).contains('›'));
        app.scroll_horizontal(isize::MAX);
        let g = render(&mut t, &mut app);
        let line = text(&t, Rect::new(g.content.x, g.content.y, g.content.width, 1));
        assert!(
            line.contains('‹') && line.contains('│') && !line.contains('›'),
            "{line}"
        );
        assert!(app.current_anchor().is_none());
        for c in ['c', 'o', 'F', 'V'] {
            key(&mut app, KeyCode::Char(c));
        }
        assert!(app.editor.is_none() && app.action_file().is_none());
        t.backend_mut().resize(160, 36);
        render(&mut t, &mut app);
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(target)
        );
        assert!(app.current_anchor().is_none());
        assert!(
            t.backend()
                .buffer()
                .content
                .iter()
                .all(|c| !c.modifier.contains(Modifier::HIDDEN))
        );
    }
}
