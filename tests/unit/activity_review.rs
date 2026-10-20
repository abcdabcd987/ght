use super::*;
use crate::{
    demo,
    domain::*,
    drafts::DraftStore,
    github::{Api, DiscussionUpdate, GitHub},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};

struct ActivityApi {
    partial: bool,
}
impl Api for ActivityApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> anyhow::Result<Value> {
        if endpoint == "graphql" {
            anyhow::ensure!(
                payload
                    .as_ref()
                    .and_then(|p| p["query"].as_str())
                    .is_some_and(|q| q.starts_with("query")),
                "read-only query required"
            );
            let pr = demo::pull_request();
            return Ok(
                json!({"data":{"repository":{"nameWithOwner":"example/demo","pullRequest":{
                    "number":42,"headRefOid":pr.summary.head_sha,"baseRefOid":pr.base_sha,
                    "reviewThreads":{"totalCount":1,"pageInfo":{"hasNextPage":false},"nodes":[{
                        "id":"thread7","path":"src/cache.rs","line":null,"diffSide":"RIGHT","isOutdated":true,
                        "isResolved":false,"viewerCanResolve":false,
                        "comments":{"totalCount":2,"pageInfo":{"hasNextPage":true},"nodes":[{"fullDatabaseId":"7","replyTo":null}]}
                    }]}
                }}}}),
            );
        }
        anyhow::ensure!(payload.is_none(), "activity is read-only");
        if endpoint.ends_with("/pulls/42") {
            let pr = demo::pull_request();
            return Ok(json!({"head":{"sha":pr.summary.head_sha},"base":{"sha":pr.base_sha}}));
        }
        if endpoint.contains("/issues/") {
            return Ok(json!([
                {"id":7,"user":{"login":"conversation"},"created_at":"2026-10-15T09:00:00+01:00","body":"**Keep**\r\nraw body"},
                {"id":0,"user":null,"created_at":"not a date","body":"undated"}
            ]));
        }
        if endpoint.contains("/reviews?") {
            if self.partial {
                anyhow::bail!("review feed unavailable");
            }
            return Ok(json!([
                {"id":14,"state":"FUTURE_STATE","submitted_at":"invalid","body":"unknown state"},
                {"id":7,"user":{"login":"approved"},"state":"APPROVED","submitted_at":"2026-10-15T08:10:00Z","body":""},
                {"id":8,"state":"CHANGES_REQUESTED","submitted_at":"2026-10-15T08:40:00Z","body":"fix"},
                {"id":9,"state":"COMMENTED","submitted_at":"2026-10-15T08:40:00Z","body":"note"},
                {"id":11,"state":"DISMISSED","submitted_at":"2026-10-15T08:45:00Z","body":""},
                {"id":13,"state":"PENDING","submitted_at":null,"body":""}
            ]));
        }
        anyhow::ensure!(endpoint.contains("/comments?"), "unexpected endpoint");
        Ok(json!([
            {"id":7,"pull_request_review_id":7,"user":{"login":"inline"},"created_at":"2026-10-15T08:20:00Z","path":"src/cache.rs","line":null,"original_line":9,"side":"RIGHT","body":"**inline**","diff_hunk":"@@ -9 +9 @@\n-before\n+after\n"},
            {"id":8,"created_at":"2026-10-15T08:21:00Z","path":"","line":0,"original_line":999999999999u64,"side":"FUTURE_SIDE","in_reply_to_id":7,"body":"reply","diff_hunk":{"unexpected":true}},
            {"id":null,"created_at":null,"in_reply_to_id":0,"body":"missing metadata"}
        ]))
    }
}
fn update(partial: bool) -> DiscussionUpdate {
    let pr = demo::pull_request();
    GitHub::with_api("example/demo".parse().unwrap(), ActivityApi { partial }).load_discussion(
        42,
        pr.summary.head_sha,
        pr.base_sha,
    )
}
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
fn key(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn press(app: &mut App, c: char) {
    key(app, KeyCode::Char(c));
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
fn click(app: &mut App, g: Geometry, x: u16, y: u16, kind: MouseEventKind) {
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

#[test]
fn available_feeds_preserve_typed_metadata_raw_bodies_and_utc_order() {
    let update = update(false);
    assert!(update.warnings.is_empty());
    let entries = update.entries;
    assert_eq!(entries[0].author, "conversation");
    assert_eq!(entries[0].body, "**Keep**\r\nraw body");
    assert_eq!(
        entries[0].posted_at.unwrap().to_rfc3339(),
        "2026-10-15T08:00:00+00:00"
    );
    assert!(matches!(
        entries[1].kind,
        DiscussionKind::Review(PublishedReviewState::Approved)
    ));
    assert!(entries[1].body.is_empty());
    assert_eq!(entries.iter().filter(|e| e.id == Some(7)).count(), 3);
    assert!(entries.windows(2).all(|w| {
        (
            w[0].posted_at.is_none(),
            w[0].posted_at,
            w[0].kind.source(),
            w[0].id,
        ) <= (
            w[1].posted_at.is_none(),
            w[1].posted_at,
            w[1].kind.source(),
            w[1].id,
        )
    }));
    let DiscussionKind::Inline(location) = &entries[2].kind else {
        panic!()
    };
    assert_eq!(entries[2].body, "**inline**");
    assert_eq!(location.line, None);
    assert_eq!(location.review_id, Some(7));
    assert_eq!(location.original_line, Some(9));
    assert_eq!(
        location.diff_hunk.as_deref(),
        Some("@@ -9 +9 @@\n-before\n+after\n")
    );
    let DiscussionKind::Inline(reply) = &entries[3].kind else {
        panic!()
    };
    assert_eq!(reply.line, None);
    assert_eq!(reply.original_line, None);
    assert_eq!(reply.side, None);
    assert_eq!(reply.path, None);
    assert_eq!(reply.in_reply_to, Some(7));
    assert_eq!(reply.diff_hunk, None);
    assert!(entries.iter().any(|e| matches!(
        e.kind,
        DiscussionKind::Review(PublishedReviewState::Unknown)
    ) && e.posted_at.is_none()));
    assert!(entries.iter().all(|e| e.id != Some(0)));
    assert!(
        entries
            .iter()
            .any(|e| e.id.is_none() && e.body == "missing metadata")
    );
}

#[test]
fn activity_cards_are_separated_colored_and_never_source_targets() {
    for name in ["github-light", "github-dark-default"] {
        let (_dir, mut app) = fixture();
        app.set_theme(name).unwrap();
        app.receive(0, Ok(Response::Discussion(update(false))));
        assert_eq!(
            app.pr.as_ref().unwrap().discussion_state,
            DiscussionState::Complete
        );
        let mut t = Terminal::new(TestBackend::new(145, 38)).unwrap();
        render(&mut t, &mut app);
        let bands: Vec<_> = app
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                matches!(r.band, Some(crate::document::Band::Activity(..))).then_some(i)
            })
            .collect();
        assert_eq!(bands.len(), app.pr.as_ref().unwrap().discussion.len());
        for index in bands {
            app.select_content(index, None);
            app.content_view.top = index;
            app.focus = Focus::Content;
            let g = render(&mut t, &mut app);
            let row = &app.rows[index];
            assert!(
                row.anchor.is_none()
                    && row.left.is_none()
                    && row.right.is_none()
                    && row.file.is_none()
            );
            assert!(app.current_anchor().is_none());
            let painted = text(&t, Rect::new(g.content.x, g.content.y, g.content.width, 1));
            assert!(
                painted.contains(if row.review_rail == crate::document::ReviewRail::Body {
                    "│"
                } else {
                    "─"
                })
            );
            if row.text.starts_with("APPROVED") {
                let cell = &t.backend().buffer()[(g.content.x + 2, g.content.y)];
                assert_eq!(cell.fg, rgb(app.theme().added));
                assert!(cell.modifier.contains(Modifier::BOLD));
                let event = app
                    .pr
                    .as_ref()
                    .unwrap()
                    .discussion
                    .iter()
                    .find(|e| e.key(0) == ActivityKey::Remote(ActivitySource::Review, 7))
                    .unwrap();
                assert!(painted.contains(&crate::activity::metadata(event)));
            }
            if row.text.starts_with("CHANGES REQUESTED") {
                assert_eq!(
                    t.backend().buffer()[(g.content.x + 2, g.content.y)].fg,
                    rgb(app.theme().removed)
                );
            }
            press(&mut app, 'c');
            assert!(app.editor.is_none());
        }
        app.receive(0, Ok(Response::Discussion(update(true))));
        assert_eq!(
            app.pr.as_ref().unwrap().discussion_state,
            DiscussionState::Partial
        );
        press(&mut app, 'P');
        let g = render(&mut t, &mut app);
        assert!(text(&t, g.content).contains("PARTIAL activity"));
        assert!(text(&t, g.content).contains("review feed unavailable"));
    }
}

#[test]
fn activity_identity_survives_inserted_events_edited_headers_and_reflow() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(140, 30)).unwrap();
    app.receive(0, Ok(Response::Discussion(update(false))));
    render(&mut t, &mut app);
    let band = Some(crate::document::Band::Activity(ActivityKey::Remote(
        ActivitySource::Review,
        7,
    )));
    let index = app.rows.iter().position(|r| r.band == band).unwrap();
    app.select_content(index, None);
    app.content_view.top = index;
    let mut next = update(false);
    next.entries
        .iter_mut()
        .find(|e| e.id == Some(7) && e.kind.source() == ActivitySource::Review)
        .unwrap()
        .author = "edited author".into();
    next.entries.insert(
        0,
        DiscussionEntry {
            id: Some(99),
            body: "Earlier activity\n".repeat(20),
            ..Default::default()
        },
    );
    app.receive(0, Ok(Response::Discussion(next)));
    assert_eq!(app.rows[app.cursor].band, band);
    assert_eq!(app.rows[app.content_view.top].band, band);
    app.set_sidebar_width(55);
    render(&mut t, &mut app);
    assert_eq!(app.rows[app.cursor].band, band);
    assert!(app.current_anchor().is_none());
}

#[test]
fn compact_help_pages_scroll_and_own_keys_mouse_and_paste() {
    for (w, h) in [(200, 60), (80, 24), (55, 12)] {
        let (_dir, mut app) = fixture();
        app.local.enabled = true;
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        render(&mut t, &mut app);
        let anchor = app.current_anchor().cloned();
        let cursor = app.cursor;
        let drafts = serde_json::to_value(&app.draft).unwrap();
        press(&mut app, '?');
        let g = render(&mut t, &mut app);
        assert!(g.help.width <= 78 && g.help.height <= 23);
        assert!(g.help.bottom() < h - 3);
        if w == 200 {
            assert!(g.help.width < w / 2);
        }
        for (page, first, last) in [
            (0, "Select logical text", "quit."),
            (1, "Unified / split diff.", "command menus."),
            (2, "Finish your review:", "retry."),
            (3, "Expand context", "pauses."),
        ] {
            press(&mut app, char::from(b'1' + page));
            render(&mut t, &mut app);
            assert!(text(&t, g.help).contains(first));
            key(&mut app, KeyCode::End);
            render(&mut t, &mut app);
            assert!(
                text(&t, g.help).contains(last),
                "{w}×{h} page {page} missing {last:?}: {}",
                text(&t, g.help)
            );
            key(&mut app, KeyCode::Home);
        }
        for c in ['s', 'A', 'y', 'r', 'D', 'c', 'p'] {
            press(&mut app, c);
        }
        app.paste("must not become a review");
        click(&mut app, g, 0, 4, MouseEventKind::Down(MouseButton::Left));
        assert!(app.help && app.editor.is_none() && app.review_dialog.is_none());
        assert_eq!(app.current_anchor(), anchor.as_ref());
        assert_eq!(app.cursor, cursor);
        assert_eq!(serde_json::to_value(&app.draft).unwrap(), drafts);
        click(
            &mut app,
            g,
            g.help.x + 2,
            g.help.y + 2,
            MouseEventKind::ScrollDown,
        );
        assert!(app.help_scroll > 0);
        render(&mut t, &mut app);
        key(&mut app, KeyCode::Esc);
        assert!(!app.help && !app.quit);
    }
}

#[test]
fn raised_popups_preserve_footer_and_failed_overall_composition() {
    for name in ["github-light", "github-dark-default"] {
        let (dir, mut app) = fixture();
        app.set_theme(name).unwrap();
        app.local.enabled = true;
        let mut t = Terminal::new(TestBackend::new(150, 40)).unwrap();
        let before = render(&mut t, &mut app);
        let background = t.backend().buffer()[(before.content.x, before.content.y)].clone();
        press(&mut app, 'r');
        app.paste("Keep this exact text 世界\n".repeat(15).as_str());
        let g = render(&mut t, &mut app);
        assert!(g.editor.width <= 88 && g.editor.height <= 22);
        assert_ne!(
            t.backend().buffer()[(before.content.x, before.content.y)].fg,
            background.fg
        );
        let root = std::path::PathBuf::from(app.state_path());
        std::fs::rename(&root, dir.path().join("parked")).unwrap();
        std::fs::write(&root, "blocked store").unwrap();
        app.paste("retained after failure");
        key(&mut app, KeyCode::Esc);
        assert!(app.editor.is_some() && app.unsaved);
        t.backend_mut().resize(55, 12);
        let g = render(&mut t, &mut app);
        assert!(g.editor.height >= 1 && g.review_composer.bottom() < 9);
        assert!(g.review_choices.iter().all(|r| r.height == 1));
        let footer = text(&t, Rect::new(0, 9, 54, 3));
        assert!(footer.contains(&app.status.chars().take(12).collect::<String>()));
        assert!(footer.contains("UNSAVED"));
        assert!(
            app.editor
                .as_ref()
                .unwrap()
                .text
                .lines()
                .join("\n")
                .contains("retained after failure")
        );
    }
}

#[test]
fn staged_overview_has_no_source_hits_and_preview_uses_checked_payload() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(160, 40)).unwrap();
    render(&mut t, &mut app);
    press(&mut app, 'd');
    for (body, staged) in [
        ("Included inline body", true),
        ("Excluded inline body", false),
    ] {
        press(&mut app, 'c');
        app.paste(body);
        if staged {
            app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        } else {
            key(&mut app, KeyCode::Esc);
        }
        app.move_by(1);
    }
    press(&mut app, 'r');
    app.paste("Literal **review** body");
    key(&mut app, KeyCode::Esc);
    let anchor = app.current_anchor().cloned();
    let cursor = app.cursor;
    let top = app.content_view.top;
    press(&mut app, 'D');
    let g = render(&mut t, &mut app);
    assert!(g.draft_overview);
    assert!(text(&t, g.content).contains("1 staged · 1 unstaged"));
    assert!(text(&t, g.content).contains("always included"));
    click(
        &mut app,
        g,
        g.content.x + 4,
        g.content.y + 6,
        MouseEventKind::Down(MouseButton::Left),
    );
    click(
        &mut app,
        g,
        g.content.x + 4,
        g.content.y + 6,
        MouseEventKind::ScrollDown,
    );
    key(&mut app, KeyCode::PageDown);
    assert_eq!((app.cursor, app.content_view.top), (cursor, top));
    assert_eq!(app.current_anchor(), anchor.as_ref());
    assert_eq!(app.focus, Focus::Drafts);
    key(&mut app, KeyCode::Down);
    let g = render(&mut t, &mut app);
    assert!(text(&t, g.content).contains("Included inline body"));
    let selected_id = app.draft.as_ref().unwrap().comments[0].id;
    press(&mut app, ' ');
    press(&mut app, ' ');
    assert_eq!(
        app.draft.as_ref().unwrap().comments[app.selected_draft - 1].id,
        selected_id
    );
    press(&mut app, 's');
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert_eq!(app.review_dialog.as_ref().unwrap().excluded, 1);
    app.draft.as_mut().unwrap().review_body = "NOT IN FROZEN PREVIEW".into();
    let g = render(&mut t, &mut app);
    let view = text(&t, g.review_preview);
    assert!(view.contains("Literal **review** body"));
    assert!(view.contains("Included inline body"));
    assert!(!view.contains("Excluded inline body") && !view.contains("NOT IN FROZEN PREVIEW"));
    assert!(view.contains("Excluded: 1 unstaged"));
    assert!(view.contains("Base base") && view.contains("Head 012345"));
    assert!(!view.contains("y publish"));
    press(&mut app, 'y');
    assert!(app.review_dialog.is_some() && !app.busy);
    key(&mut app, KeyCode::Esc);
    press(&mut app, 'r');
    app.paste(&format!(
        "\n{}FINAL_MESSAGE_TAIL 世界",
        "Long literal **message** with Unicode 世界 and wrapping.\n".repeat(20)
    ));
    key(&mut app, KeyCode::Esc);
    press(&mut app, 's');
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    app.local.enabled = true;
    t.backend_mut().resize(55, 12);
    let mut tail_seen = false;
    for _ in 0..200 {
        let g = render(&mut t, &mut app);
        tail_seen |= text(&t, g.review_preview).contains("FINAL_MESSAGE_TAIL");
        assert!(g.review_preview.bottom() < 9);
        key(&mut app, KeyCode::Down);
    }
    assert!(tail_seen, "long literal payload tail must be reachable");
    let g = render(&mut t, &mut app);
    let scroll = app.review_dialog.as_ref().unwrap().scroll;
    let resized_position = (app.cursor, app.content_view.top);
    click(&mut app, g, 0, 4, MouseEventKind::Down(MouseButton::Left));
    assert_eq!(app.review_dialog.as_ref().unwrap().scroll, scroll);
    assert_eq!((app.cursor, app.content_view.top), resized_position);
    assert_eq!(app.current_anchor(), anchor.as_ref());
}

#[test]
fn empty_approval_and_uncertain_or_old_drafts_remain_distinct() {
    let (_dir, mut app) = fixture();
    let mut t = Terminal::new(TestBackend::new(120, 34)).unwrap();
    press(&mut app, 'A');
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let g = render(&mut t, &mut app);
    assert!(text(&t, g.review_preview).contains("APPROVE"));
    assert!(text(&t, g.review_preview).contains("(empty message)"));
    key(&mut app, KeyCode::Esc);
    app.draft.as_mut().unwrap().base_sha = "old-base".into();
    press(&mut app, 'D');
    let g = render(&mut t, &mut app);
    assert!(text(&t, g.content).contains("OLD COMPARISON"));
    press(&mut app, 'A');
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    key(&mut app, KeyCode::Esc);
    assert!(app.review_dialog.is_none());
    app.draft.as_mut().unwrap().submission = SubmissionState::Uncertain {
        payload: json!({}),
        message: "inspect".into(),
    };
    let g = render(&mut t, &mut app);
    assert!(text(&t, g.content).contains("SEND UNCERTAIN"));
    key(&mut app, KeyCode::Enter);
    assert!(app.editor.is_none());
}

#[test]
fn folded_labels_and_minimum_menu_shadows_stay_truthful() {
    let (_dir, mut app) = fixture();
    app.local.enabled = true;
    let mut t = Terminal::new(TestBackend::new(150, 30)).unwrap();
    render(&mut t, &mut app);
    press(&mut app, 'd');
    press(&mut app, 'F');
    let g = render(&mut t, &mut app);
    assert!(text(&t, g.content).contains("folded"));
    t.backend_mut().resize(55, 12);
    app.status = "SAVE FAILED: preserve text".into();
    app.unsaved = true;
    app.menu = Some(crate::menu::Menu {
        category: 2,
        item: 12,
    });
    let g = render(&mut t, &mut app);
    assert!(g.menu_popup.bottom() < 9);
    assert!(text(&t, Rect::new(0, 9, 54, 3)).contains("SAVE FAILED"));
    assert!(text(&t, Rect::new(0, 9, 54, 3)).contains("UNSAVED"));
}

#[test]
fn confirmed_send_preserves_retained_draft_identity_and_pr_switch_resets_it() {
    for selected in [1, 2] {
        let (_dir, mut app) = fixture();
        let mut t = Terminal::new(TestBackend::new(150, 36)).unwrap();
        render(&mut t, &mut app);
        press(&mut app, 'd');
        for (body, stage) in [("sent", true), ("kept", false)] {
            press(&mut app, 'c');
            app.paste(body);
            if stage {
                app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
            } else {
                key(&mut app, KeyCode::Esc);
            }
            app.move_by(1);
        }
        press(&mut app, 'D');
        app.selected_draft = selected;
        let retained = app.draft.as_ref().unwrap().comments[1].id;
        app.demo = false; // test-owned store; capture the effect without executing any API
        press(&mut app, 's');
        app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        let effect = app
            .key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE))
            .unwrap();
        assert!(matches!(effect, Effect::Submit(_)));
        let generation = app.begin(&effect);
        app.receive(
            generation,
            Ok(Response::Submitted(Submission {
                id: 123,
                url: "test receipt".into(),
            })),
        );
        assert_eq!(app.draft.as_ref().unwrap().comments.len(), 1);
        assert_eq!(app.draft.as_ref().unwrap().comments[0].id, retained);
        assert_eq!(app.selected_draft, if selected == 2 { 1 } else { 0 });
        press(&mut app, 'D');
        let g = render(&mut t, &mut app);
        assert!(text(&t, g.content).contains(if selected == 2 {
            "kept"
        } else {
            "REVIEW MESSAGE"
        }));
        let mut other = demo::pull_request();
        other.summary.number += 1;
        app.receive(generation, Ok(Response::Loaded(other)));
        assert_eq!(app.selected_draft, 0);
        assert_eq!(app.draft_preview_scroll, 0);
    }
}
