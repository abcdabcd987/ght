use super::*;
use crate::{
    activity,
    conversation::{Action, Target as ReplyTarget},
    demo,
    document::{Band, ReviewRail},
    domain::*,
    drafts::DraftStore,
    github::DiscussionUpdate,
    sidebar,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

fn grouped() -> PullRequest {
    let mut pr = demo::pull_request();
    let DiscussionKind::Inline(l) = &mut pr.discussion[2].kind else {
        panic!()
    };
    l.review_id = Some(1);
    // Same author/time is deliberately not enough to merge reviews.
    pr.discussion[3].author = pr.discussion[1].author.clone();
    pr.discussion[3].posted_at = pr.discussion[1].posted_at;
    let mut reply = pr.discussion[2].clone();
    reply.id = Some(4);
    reply.body = "Reply in a different review".into();
    let DiscussionKind::Inline(l) = &mut reply.kind else {
        panic!()
    };
    l.review_id = Some(3);
    l.in_reply_to = Some(2);
    let mut orphan = reply.clone();
    orphan.id = Some(5);
    orphan.body = "Parent is unavailable".into();
    let DiscussionKind::Inline(l) = &mut orphan.kind else {
        panic!()
    };
    l.review_id = Some(999);
    l.line = None;
    l.original_line = Some(17);
    l.thread = None;
    let mut transient = orphan.clone();
    transient.id = None;
    transient.body = "Transient comment".into();
    let DiscussionKind::Inline(l) = &mut transient.kind else {
        panic!()
    };
    l.review_id = Some(1);
    pr.discussion.extend([reply, orphan, transient]);
    pr
}
fn fixture(pr: PullRequest) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        false,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(pr)));
    (dir, app)
}
fn render(app: &mut App, width: u16, height: u16) -> (Terminal<TestBackend>, Geometry) {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut g = Geometry::default();
    t.draw(|f| g = draw(f, app)).unwrap();
    (t, g)
}
fn key(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn update(app: &mut App, entries: Vec<DiscussionEntry>) {
    let pr = app.pr.as_ref().unwrap();
    app.receive(
        0,
        Ok(Response::Discussion(DiscussionUpdate {
            number: pr.summary.number,
            head_sha: pr.summary.head_sha.clone(),
            base_sha: pr.base_sha.clone(),
            entries,
            warnings: vec![],
        })),
    );
}
fn child() -> ActivityKey {
    ActivityKey::Remote(ActivitySource::Inline, 2)
}
fn row_for(app: &App, key: ActivityKey) -> usize {
    app.rows
        .iter()
        .position(|r| r.band == Some(Band::Activity(key)))
        .unwrap()
}
fn area_text(t: &Terminal<TestBackend>, area: Rect) -> String {
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| t.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn exact_review_membership_shared_projection_keeps_orphans_and_original_transient_keys() {
    let pr = grouped();
    let blocks = activity::blocks(&pr.discussion);
    assert_eq!(
        blocks
            .iter()
            .map(|b| (b.entry, b.comments.clone()))
            .collect::<Vec<_>>(),
        [(0, vec![]), (1, vec![2, 6]), (3, vec![4]), (5, vec![])]
    );
    let (_dir, mut app) = fixture(pr.clone());
    render(&mut app, 120, 40);
    let expected = [0, 1, 2, 6, 3, 4, 5].map(|i| pr.discussion[i].key(i));
    assert_eq!(
        app.sidebar_entries
            .iter()
            .filter_map(|e| e.activity())
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        app.rows
            .iter()
            .filter_map(|r| match r.band {
                Some(Band::Activity(k)) => Some(k),
                _ => None,
            })
            .collect::<Vec<_>>(),
        expected
    );
    let transient = ActivityKey::Transient(6);
    app.jump_activity(transient);
    assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(transient)));
    key(&mut app, KeyCode::Char('R'));
    let editor = app.conversation.editor.as_ref().unwrap();
    let draft = app
        .conversation
        .book
        .as_ref()
        .unwrap()
        .drafts
        .iter()
        .find(|d| d.id == editor.id)
        .unwrap();
    assert_eq!(draft.target, ReplyTarget::Inline { root_id: 2 });
    key(&mut app, KeyCode::Esc);

    let mut duplicate = pr.discussion;
    duplicate.push(duplicate[1].clone());
    let blocks = activity::blocks(&duplicate);
    assert!(
        blocks
            .iter()
            .find(|b| b.entry == 1)
            .unwrap()
            .comments
            .is_empty()
    );
    assert!(blocks.iter().any(|b| b.entry == 2) && blocks.iter().any(|b| b.entry == 6));
    let mut indices = blocks
        .iter()
        .flat_map(|b| std::iter::once(b.entry).chain(b.comments.iter().copied()))
        .collect::<Vec<_>>();
    indices.sort_unstable();
    assert_eq!(indices, (0..duplicate.len()).collect::<Vec<_>>());
}

#[test]
fn review_decision_body_context_and_single_line_children_render_as_one_group() {
    for (width, height) in [(120, 40), (55, 12)] {
        let (_dir, mut app) = fixture(grouped());
        app.local.enabled = true;
        render(&mut app, width, height);
        let start = row_for(&app, ActivityKey::Remote(ActivitySource::Review, 1));
        let child_row = row_for(&app, child());
        let next = row_for(&app, ActivityKey::Remote(ActivitySource::Review, 3));
        assert!(app.rows[start].text.contains("CHANGES REQUESTED"));
        assert!(
            app.rows[start + 1..child_row]
                .iter()
                .any(|r| r.text.contains("regression"))
        );
        assert_eq!(app.rows[child_row].review_rail, ReviewRail::Body);
        assert!(
            app.rows[child_row + 1..next]
                .iter()
                .all(|r| r.anchor.is_none() && r.file.is_none())
        );
        assert!(
            app.rows[child_row + 1..next]
                .iter()
                .any(|r| r.text.contains("clock"))
        );
        let index = app
            .sidebar_entries
            .iter()
            .position(|e| e.activity() == Some(child()))
            .unwrap();
        assert_eq!(app.sidebar_entries[index].height(), 1);
        assert!(
            app.sidebar_entries[index]
                .label()
                .starts_with("cache.rs:20 — ")
        );
        assert!(!app.sidebar_entries[index].label().contains("2026"));
        let orphan = app
            .sidebar_entries
            .iter()
            .find(|e| e.activity() == Some(ActivityKey::Remote(ActivitySource::Inline, 5)))
            .unwrap();
        assert!(orphan.label().starts_with("cache.rs:17 (old) — "));
        // Even with a clipped parent, its one-line child has a distinct hit target.
        app.sidebar_view.top = sidebar::row_range(&app.sidebar_entries, index).start;
        let (_, g) = render(&mut app, width, height);
        let y = g.sidebar.y
            + (sidebar::row_range(&app.sidebar_entries, index).start - g.sidebar_start) as u16;
        assert!(
            mouse(
                &mut app,
                g,
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: g.sidebar.x + 4,
                    row: y,
                    modifiers: KeyModifiers::NONE
                }
            )
            .is_none()
        );
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(child())
        );
        assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(child())));
    }
}

#[test]
fn grouped_child_body_mouse_then_shift_u_needs_no_intervening_draw() {
    for (width, height) in [(55, 12), (120, 40), (213, 52)] {
        let (_dir, mut app) = fixture(grouped());
        app.local.enabled = true;
        app.prefs.layout = DiffLayout::Split;
        render(&mut app, width, height);
        let parent = ActivityKey::Remote(ActivitySource::Review, 1);
        app.jump_activity(parent);
        let child_header = row_for(&app, child());
        let body = (child_header + 1..app.rows.len())
            .take_while(|&i| app.rows[i].band.is_none())
            .find(|&i| app.rows[i].text.starts_with("This comparison"))
            .unwrap();
        app.content_view.top = body;
        let (_, g) = render(&mut app, width, height);
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(parent)
        );
        assert!(
            app.rows[g.content_start]
                .text
                .starts_with("This comparison")
        );
        let top = app.content_view.top;
        let book = serde_json::to_value(&app.conversation.book).unwrap();
        assert!(
            mouse(
                &mut app,
                g,
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: g.content.x + 6,
                    row: g.content.y,
                    modifiers: KeyModifiers::NONE,
                }
            )
            .is_none()
        );
        // Deliberately no draw or other action between the body hit and U.
        assert!(
            app.key(KeyEvent::new(KeyCode::Char('U'), KeyModifiers::SHIFT))
                .is_none()
        );
        assert!(matches!(&app.conversation.dialog.as_ref().unwrap().action,
                Action::Resolve { thread_id } if thread_id == "DEMO_THREAD_2"));
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(child())
        );
        assert_eq!(app.content_view.top, top);
        assert!(app.current_anchor().is_none());
        assert_eq!(serde_json::to_value(&app.conversation.book).unwrap(), book);
    }
}

#[test]
fn local_keycaps_own_the_child_and_footer_contains_only_global_navigation() {
    for theme in ["github-light", "github-dark-default"] {
        let (_dir, mut app) = fixture(grouped());
        app.set_theme(theme).unwrap();
        render(&mut app, 120, 40);
        let start = row_for(&app, child());
        let cue = (start + 1..app.rows.len())
            .take_while(|&i| app.rows[i].band.is_none())
            .find(|&i| app.rows[i].text.contains("Reply"))
            .unwrap();
        let rich = app.rows[cue].rich.as_ref().unwrap();
        for label in [" R ", " U ", " e "] {
            let span = rich.spans.iter().find(|s| s.content == label).unwrap();
            assert!(span.style.add_modifier.contains(Modifier::BOLD));
            assert!(span.style.bg.is_some());
        }
        app.content_view.top = cue;
        let (t, g) = render(&mut app, 120, 40);
        let row = area_text(&t, Rect::new(g.content.x, g.content.y, g.content.width, 1));
        assert!(
            row.contains("Reply") && row.contains("Resolve") && row.contains("Source"),
            "{row}"
        );
        let footer = area_text(&t, Rect::new(0, 39, 120, 1));
        assert!(
            !footer.contains("Reply") && !footer.contains("Resolve") && !footer.contains("Comment")
        );
        let old_top = app.content_view.top;
        assert!(
            mouse(
                &mut app,
                g,
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: g.content.x + 6,
                    row: g.content.y,
                    modifiers: KeyModifiers::NONE
                }
            )
            .is_none()
        );
        assert_eq!(app.content_view.top, old_top);
        assert!(app.current_anchor().is_none());
        let (selected, g) = render(&mut app, 120, 40);
        let x = (g.content.x..g.content.right())
            .find(|&x| selected.backend().buffer()[(x, g.content.y)].symbol() == "R")
            .unwrap();
        let cap = &selected.backend().buffer()[(x, g.content.y)];
        assert!(cap.modifier.contains(Modifier::BOLD));
        assert_ne!(cap.bg, selected.backend().buffer()[(x + 4, g.content.y)].bg);
        key(&mut app, KeyCode::Char('R'));
        let id = app.conversation.editor.as_ref().unwrap().id;
        assert_eq!(
            app.conversation
                .book
                .as_ref()
                .unwrap()
                .drafts
                .iter()
                .find(|d| d.id == id)
                .unwrap()
                .target,
            ReplyTarget::Inline { root_id: 2 }
        );
        key(&mut app, KeyCode::Esc);
        key(&mut app, KeyCode::Char('U'));
        assert!(
            matches!(&app.conversation.dialog.as_ref().unwrap().action,Action::Resolve{thread_id} if thread_id=="DEMO_THREAD_2")
        );
        key(&mut app, KeyCode::Esc);
        key(&mut app, KeyCode::Char('e'));
        assert_eq!(app.current_anchor().unwrap().line(), 20);
        assert!(app.conversation.dialog.is_none());
    }
}

#[test]
fn late_parent_arrival_and_removal_preserve_independently_scrolled_child() {
    let pr = grouped();
    let mut entries = pr.discussion.clone();
    entries.remove(1);
    // Enough rows below the child prevent ordinary end clamping from obscuring identity.
    for id in 20..40 {
        let mut e = pr.discussion[0].clone();
        e.id = Some(id);
        entries.push(e);
    }
    let (_dir, mut app) = fixture(pr.clone());
    update(&mut app, entries.clone());
    render(&mut app, 55, 12);
    app.select_sidebar(0);
    let i = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity() == Some(child()))
        .unwrap();
    app.sidebar_view.top = sidebar::row_range(&app.sidebar_entries, i).start;
    let selected = app.sidebar_entries[app.sidebar_cursor].target.clone();
    for has_parent in [true, false] {
        let mut refreshed = entries.clone();
        if has_parent {
            refreshed.insert(1, pr.discussion[1].clone());
        }
        update(&mut app, refreshed);
        render(&mut app, 55, 12);
        let top = sidebar::entry_at_row(&app.sidebar_entries, app.sidebar_view.top).unwrap();
        assert_eq!(app.sidebar_entries[top].activity(), Some(child()));
        assert_eq!(app.sidebar_entries[app.sidebar_cursor].target, selected);
    }
}

#[test]
fn unavailable_resolution_has_no_enabled_key_and_old_context_cannot_grant_source() {
    let mut pr = grouped();
    let DiscussionKind::Inline(l) = &mut pr.discussion[2].kind else {
        panic!()
    };
    let t = l.thread.as_mut().unwrap();
    t.can_resolve = None;
    t.outdated = Some(true);
    let (_dir, mut app) = fixture(pr);
    render(&mut app, 55, 12);
    let start = row_for(&app, child());
    let rows = app.rows[start + 1..]
        .iter()
        .take_while(|r| r.band.is_none())
        .collect::<Vec<_>>();
    assert!(rows.iter().any(|r| r.text.contains("Reply")));
    let spans = rows
        .iter()
        .filter_map(|r| r.rich.as_ref())
        .flat_map(|l| l.spans.iter())
        .collect::<Vec<_>>();
    assert!(
        !spans
            .iter()
            .any(|s| s.content == " U " || s.content == " e ")
    );
    app.select_content(start + 1, None);
    key(&mut app, KeyCode::Char('U'));
    assert!(app.conversation.dialog.is_none());
    key(&mut app, KeyCode::Char('e'));
    assert!(app.current_anchor().is_none());
}

#[test]
fn local_store_guards_dim_action_keycaps_and_explain_why_without_reprojection() {
    for mode in 0..3 {
        let (_dir, mut app) = fixture(grouped());
        render(&mut app, 120, 40);
        let header = row_for(&app, child());
        let cue = (header + 1..app.rows.len())
            .find(|&i| app.rows[i].activity_role == crate::document::ActivityRow::Controls)
            .unwrap();
        app.select_content(cue, None);
        app.content_view.top = cue;
        let rows = app.rows.len();
        match mode {
            0 => app.unsaved = true,
            1 => {
                app.conversation.book = None;
                app.conversation.error = Some("corrupt".into());
            }
            _ => {
                let book = app.conversation.book.as_mut().unwrap();
                let op = book
                    .prepare(Action::Resolve {
                        thread_id: "DEMO_THREAD_2".into(),
                    })
                    .unwrap();
                book.intent(&op).unwrap();
            }
        }
        let (t, g) = render(&mut app, 120, 40);
        assert_eq!(app.rows.len(), rows);
        let text = area_text(&t, g.content);
        assert!(
            text.contains(match mode {
                0 => "save or export review",
                1 => "draft store unavailable",
                _ => "previous action uncertain",
            }),
            "{text}"
        );
        for label in ["R", "U"] {
            let x = (g.content.x..g.content.right())
                .find(|&x| t.backend().buffer()[(x, g.content.y)].symbol() == label)
                .unwrap();
            assert!(
                !t.backend().buffer()[(x, g.content.y)]
                    .modifier
                    .contains(Modifier::BOLD)
            );
        }
        let x = (g.content.x..g.content.right())
            .find(|&x| t.backend().buffer()[(x, g.content.y)].symbol() == "e")
            .unwrap();
        // The first lowercase e may be in Reply; use the actual rich key cell via its bold style.
        assert!((x..g.content.right()).any(|x| {
            let cell = &t.backend().buffer()[(x, g.content.y)];
            cell.symbol() == "e" && cell.modifier.contains(Modifier::BOLD)
        }));
        key(&mut app, KeyCode::Char('R'));
        assert!(app.conversation.editor.is_none());
        key(&mut app, KeyCode::Char('U'));
        assert!(app.conversation.dialog.is_none());
    }
}

#[test]
fn sidebar_divider_and_fresh_transient_top_do_not_retarget_to_unrelated_rows() {
    let mut pr = grouped();
    for id in 20..40 {
        let mut e = pr.discussion[0].clone();
        e.id = Some(id);
        pr.discussion.push(e);
    }
    let (_dir, mut app) = fixture(pr.clone());
    render(&mut app, 55, 12);
    app.select_sidebar(0);
    let section = app
        .sidebar_entries
        .iter()
        .position(|e| e.section() == Some(crate::document::Section::Discussion))
        .unwrap();
    let blank = sidebar::row_range(&app.sidebar_entries, section).start - 1;
    app.sidebar_view.top = blank;
    app.rebuild_sidebar();
    render(&mut app, 55, 12);
    assert_eq!(app.sidebar_view.top, blank);
    assert_eq!(
        app.sidebar_entries[sidebar::entry_at_row(&app.sidebar_entries, blank).unwrap()].target,
        sidebar::Target::Divider
    );
    let transient = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity() == Some(ActivityKey::Transient(6)))
        .unwrap();
    app.sidebar_view.top = sidebar::row_range(&app.sidebar_entries, transient).start;
    let mut entries = pr.discussion.clone();
    entries[6].body = "A wholly new unidentified item".into();
    update(&mut app, entries);
    render(&mut app, 55, 12);
    let top = sidebar::entry_at_row(&app.sidebar_entries, app.sidebar_view.top).unwrap();
    assert_eq!(
        app.sidebar_entries[top].section(),
        Some(crate::document::Section::Discussion)
    );
    let orphan = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity() == Some(ActivityKey::Remote(ActivitySource::Inline, 5)))
        .unwrap();
    app.sidebar_view.top = sidebar::row_range(&app.sidebar_entries, orphan).start;
    let mut entries = pr.discussion;
    entries.remove(5);
    update(&mut app, entries);
    render(&mut app, 55, 12);
    let top = sidebar::entry_at_row(&app.sidebar_entries, app.sidebar_view.top).unwrap();
    assert_eq!(
        app.sidebar_entries[top].section(),
        Some(crate::document::Section::Discussion)
    );
}
