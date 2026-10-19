use super::*;
use crate::{conversation::Target, demo, document::Band, domain::*, drafts::DraftStore};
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
    // This fixture tests a single inline card immediately followed by source.
    // Cross-review replies are covered by the composed thread-grouping tests.
    let mut pr = demo::pull_request();
    pr.discussion.truncate(4);
    app.receive(0, Ok(Response::Loaded(pr)));
    (dir, app)
}
fn draw_at(app: &mut App, w: u16, h: u16) -> (Terminal<TestBackend>, Geometry) {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let mut g = Geometry::default();
    t.draw(|f| g = draw(f, app)).unwrap();
    (t, g)
}
fn press(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn point(app: &mut App, g: Geometry, x: u16, y: u16, kind: MouseEventKind) {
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
fn child() -> ActivityKey {
    ActivityKey::Remote(ActivitySource::Inline, 2)
}
fn select(app: &mut App, band: Band) {
    let range = app.activity_range(band).unwrap();
    app.focus = Focus::Content;
    app.select_content(range.start + 1, None);
    app.content_view.top = range.start;
}
fn reply_target(app: &App) -> Target {
    let id = app.conversation.editor.as_ref().unwrap().id;
    app.conversation
        .book
        .as_ref()
        .unwrap()
        .drafts
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .target
        .clone()
}

#[test]
fn one_active_occurrence_advertises_actions_and_sidebar_selection_agrees() {
    let (_dir, mut app) = fixture();
    for owner in [Band::Activity(child()), Band::Thread(child())] {
        draw_at(&mut app, 160, 120);
        select(&mut app, owner);
        let (unhovered, g) = draw_at(&mut app, 160, 120);
        let replies = g
            .shortcuts
            .iter()
            .flatten()
            .filter(|h| h.owner.is_some() && h.key.code == KeyCode::Char('R'))
            .collect::<Vec<_>>();
        assert_eq!(replies.len(), 1);
        assert_eq!(
            text(&unhovered, g.content).matches("Reply").count(),
            1,
            "inactive comment occurrences must not paint duplicate action cues"
        );
        assert!(
            app.activity_range(owner)
                .unwrap()
                .contains(&replies[0].owner.unwrap())
        );
        let (cursor, top) = (app.cursor, app.content_view.top);
        point(
            &mut app,
            g,
            replies[0].area.x,
            replies[0].area.y,
            MouseEventKind::Moved,
        );
        assert_eq!((app.cursor, app.content_view.top), (cursor, top));
        let (hovered, g) = draw_at(&mut app, 160, 120);
        let reply = g
            .shortcuts
            .iter()
            .flatten()
            .find(|h| h.key.code == KeyCode::Char('R') && h.owner.is_some())
            .unwrap();
        assert_ne!(
            unhovered.backend().buffer()[(reply.area.x, reply.area.y)].bg,
            hovered.backend().buffer()[(reply.area.x, reply.area.y)].bg
        );
        point(
            &mut app,
            g,
            reply.area.x,
            reply.area.y,
            MouseEventKind::Down(MouseButton::Left),
        );
        assert_eq!(reply_target(&app), Target::Inline { root_id: 2 });
        press(&mut app, KeyCode::Esc);
    }
    let index = app
        .sidebar_entries
        .iter()
        .position(|e| e.activity() == Some(child()))
        .unwrap();
    app.focus = Focus::Files;
    app.select_sidebar(index);
    let (_, g) = draw_at(&mut app, 160, 120);
    let hit = g
        .shortcuts
        .iter()
        .flatten()
        .find(|h| h.key.code == KeyCode::Char('R') && h.owner.is_some())
        .unwrap();
    assert!(
        app.activity_range(Band::Activity(child()))
            .unwrap()
            .contains(&hit.owner.unwrap())
    );
}

#[test]
fn replies_insert_after_the_exact_card_before_following_source_or_sibling() {
    for layout in ['1', '2'] {
        for owner in [Band::Activity(child()), Band::Thread(child())] {
            for width in [55, 150] {
                let (_dir, mut app) = fixture();
                press(&mut app, KeyCode::Char(layout));
                draw_at(&mut app, width, 30);
                select(&mut app, owner);
                let range = app.activity_range(owner).unwrap();
                if matches!(owner, Band::Thread(_)) {
                    assert!(
                        app.rows[range.end].file.is_some(),
                        "fixture must put source after card"
                    );
                }
                press(&mut app, KeyCode::Char('R'));
                app.paste("LOCAL_REPLY_BODY");
                let (t, g) = draw_at(&mut app, width, 30);
                assert_eq!(app.reply_position().unwrap().0, range.end - 1);
                assert_eq!(
                    g.conversation.y,
                    g.content.y + (range.end - g.content_start) as u16
                );
                assert!(text(&t, g.conversation).contains("LOCAL_REPLY_BODY"));
                assert_eq!(reply_target(&app), Target::Inline { root_id: 2 });
                assert!(app.current_anchor().is_none());
                if owner == Band::Thread(child()) && layout == '2' && width == 150 {
                    assert_eq!(g.conversation.x, right_pane(g.content).x);
                } else {
                    assert_eq!(g.conversation.x, g.content.x);
                }
                if g.conversation.bottom() < g.content.bottom() {
                    let after = text(
                        &t,
                        Rect::new(g.content.x, g.conversation.bottom(), g.content.width, 1),
                    );
                    if owner == Band::Thread(child()) {
                        assert!(after.contains("21+"), "{after}");
                        if width == 150 {
                            assert!(after.contains("return"), "{after}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn reply_reflow_and_removed_owner_preserve_exact_saved_target() {
    let (_dir, mut app) = fixture();
    draw_at(&mut app, 150, 32);
    select(&mut app, Band::Thread(child()));
    press(&mut app, KeyCode::Char('R'));
    app.paste("preserve this reply");
    let before = serde_json::to_value(&app.conversation.book).unwrap();
    let pr = app.pr.as_ref().unwrap();
    let update = crate::github::DiscussionUpdate {
        number: 42,
        head_sha: pr.summary.head_sha.clone(),
        base_sha: pr.base_sha.clone(),
        entries: pr
            .discussion
            .iter()
            .filter(|e| e.key(0) != child())
            .cloned()
            .collect(),
        warnings: vec![],
    };
    app.receive(0, Ok(Response::Discussion(update)));
    let (t, g) = draw_at(&mut app, 55, 12);
    assert!(app.reply_position().unwrap().2);
    assert!(text(&t, g.conversation).contains("DETACHED"));
    assert_eq!(
        serde_json::to_value(&app.conversation.book).unwrap(),
        before
    );
    assert_eq!(reply_target(&app), Target::Inline { root_id: 2 });
    press(&mut app, KeyCode::Esc);
    assert!(app.conversation.editor.is_none());
}

#[test]
fn new_pr_comment_uses_pr_slot_and_saved_replies_reopen_their_owner() {
    let (_dir, mut app) = fixture();
    draw_at(&mut app, 120, 40);
    select(&mut app, Band::Thread(child()));
    press(&mut app, KeyCode::Char('R'));
    app.paste("saved inline");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('T'));
    assert_eq!(reply_target(&app), Target::Pr);
    app.paste("separate PR comment");
    let (_, g) = draw_at(&mut app, 120, 40);
    assert_eq!(g.conversation.x, g.content.x);
    assert!(app.current_anchor().is_none());
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('I'));
    app.conversation.selected = 0;
    press(&mut app, KeyCode::Enter);
    assert_eq!(reply_target(&app), Target::Inline { root_id: 2 });
    draw_at(&mut app, 120, 40);
    press(&mut app, KeyCode::Esc);
    assert!(
        app.activity_range(Band::Activity(child()))
            .unwrap()
            .contains(&app.cursor)
    );
    assert_eq!(app.conversation.book.as_ref().unwrap().drafts.len(), 2);
}

#[test]
fn finish_review_has_one_text_owner_and_mouse_radio_preview_controls_at_minimum_size() {
    for (w, h) in [(55, 12), (120, 40)] {
        let (_dir, mut app) = fixture();
        draw_at(&mut app, w, h);
        press(&mut app, KeyCode::Char('r'));
        let (_, g) = draw_at(&mut app, w, h);
        assert!(g.review_choices.iter().all(|r| r.height == 1));
        assert!(
            g.review_submit.is_empty(),
            "empty Comment must be visibly disabled"
        );
        for c in "acryq".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.draft.as_ref().unwrap().review_body, "acryq\n");
        assert_eq!(
            app.editor.as_ref().unwrap().decision,
            ReviewDecision::Comment
        );
        assert!(!app.quit && app.review_dialog.is_none());
        let (_, g) = draw_at(&mut app, w, h);
        let approve = g.review_choices[1];
        point(
            &mut app,
            g,
            approve.x,
            approve.y,
            MouseEventKind::Down(MouseButton::Left),
        );
        assert_eq!(
            app.editor.as_ref().unwrap().decision,
            ReviewDecision::Approve
        );
        let (_, g) = draw_at(&mut app, w, h);
        let submit = g.review_submit;
        assert!(!submit.is_empty());
        point(
            &mut app,
            g,
            submit.x,
            submit.y,
            MouseEventKind::Down(MouseButton::Left),
        );
        assert!(app.editor.is_none() && app.review_dialog.is_some());
        assert!(matches!(
            app.draft.as_ref().unwrap().submission,
            SubmissionState::Idle
        ));
        assert!(app.status.contains("not sent"));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.draft.as_ref().unwrap().review_body, "acryq\n");
    }
}

#[test]
fn diff_hover_is_inert_and_plus_click_uses_the_exact_side_anchor() {
    for theme in ["github-light", "github-dark-default"] {
        for side in [Side::Left, Side::Right] {
            let (_dir, mut app) = fixture();
            app.set_theme(theme).unwrap();
            press(&mut app, KeyCode::Char('2'));
            draw_at(&mut app, 150, 30);
            let row = app
                .rows
                .iter()
                .position(|r| r.selected_anchor(DiffLayout::Split, side).is_some())
                .unwrap();
            app.content_view.top = row;
            let (_, g) = draw_at(&mut app, 150, 30);
            let expected = app.rows[row]
                .selected_anchor(DiffLayout::Split, side)
                .unwrap()
                .clone();
            let x = if side == Side::Left {
                g.content.x + 8
            } else {
                right_pane(g.content).x + 8
            };
            let before = (
                app.cursor,
                app.side,
                app.content_view.top,
                serde_json::to_value(&app.draft).unwrap(),
            );
            point(&mut app, g, x, g.content.y, MouseEventKind::Moved);
            let (t, g) = draw_at(&mut app, 150, 30);
            assert_eq!(
                (
                    app.cursor,
                    app.side,
                    app.content_view.top,
                    serde_json::to_value(&app.draft).unwrap()
                ),
                before
            );
            let (plus, index, actual_side) = g.add_comment.unwrap();
            assert_eq!((index, actual_side), (row, side));
            assert_eq!(text(&t, plus), "[+]");
            point(
                &mut app,
                g,
                plus.x,
                plus.y,
                MouseEventKind::Down(MouseButton::Left),
            );
            assert_eq!(
                app.editor.as_ref().unwrap().anchor.as_ref(),
                Some(&expected)
            );
            assert_eq!(app.draft.as_ref().unwrap().comments.len(), 1);
            let (_, g) = draw_at(&mut app, 150, 30);
            assert!(g.add_comment.is_none(), "composer owns input");
        }
    }
}

#[test]
fn painted_keycap_hits_match_horizontal_window_and_background_never_edits_composition() {
    for owner in [Band::Activity(child()), Band::Thread(child())] {
        for horizontal in [0, 1, 5, 15] {
            let (_dir, mut app) = fixture();
            press(&mut app, KeyCode::Char('2'));
            draw_at(&mut app, 150, 40);
            select(&mut app, owner);
            app.horizontal = horizontal;
            let (t, g) = draw_at(&mut app, 150, 40);
            for hit in g.shortcuts.iter().flatten().filter(|h| h.owner.is_some()) {
                let KeyCode::Char(c) = hit.key.code else {
                    continue;
                };
                assert_eq!(text(&t, hit.area).trim(), c.to_string());
                assert!(!text(&t, hit.area).contains(['‹', '›']));
            }
            // The old background rectangle must not become text input, even
            // if composition opens between that paint and the mouse event.
            let background = g
                .shortcuts
                .iter()
                .flatten()
                .find(|h| h.key.code == KeyCode::Char('/'))
                .copied();
            press(&mut app, KeyCode::Char('R'));
            app.paste("unchanged");
            if let Some(hit) = background {
                point(
                    &mut app,
                    g,
                    hit.area.x,
                    hit.area.y,
                    MouseEventKind::Down(MouseButton::Left),
                );
            }
            let (t, g) = draw_at(&mut app, 150, 40);
            assert!(
                !g.shortcuts
                    .iter()
                    .flatten()
                    .any(|h| h.key.code == KeyCode::Char('/'))
            );
            assert_eq!(
                app.conversation
                    .editor
                    .as_ref()
                    .unwrap()
                    .text
                    .lines()
                    .join("\n"),
                "unchanged"
            );
            let escape = g
                .shortcuts
                .iter()
                .flatten()
                .find(|h| {
                    h.key.code == KeyCode::Esc
                        && g.conversation.contains((h.area.x, h.area.y).into())
                })
                .unwrap();
            assert!(text(&t, escape.area).contains("Esc"));
            point(
                &mut app,
                g,
                escape.area.x,
                escape.area.y,
                MouseEventKind::Down(MouseButton::Left),
            );
            assert!(app.conversation.editor.is_none());
        }
    }
}

#[test]
fn sidebar_review_preview_keeps_real_message_and_bodyless_placeholder() {
    let (_dir, mut app) = fixture();
    draw_at(&mut app, 120, 40);
    let review = app
        .sidebar_entries
        .iter()
        .find(|e| e.activity() == Some(ActivityKey::Remote(ActivitySource::Review, 1)))
        .unwrap();
    assert!(review.lines().iter().any(|s| s.contains("regression")));
    let empty = app
        .sidebar_entries
        .iter()
        .find(|e| e.activity() == Some(ActivityKey::Remote(ActivitySource::Review, 3)))
        .unwrap();
    assert!(empty.lines().iter().any(|s| s.contains("(No message)")));
}

#[test]
fn hover_changes_actual_control_cells_without_activation_and_menu_borders_are_inert() {
    for theme in ["github-light", "github-dark-default"] {
        for surface in 0..4 {
            let (_dir, mut app) = fixture();
            app.set_theme(theme).unwrap();
            match surface {
                1 => {
                    app.menu = Some(crate::menu::Menu {
                        category: 3,
                        item: 0,
                    })
                }
                2 => press(&mut app, KeyCode::Char('?')),
                3 => {
                    press(&mut app, KeyCode::Char('r'));
                    app.paste("review body");
                }
                _ => {}
            }
            let (plain, g) = draw_at(&mut app, 120, 40);
            let area = match surface {
                0 => g.menus[1],
                1 => Rect::new(
                    g.menu_popup.x + 1,
                    g.menu_popup.y + 2,
                    g.menu_popup.width - 2,
                    1,
                ),
                2 => g.help_tabs[1],
                _ => g.review_submit,
            };
            assert!(!area.is_empty());
            let state = (
                app.cursor,
                app.side,
                serde_json::to_value(&app.draft).unwrap(),
                app.help_page,
            );
            point(&mut app, g, area.x, area.y, MouseEventKind::Moved);
            let (hover, g) = draw_at(&mut app, 120, 40);
            assert_ne!(
                plain.backend().buffer()[(area.x, area.y)].bg,
                hover.backend().buffer()[(area.x, area.y)].bg,
                "surface {surface} must visibly react to hover"
            );
            assert_eq!(
                (
                    app.cursor,
                    app.side,
                    serde_json::to_value(&app.draft).unwrap(),
                    app.help_page
                ),
                state
            );
            if surface == 1 {
                for x in [g.menu_popup.x, g.menu_popup.right() - 1] {
                    point(
                        &mut app,
                        g,
                        x,
                        area.y,
                        MouseEventKind::Down(MouseButton::Left),
                    );
                    assert!(app.editor.is_none() && app.review_dialog.is_none());
                    app.menu = Some(crate::menu::Menu {
                        category: 3,
                        item: 0,
                    });
                }
            }
        }
    }
}

#[test]
fn source_plus_is_available_in_unified_narrow_and_scrolled_layouts() {
    for width in [55, 150] {
        for horizontal in [0, 7] {
            let (_dir, mut app) = fixture();
            press(&mut app, KeyCode::Char('1'));
            draw_at(&mut app, width, 30);
            let row = app
                .rows
                .iter()
                .position(|r| {
                    r.selected_anchor(DiffLayout::Unified, Side::Right)
                        .is_some()
                })
                .unwrap();
            app.content_view.top = row;
            app.horizontal = horizontal;
            let (_, g) = draw_at(&mut app, width, 30);
            let expected = app.rows[row]
                .selected_anchor(DiffLayout::Unified, Side::Right)
                .unwrap()
                .clone();
            point(
                &mut app,
                g,
                g.content.x + 2,
                g.content.y,
                MouseEventKind::Moved,
            );
            let (_, g) = draw_at(&mut app, width, 30);
            let (plus, index, _) = g.add_comment.unwrap();
            assert_eq!(index, row);
            assert_eq!(plus.right(), g.content.right());
            point(
                &mut app,
                g,
                plus.x,
                plus.y,
                MouseEventKind::Down(MouseButton::Left),
            );
            assert_eq!(
                app.editor.as_ref().unwrap().anchor.as_ref(),
                Some(&expected)
            );
        }
    }
}

#[test]
fn blank_split_halves_seam_non_source_and_uncertain_state_never_offer_comment_creation() {
    for case in 0..7 {
        let (_dir, mut app) = fixture();
        if case == 1 {
            let file = &mut app.pr.as_mut().unwrap().files[0];
            let patch = "@@ -1,3 +1,0 @@\n-deleted one\n-deleted two\n-deleted three\n";
            file.patch = Some(patch.into());
            file.lines = parse_patch(patch).unwrap();
        }
        press(&mut app, KeyCode::Char('2'));
        draw_at(&mut app, 150, 30);
        let (row, side) = match case {
            0 | 1 => {
                let side = if case == 0 { Side::Left } else { Side::Right };
                (
                    app.rows
                        .iter()
                        .position(|r| {
                            r.file.is_some()
                                && r.selected_anchor(DiffLayout::Split, side).is_none()
                                && r.selected_anchor(
                                    DiffLayout::Split,
                                    if side == Side::Left {
                                        Side::Right
                                    } else {
                                        Side::Left
                                    },
                                )
                                .is_some()
                        })
                        .unwrap(),
                    side,
                )
            }
            3 => (
                app.activity_range(Band::Thread(child())).unwrap().start,
                Side::Right,
            ),
            _ => (
                app.rows
                    .iter()
                    .position(|r| r.selected_anchor(DiffLayout::Split, Side::Right).is_some())
                    .unwrap(),
                Side::Right,
            ),
        };
        if case == 4 {
            app.draft.as_mut().unwrap().submission = crate::drafts::SubmissionState::Uncertain {
                payload: serde_json::json!({}),
                message: "unconfirmed prior send".into(),
            };
        }
        if case == 5 {
            app.diff_pending = true;
        }
        if case == 6 {
            // The local projection can retain source that the API's exact
            // reviewable-line set does not authorize for publication.
            for file in &mut app.pr.as_mut().unwrap().files {
                file.review_lines = Some(vec![]);
            }
        }
        app.content_view.top = row;
        let (_, g) = draw_at(&mut app, 150, 30);
        let seam = g.content.x + g.content.width.saturating_sub(1) / 2;
        let x = if case == 2 {
            seam
        } else if side == Side::Left {
            g.content.x + 3
        } else {
            seam + 4
        };
        let before = serde_json::to_value(&app.draft).unwrap();
        point(&mut app, g, x, g.content.y, MouseEventKind::Moved);
        let (_, g) = draw_at(&mut app, 150, 30);
        assert!(g.add_comment.is_none(), "negative case {case}");
        point(
            &mut app,
            g,
            x,
            g.content.y,
            MouseEventKind::Down(MouseButton::Left),
        );
        assert!(app.editor.is_none());
        assert_eq!(serde_json::to_value(&app.draft).unwrap(), before);
    }
}

#[test]
fn inserted_reply_reports_real_save_conflict_without_losing_text_or_publishing() {
    let (dir, mut first) = fixture();
    let mut second = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    second.receive(0, Ok(Response::Loaded(demo::pull_request())));
    press(&mut first, KeyCode::Char('T'));
    first.paste("saved winner");
    press(&mut first, KeyCode::Esc);
    press(&mut second, KeyCode::Char('T'));
    second.paste("retained conflicting text");
    assert!(second.conversation.unsaved);
    let (t, g) = draw_at(&mut second, 120, 40);
    let editor = text(&t, g.conversation);
    assert!(
        editor.contains("UNSAVED") && editor.contains("retained conflicting text"),
        "{editor}"
    );
    assert!(!editor.contains("saved locally"));
    assert!(second.conversation.dialog.is_none());
    assert!(
        second
            .key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .is_none()
    );
}
