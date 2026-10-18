use super::*;
use crate::{
    demo,
    document::{Band, Section},
    domain::*,
    drafts::DraftStore,
    github::DiscussionUpdate,
    sidebar::Target,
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
fn press(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn draw_app(t: &mut Terminal<TestBackend>, app: &mut App) -> Geometry {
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
fn select_activity(app: &mut App, key: ActivityKey) {
    let index = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity() == Some(key))
        .unwrap();
    assert!(app.select_sidebar(index));
}
fn assert_activity(app: &App, key: ActivityKey) {
    assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(key)));
    assert_eq!(
        app.rows[app.content_view.top].band,
        Some(Band::Activity(key))
    );
    assert_eq!(
        app.sidebar_entries[app.sidebar_cursor].activity(),
        Some(key)
    );
    assert!(app.current_anchor().is_none());
}
fn click(app: &mut App, g: Geometry, index: usize) {
    assert!(
        mouse(
            app,
            g,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: g.sidebar.x + 3,
                row: g.sidebar.y
                    + (crate::sidebar::row_range(&app.sidebar_entries, index).start
                        - g.sidebar_start) as u16,
                modifiers: KeyModifiers::NONE,
            }
        )
        .is_none()
    );
}

#[test]
fn metadata_shares_author_row_and_long_suffix_is_reachable() {
    let (_dir, mut app, mut t) = fixture();
    let mut events = demo::pull_request().discussion;
    events[2].author = "author\nwith\ttabs\u{1b}".into();
    if let DiscussionKind::Inline(location) = &mut events[2].kind {
        location.review_id = None; // This test covers an ungrouped comment's metadata.
        location.path = Some(format!("{}FINAL_PATH_SUFFIX.rs", "long/".repeat(40)));
        location.in_reply_to = Some(77);
    }
    update(&mut app, events);
    let key = ActivityKey::Remote(ActivitySource::Inline, 2);
    select_activity(&mut app, key);
    let g = draw_app(&mut t, &mut app);
    assert_activity(&app, key);
    let row = &app.rows[app.cursor];
    let date = app.pr.as_ref().unwrap().discussion[2]
        .posted_at
        .unwrap()
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d")
        .to_string();
    assert!(row.text.contains(&format!("@author⏎with⇥tabs� · {date}")));
    assert!(row.text.contains("R20") && row.text.contains("Reply to inline comment #77"));
    assert!(!row.text.chars().any(char::is_control));
    let painted = text(&t, Rect::new(g.content.x, g.content.y, g.content.width, 1));
    assert!(painted.contains("@author") && painted.contains(&date));
    app.focus = Focus::Content;
    app.scroll_horizontal(isize::MAX);
    let g = draw_app(&mut t, &mut app);
    assert!(text(&t, g.content).contains("Reply to inline comment #77"));
    assert_activity(&app, key);
}

#[test]
fn sidebar_activity_targets_are_exact_and_source_actions_cannot_use_last_file() {
    let (_dir, mut app, mut t) = fixture();
    let draft = serde_json::to_value(&app.draft).unwrap();
    app.local.enabled = true;
    app.local.qualified = true;
    for key in [
        ActivityKey::Remote(ActivitySource::Conversation, 1),
        ActivityKey::Remote(ActivitySource::Review, 1),
        ActivityKey::Remote(ActivitySource::Inline, 2),
    ] {
        let g = draw_app(&mut t, &mut app);
        let index = app
            .sidebar_entries
            .iter()
            .position(|e| e.activity() == Some(key))
            .unwrap();
        click(&mut app, g, index);
        assert_activity(&app, key);
        assert_eq!(app.focus, Focus::Files);
        for code in [KeyCode::Enter, KeyCode::Char(' ')] {
            press(&mut app, code);
            assert_activity(&app, key);
            assert_eq!(app.focus, Focus::Files);
        }
        for c in ['F', 'V', 'o', 'c'] {
            press(&mut app, KeyCode::Char(c));
        }
        assert!(app.editor.is_none() && app.local.pane.is_none() && app.folded.is_empty());
        assert_eq!(app.reviewed_count(), 0);
        assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
        for c in ['f', '2', '1', 'v'] {
            press(&mut app, KeyCode::Char(c));
            draw_app(&mut t, &mut app);
            assert_activity(&app, key);
        }
    }
    press(&mut app, KeyCode::Char('d'));
    assert!(app.current_anchor().is_some());
}

#[test]
fn dividers_skip_keyboard_and_mouse_without_activating_previous_directory() {
    let (_dir, mut app, mut t) = fixture();
    app.prefs.tree = true;
    app.rebuild_sidebar();
    draw_app(&mut t, &mut app);
    app.select_sidebar(0);
    for code in [
        KeyCode::Down,
        KeyCode::Up,
        KeyCode::PageDown,
        KeyCode::PageUp,
        KeyCode::End,
        KeyCode::Home,
    ] {
        press(&mut app, code);
        assert!(app.sidebar_entries[app.sidebar_cursor].selectable());
    }
    let folder = app
        .sidebar_entries
        .iter()
        .position(|e| e.directory() == Some("src"))
        .unwrap();
    app.select_sidebar(folder);
    let before = (
        app.sidebar_cursor,
        app.cursor,
        app.focus,
        app.collapsed.clone(),
    );
    let g = draw_app(&mut t, &mut app);
    for index in app
        .sidebar_entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (!e.selectable()).then_some(i))
        .collect::<Vec<_>>()
    {
        assert!(
            text(
                &t,
                Rect::new(g.sidebar.x, g.sidebar.y + index as u16, g.sidebar.width, 1)
            )
            .contains('─')
        );
        click(&mut app, g, index);
        assert_eq!(
            (
                app.sidebar_cursor,
                app.cursor,
                app.focus,
                app.collapsed.clone()
            ),
            before
        );
    }
    app.focus = Focus::Content;
    let divider = app
        .sidebar_entries
        .iter()
        .position(|e| !e.selectable())
        .unwrap();
    click(&mut app, g, divider);
    assert_eq!(app.focus, Focus::Content);
}

#[test]
fn visible_sidebar_activity_stays_visible_when_tree_rows_change() {
    let (_dir, mut app, mut t) = fixture();
    let mut pr = demo::pull_request();
    pr.files = (0..40)
        .map(|i| {
            let mut file = pr.files[0].clone();
            file.path = format!("directory-{i:02}/file.rs");
            file
        })
        .collect();
    pr.discussion = (1..=40)
        .map(|id| DiscussionEntry {
            id: Some(id),
            author: format!("person-{id}"),
            ..pr.discussion[0].clone()
        })
        .collect();
    app.prefs.tree = true;
    app.receive(0, Ok(Response::Loaded(pr)));
    draw_app(&mut t, &mut app);
    let key = ActivityKey::Remote(ActivitySource::Conversation, 1);
    select_activity(&mut app, key);
    draw_app(&mut t, &mut app);
    assert!(crate::sidebar::visible(
        &app.sidebar_entries,
        app.sidebar_cursor,
        app.sidebar_view
    ));
    press(&mut app, KeyCode::Char('f'));
    let g = draw_app(&mut t, &mut app);
    assert_activity(&app, key);
    assert!(crate::sidebar::visible(
        &app.sidebar_entries,
        app.sidebar_cursor,
        app.sidebar_view
    ));
    let row = crate::sidebar::row_range(&app.sidebar_entries, app.sidebar_cursor).start;
    let y = g.sidebar.y + (row - g.sidebar_start) as u16;
    assert_eq!(t.backend().buffer()[(g.sidebar.x, y)].symbol(), "▌");
    assert!(text(&t, Rect::new(g.sidebar.x, y, g.sidebar.width, 1)).contains("@person-1"));
    // Rebuild must not recenter an intentionally scrolled-away selection.
    app.sidebar_view.top = row + 10;
    let top = app.sidebar_view.top;
    assert!(!crate::sidebar::visible(
        &app.sidebar_entries,
        app.sidebar_cursor,
        app.sidebar_view
    ));
    app.rebuild_sidebar();
    draw_app(&mut t, &mut app);
    assert_eq!(app.sidebar_view.top, top);
}

#[test]
fn staged_refresh_preserves_known_activity_without_late_navigation_theft() {
    for navigate_away in [false, true] {
        let (_dir, mut app, mut t) = fixture();
        let key = ActivityKey::Remote(ActivitySource::Review, 1);
        select_activity(&mut app, key);
        draw_app(&mut t, &mut app);
        let mut loading = demo::pull_request();
        loading.discussion.clear();
        loading.discussion_state = DiscussionState::Loading;
        app.receive(0, Ok(Response::Header(loading.clone())));
        assert_activity(&app, key);
        app.receive(0, Ok(Response::Loaded(loading)));
        assert_activity(&app, key);
        assert_eq!(app.focus, Focus::Files);
        assert!(
            app.rows
                .iter()
                .any(|r| r.text.contains("Showing previous entries"))
        );
        if navigate_away {
            press(&mut app, KeyCode::Char('d'));
        }
        let anchor = app.current_anchor().cloned();
        let mut refreshed = demo::pull_request().discussion;
        refreshed.reverse();
        refreshed
            .iter_mut()
            .find(|e| e.key(0) == key)
            .unwrap()
            .author = "new author".into();
        update(&mut app, refreshed);
        draw_app(&mut t, &mut app);
        if navigate_away {
            assert_eq!(app.current_anchor(), anchor.as_ref());
            assert_eq!(app.focus, Focus::Content);
        } else {
            assert_activity(&app, key);
        }
    }
}

#[test]
fn missing_or_unidentified_activity_falls_back_independently_not_to_source() {
    for transient in [false, true] {
        let (_dir, mut app, mut t) = fixture();
        let mut entries = demo::pull_request().discussion;
        if transient {
            entries[1] = entries[0].clone();
            entries[1].body = "Different body, identical sidebar label".into();
            for entry in &mut entries {
                entry.id = None;
                entry.author = "same".into();
            }
        }
        update(&mut app, entries.clone());
        let key = entries[1].key(1);
        select_activity(&mut app, key);
        draw_app(&mut t, &mut app);
        entries.reverse();
        if !transient {
            entries.retain(|e| e.key(0) != key);
        }
        update(&mut app, entries);
        draw_app(&mut t, &mut app);
        assert_eq!(
            app.rows[app.cursor].band,
            Some(Band::Section(Section::Discussion))
        );
        assert_eq!(
            app.rows[app.content_view.top].band,
            Some(Band::Section(Section::Discussion))
        );
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].target,
            Target::Section(Section::Discussion)
        );
        assert!(app.current_anchor().is_none());
    }
    let (_dir, mut app, mut t) = fixture();
    select_activity(&mut app, ActivityKey::Remote(ActivitySource::Review, 1));
    let mut next = demo::pull_request();
    next.summary.head_sha = "a".repeat(40);
    next.summary.body = "More description before source\n\n".repeat(60);
    next.discussion.clear();
    next.discussion_state = DiscussionState::Loading;
    app.receive(0, Ok(Response::Loaded(next)));
    draw_app(&mut t, &mut app);
    assert_eq!(
        app.rows[app.cursor].band,
        Some(Band::Section(Section::Discussion))
    );
    assert_eq!(
        app.rows[app.content_view.top].band,
        Some(Band::Section(Section::Discussion))
    );
    assert!(app.current_anchor().is_none());
}

#[test]
fn activity_body_selection_and_viewport_follow_owner_not_numeric_rows() {
    for (transient, removed) in [(false, false), (false, true), (true, false)] {
        let (_dir, mut app, mut t) = fixture();
        let mut old = demo::pull_request();
        if transient {
            old.discussion[1] = old.discussion[0].clone();
            for entry in &mut old.discussion {
                entry.id = None;
            }
        }
        app.receive(0, Ok(Response::Loaded(old.clone())));
        let key = old.discussion[1].key(1);
        let header = app
            .rows
            .iter()
            .position(|r| r.band == Some(Band::Activity(key)))
            .unwrap();
        let body = header + 1;
        assert!(app.rows[body].band.is_none() && app.rows[body].file.is_none());
        // A direct body selection (e.g. search, mouse, PageDown) must update
        // the sidebar without first passing through the event header.
        app.jump_diff();
        app.select_content(body, None);
        app.content_view.top = body;
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(key)
        );
        assert!(app.current_anchor().is_none());
        // A stale update must not reset even an unidentified body landmark.
        let before = (app.cursor, app.content_view.top, app.sidebar_cursor);
        app.receive(
            0,
            Ok(Response::Discussion(DiscussionUpdate {
                number: old.summary.number,
                base_sha: "e".repeat(40),
                head_sha: old.summary.head_sha.clone(),
                entries: vec![],
                warnings: vec![],
            })),
        );
        assert_eq!(
            (app.cursor, app.content_view.top, app.sidebar_cursor),
            before
        );
        old.summary.head_sha = "a".repeat(40);
        old.summary.body = "New content inserted before activity\n\n".repeat(60);
        if removed {
            old.discussion.retain(|e| e.key(0) != key);
        }
        app.receive(0, Ok(Response::Loaded(old)));
        draw_app(&mut t, &mut app);
        if transient || removed {
            assert_eq!(
                app.rows[app.cursor].band,
                Some(Band::Section(Section::Discussion))
            );
            assert_eq!(
                app.rows[app.content_view.top].band,
                Some(Band::Section(Section::Discussion))
            );
        } else {
            assert_activity(&app, key);
        }
        assert!(app.current_anchor().is_none());
        press(&mut app, KeyCode::Char('c'));
        assert!(app.editor.is_none());
    }
}

#[test]
fn git_status_precedes_bottom_shortcuts_and_save_state() {
    for (w, h) in [(160, 36), (55, 12)] {
        let (_dir, mut app, mut t) = fixture();
        t.backend_mut().resize(w, h);
        app.local.enabled = true;
        app.local.status = "Git: ready".into();
        app.unsaved = true;
        draw_app(&mut t, &mut app);
        assert!(text(&t, Rect::new(0, h - 2, w - 1, 1)).contains("Git: ready"));
        let bottom = text(&t, Rect::new(0, h - 1, w - 1, 1));
        assert!(bottom.contains("UNSAVED") && bottom.contains("Tab"));
        press(&mut app, KeyCode::Char('?'));
        draw_app(&mut t, &mut app);
        assert!(text(&t, Rect::new(0, h - 2, w - 1, 1)).contains("Git: ready"));
        assert!(text(&t, Rect::new(0, h - 1, w - 1, 1)).contains("UNSAVED"));
    }
}

#[test]
fn timestamps_use_process_local_timezone_with_dst_and_date_rollover() {
    if let Ok(zone) = std::env::var("GHT_TIMEZONE_CHILD") {
        let expected = match zone.as_str() {
            "America/Los_Angeles" | "PST8PDT,M3.2.0,M11.1.0" => [
                "2026-10-15 02:12 PDT",
                "2026-01-14 17:30 PST",
                "2026-11-01 01:30 PDT",
                "2026-11-01 01:30 PST",
            ],
            "Asia/Kolkata" => [
                "2026-10-15 14:42 IST",
                "2026-01-15 07:00 IST",
                "2026-11-01 14:00 IST",
                "2026-11-01 15:00 IST",
            ],
            "Pacific/Honolulu" => [
                "2026-10-14 23:12 HST",
                "2026-01-14 15:30 HST",
                "2026-10-31 22:30 HST",
                "2026-10-31 23:30 HST",
            ],
            "Etc/GMT+8" => [
                "2026-10-15 01:12 Etc/GMT+8",
                "2026-01-14 17:30 Etc/GMT+8",
                "2026-11-01 00:30 Etc/GMT+8",
                "2026-11-01 01:30 Etc/GMT+8",
            ],
            _ => [
                "2026-10-15 09:12 UTC",
                "2026-01-15 01:30 UTC",
                "2026-11-01 08:30 UTC",
                "2026-11-01 09:30 UTC",
            ],
        };
        for (time, expected) in [
            "2026-10-15T09:12:00Z",
            "2026-01-15T01:30:00Z",
            "2026-11-01T08:30:00Z",
            "2026-11-01T09:30:00Z",
        ]
        .into_iter()
        .zip(expected)
        {
            let entry = DiscussionEntry {
                posted_at: Some(time.parse().unwrap()),
                ..Default::default()
            };
            assert_eq!(crate::activity::metadata(&entry), expected);
        }
        return;
    }
    for zone in [
        "UTC",
        "America/Los_Angeles",
        "Asia/Kolkata",
        "Pacific/Honolulu",
        "PST8PDT,M3.2.0,M11.1.0",
        "Etc/GMT+8",
    ] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "ui::activity_navigation_tests::timestamps_use_process_local_timezone_with_dst_and_date_rollover", "--nocapture"])
            .env("TZ",zone).env("GHT_TIMEZONE_CHILD",zone).output().unwrap();
        assert!(
            output.status.success(),
            "{zone}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
