use super::*;
use crate::conversation::{Action, Book, Journal, Operation, Receipt, ReplyDraft, Target};
use crate::github::{Api, GitHub};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use std::cell::Cell;

#[derive(Default)]
struct ConversationApi {
    mutations: Cell<usize>,
    wrong_account: bool,
    wrong_pr: bool,
    reply_is_not_root: bool,
    null_permission: bool,
    already_resolved: bool,
    bad_receipt: bool,
    lost_response: bool,
    membership_url: Option<String>,
}
impl Api for &ConversationApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        let pr = if self.wrong_pr { 99 } else { 42 };
        if endpoint == "user" {
            return Ok(json!({"login":if self.wrong_account { "other" } else { "demo" }}));
        }
        if endpoint == "graphql" {
            let payload = payload.context("missing query")?;
            let query = payload["query"].as_str().unwrap();
            if query.starts_with("query") {
                return Ok(json!({"data":{"node":{
                    "id":"THREAD","isResolved":self.already_resolved,
                    "viewerCanResolve":if self.null_permission { Value::Null } else { json!(true) },
                    "pullRequest":{"number":pr,"repository":{"nameWithOwner":"example/demo"}}
                }}}));
            }
            ensure!(
                query.starts_with("mutation") && query.contains("resolveReviewThread"),
                "unexpected mutation"
            );
            self.mutations.set(self.mutations.get() + 1);
            if self.lost_response {
                anyhow::bail!("response lost after mutation");
            }
            return Ok(if self.bad_receipt {
                json!({"data":{"resolveReviewThread":null},"errors":[{"message":"failed"}]})
            } else {
                json!({"data":{"resolveReviewThread":{"thread":{"id":"THREAD","isResolved":true}}}})
            });
        }
        if payload.is_none() {
            if endpoint.contains("/pulls/comments/") {
                return Ok(
                    json!({"id":7,"in_reply_to_id":if self.reply_is_not_root { json!(6) } else { Value::Null },
                    "pull_request_url":self.membership_url.clone().unwrap_or_else(|| format!("https://api.github.com/repos/example/demo/pulls/{pr}"))}),
                );
            }
            return Ok(
                json!({"number":pr,"url":format!("https://api.github.com/repos/example/demo/pulls/{pr}")}),
            );
        }
        ensure!(
            endpoint == "repos/example/demo/pulls/42/comments/7/replies"
                || endpoint == "repos/example/demo/issues/42/comments",
            "wrong mutation route"
        );
        let payload = payload.unwrap();
        ensure!(
            payload.as_object().unwrap().len() == 1 && payload["body"].is_string(),
            "body-only mutation"
        );
        self.mutations.set(self.mutations.get() + 1);
        if self.lost_response {
            anyhow::bail!("response lost after mutation");
        }
        Ok(
            json!({"id":123,"body":payload["body"],"user":{"login":"demo"},
                "html_url":"https://github.com/example/demo/pull/42#discussion_r123",
                "issue_url":"https://api.github.com/repos/example/demo/issues/42",
                "pull_request_url":"https://api.github.com/repos/example/demo/pulls/42",
                "in_reply_to_id":if self.bad_receipt { 8 } else { 7 }
            }),
        )
    }
}
fn operation(target: Target) -> Operation {
    Operation {
        id: 2,
        repo: "example/demo".into(),
        number: 42,
        account: "demo".into(),
        action: Action::Reply(ReplyDraft {
            id: 1,
            target,
            body: "**literal**\nexact message".into(),
        }),
    }
}
fn app_at(root: &std::path::Path) -> App {
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        false,
        DraftStore::new(root.into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app
}
fn key(app: &mut App, c: char, ctrl: bool) -> Option<Effect> {
    app.key(KeyEvent::new(
        KeyCode::Char(c),
        if ctrl {
            KeyModifiers::CONTROL
        } else {
            KeyModifiers::NONE
        },
    ))
}
fn esc(app: &mut App) {
    assert!(
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .is_none()
    );
}
fn frame(app: &mut App, width: u16, height: u16) -> (crate::ui::Geometry, String) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut geometry = crate::ui::Geometry::default();
    terminal
        .draw(|f| geometry = crate::ui::draw(f, app))
        .unwrap();
    (
        geometry,
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect(),
    )
}

#[test]
fn adapter_reply_and_pr_comment_use_distinct_routes_and_never_pending_reviews() {
    for target in [Target::Pr, Target::Inline { root_id: 7 }] {
        let api = ConversationApi::default();
        let op = operation(target);
        let receipt = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .submit_conversation(&op)
            .unwrap();
        assert!(matches!(receipt, Receipt::Comment { id: 123, .. }));
        assert_eq!(api.mutations.get(), 1);
    }
}
#[test]
fn account_root_and_membership_fail_before_mutations_and_bad_receipts_remain_errors() {
    for api in [
        ConversationApi {
            wrong_account: true,
            ..Default::default()
        },
        ConversationApi {
            wrong_pr: true,
            ..Default::default()
        },
        ConversationApi {
            reply_is_not_root: true,
            ..Default::default()
        },
    ] {
        let result = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .submit_conversation(&operation(Target::Inline { root_id: 7 }));
        assert!(result.is_err());
        assert_eq!(api.mutations.get(), 0);
    }
    for api in [
        ConversationApi {
            bad_receipt: true,
            ..Default::default()
        },
        ConversationApi {
            lost_response: true,
            ..Default::default()
        },
    ] {
        assert!(
            GitHub::with_api("example/demo".parse().unwrap(), &api)
                .submit_conversation(&operation(Target::Inline { root_id: 7 }))
                .is_err()
        );
        assert_eq!(api.mutations.get(), 1);
    }
}
#[test]
fn resolve_checks_explicit_permission_membership_and_graphql_receipt_without_retry() {
    let mut op = operation(Target::Pr);
    op.action = Action::Resolve {
        thread_id: "THREAD".into(),
    };
    for api in [
        ConversationApi {
            null_permission: true,
            ..Default::default()
        },
        ConversationApi {
            already_resolved: true,
            ..Default::default()
        },
        ConversationApi {
            wrong_pr: true,
            ..Default::default()
        },
    ] {
        assert!(
            GitHub::with_api("example/demo".parse().unwrap(), &api)
                .submit_conversation(&op)
                .is_err()
        );
        assert_eq!(api.mutations.get(), 0);
    }
    for bad in [false, true] {
        let api = ConversationApi {
            bad_receipt: bad,
            ..Default::default()
        };
        assert_eq!(
            GitHub::with_api("example/demo".parse().unwrap(), &api)
                .submit_conversation(&op)
                .is_err(),
            bad
        );
        assert_eq!(api.mutations.get(), 1);
    }
}

#[test]
fn frozen_reply_preview_journals_exact_action_and_retains_other_drafts_and_review() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_at(dir.path());
    key(&mut app, 'T', false);
    app.paste("unsent PR conversation");
    esc(&mut app);
    app.jump_activity(ActivityKey::Remote(ActivitySource::Inline, 2));
    key(&mut app, 'R', false);
    app.paste("**exact inline reply**\nsecond line");
    key(&mut app, 's', true);
    let frozen = app.conversation.dialog.clone().unwrap();
    app.draft.as_mut().unwrap().review_body = "separate review message".into();
    let review_before = serde_json::to_value(&app.draft).unwrap();
    app.paste("MUST NOT ENTER PREVIEW");
    let (geometry, text) = frame(&mut app, 120, 36);
    assert!(text.contains("**exact inline reply**") && !text.contains("MUST NOT ENTER"));
    let cursor = app.cursor;
    crate::ui::mouse(
        &mut app,
        geometry,
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: geometry.content.x,
            row: geometry.content.y + 2,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app.cursor, cursor);
    let Effect::Conversation(op) = key(&mut app, 'y', false).unwrap() else {
        panic!()
    };
    assert_eq!(op, frozen);
    assert!(app.conversation.uncertain());
    let saved = Book::load(&app.store, &app.repo, 42, "demo").unwrap();
    assert!(matches!(&saved.journal, Journal::Uncertain(saved) if saved == &op));
    let generation = app.begin(&Effect::Conversation(op.clone()));
    assert!(key(&mut app, 'T', false).is_none());
    app.receive(
        generation,
        Ok(Response::ConversationSubmitted {
            operation: op,
            receipt: Receipt::Comment {
                id: 123,
                url: "https://github.com/example/demo/pull/42#discussion_r123".into(),
            },
        }),
    );
    assert!(!app.conversation.uncertain());
    assert_eq!(app.conversation.book.as_ref().unwrap().drafts.len(), 1);
    assert_eq!(
        app.conversation.book.as_ref().unwrap().drafts[0].body,
        "unsent PR conversation"
    );
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), review_before);
}

#[test]
fn concurrent_reply_conflict_exports_latest_and_reload_never_touches_review_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app_at(dir.path());
    let mut b = app_at(dir.path());
    let review_before = serde_json::to_value(&b.draft).unwrap();
    key(&mut a, 'T', false);
    a.paste("winner");
    esc(&mut a);
    key(&mut b, 'T', false);
    b.paste("local conflict");
    assert!(b.conversation.unsaved);
    let before = b
        .conversation
        .editor
        .as_ref()
        .unwrap()
        .text
        .lines()
        .join("\n");
    b.receive(0, Ok(Response::Loaded(demo::pull_request())));
    assert_eq!(
        b.conversation
            .editor
            .as_ref()
            .unwrap()
            .text
            .lines()
            .join("\n"),
        before
    );
    key(&mut b, 'x', true);
    b.paste(" newer");
    key(&mut b, 'r', true);
    assert!(b.conversation.editor.is_some() && b.conversation.unsaved);
    key(&mut b, 'x', true);
    key(&mut b, 'r', true);
    assert!(b.conversation.editor.is_none() && !b.conversation.unsaved);
    assert_eq!(
        b.conversation.book.as_ref().unwrap().drafts[0].body,
        "winner"
    );
    assert_eq!(serde_json::to_value(&b.draft).unwrap(), review_before);
    esc(&mut b);
    key(&mut b, 'q', false);
    assert!(b.quit);
}

#[test]
fn competing_conversation_intents_dispatch_once_and_restart_uncertainty_blocks_replay() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app_at(dir.path());
    key(&mut a, 'T', false);
    a.paste("once");
    esc(&mut a);
    let mut b = app_at(dir.path());
    for app in [&mut a, &mut b] {
        key(app, 'T', false);
        key(app, 's', true);
    }
    let effect = key(&mut a, 'y', false).unwrap();
    assert!(key(&mut b, 'y', false).is_none());
    assert!(b.conversation.unsaved);
    esc(&mut b);
    assert!(b.conversation.dialog.is_some());
    key(&mut b, 'x', true);
    key(&mut b, 'r', true);
    assert!(b.conversation.uncertain());
    let generation = a.begin(&effect);
    a.receive(generation, Err("lost response".into()));
    assert!(a.conversation.uncertain());
    assert!(key(&mut a, 'y', false).is_none());
    drop(a);
    drop(b);
    let mut restarted = app_at(dir.path());
    assert!(restarted.conversation.uncertain());
    key(&mut restarted, 'T', false);
    assert!(restarted.conversation.editor.is_none());
    let store = DraftStore::new(dir.path().into()).unwrap();
    assert!(
        store
            .archive_conversation(&"example/demo".parse().unwrap(), 42)
            .is_err()
    );
}

#[test]
fn failed_receipt_save_or_mismatched_operation_keeps_saved_uncertainty() {
    for wrong in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_at(dir.path());
        key(&mut app, 'T', false);
        app.paste("keep on error");
        key(&mut app, 's', true);
        let effect = key(&mut app, 'y', false).unwrap();
        let Effect::Conversation(mut op) = effect else {
            panic!()
        };
        let generation = app.begin(&Effect::Conversation(op.clone()));
        let guard = if wrong {
            op.number = 99;
            None
        } else {
            Some(crate::state::write_lock(dir.path()).unwrap())
        };
        app.receive(
            generation,
            Ok(Response::ConversationSubmitted {
                operation: op,
                receipt: Receipt::Comment {
                    id: 123,
                    url: "https://github.com/example/demo/pull/42#issuecomment-123".into(),
                },
            }),
        );
        drop(guard);
        assert!(app.conversation.uncertain());
        assert_eq!(
            app.conversation.book.as_ref().unwrap().drafts[0].body,
            "keep on error"
        );
        assert!(
            Book::load(&app.store, &app.repo, 42, "demo")
                .unwrap()
                .uncertain()
        );
    }
}

#[test]
fn narrow_reply_preview_scrolls_literal_tail_and_demo_never_dispatches() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_at(dir.path());
    app.demo = true;
    key(&mut app, 'T', false);
    app.paste(&format!(
        "{}\nTAIL_LITERAL **visible**",
        "long line\n".repeat(80)
    ));
    key(&mut app, 's', true);
    frame(&mut app, 55, 12);
    app.key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
    let (_, text) = frame(&mut app, 55, 12);
    assert!(text.contains("TAIL_LITERAL") && text.contains("**visible**"));
    assert!(key(&mut app, 'y', false).is_none());
    assert!(!app.conversation.uncertain());
    frame(&mut app, 40, 8);
    assert!(key(&mut app, 'y', false).is_none());
}

#[test]
fn pending_reads_do_not_freeze_reply_editor_or_bypass_conflict_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app_at(dir.path());
    let mut b = app_at(dir.path());
    key(&mut a, 'T', false);
    a.paste("first writer");
    esc(&mut a);
    b.begin(&Effect::Load(42));
    key(&mut b, 'T', false);
    key(&mut b, 'a', false);
    b.paste(" local text");
    assert!(b.conversation.unsaved);
    assert!(
        b.conversation
            .editor
            .as_ref()
            .unwrap()
            .text
            .lines()
            .join("\n")
            .contains('a')
    );
    key(&mut b, 'q', false);
    assert!(!b.quit);
    key(&mut b, 'x', true);
    key(&mut b, 'r', true);
    assert!(!b.conversation.unsaved);
    assert!(b.conversation.list);
    esc(&mut b);
    b.unsaved = true;
    key(&mut b, 'I', false);
    assert!(!b.conversation.active());
}

#[test]
fn conversation_uncertainty_and_errors_remain_visible_outside_overlays() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_at(dir.path());
    key(&mut app, 'T', false);
    app.paste("intent");
    key(&mut app, 's', true);
    let effect = key(&mut app, 'y', false).unwrap();
    let generation = app.begin(&effect);
    app.receive(generation, Err("timeout".into()));
    esc(&mut app);
    app.status = "ordinary reading".into();
    assert!(frame(&mut app, 120, 36).1.contains("REPLY UNCERTAIN"));
    key(&mut app, 'I', false);
    let text = frame(&mut app, 120, 36).1;
    assert!(text.contains("export journal") && !text.contains("Enter edit"));
    esc(&mut app);
    app.conversation.error = Some("unreadable file".into());
    assert!(frame(&mut app, 120, 36).1.contains("REPLY ERROR"));
}

#[test]
fn corrupt_conversation_semantics_do_not_authorize_overwrite_and_archive_is_exclusive() {
    for kind in 0..5 {
        let dir = tempfile::tempdir().unwrap();
        let repo: Repo = "example/demo".parse().unwrap();
        let store = DraftStore::new(dir.path().into()).unwrap();
        let mut book = Book::load(&store, &repo, 42, "demo").unwrap();
        let id = book.open(Target::Inline { root_id: 7 }).unwrap();
        book.drafts.iter_mut().find(|d| d.id == id).unwrap().body = "saved".into();
        let op = book.prepare(Action::Reply(book.drafts[0].clone())).unwrap();
        book.intent(&op).unwrap();
        book.confirmed(
            &op,
            Receipt::Comment {
                id: 123,
                url: "https://github.com/example/demo/pull/42#discussion_r123".into(),
            },
        )
        .unwrap();
        book.save(&store).unwrap();
        let mut malformed = serde_json::to_value(&book).unwrap();
        match kind {
            0 => {
                malformed["journal"]["Confirmed"]["receipt"] =
                    json!({"Resolved":{"thread_id":"THREAD"}})
            }
            1 => malformed["journal"]["Confirmed"]["receipt"]["Comment"]["id"] = json!(0),
            2 => {
                malformed["drafts"] = json!([{"id":1,"target":{"Inline":{"root_id":0}},"body":""}]);
            }
            3 => malformed["future_field"] = json!(true),
            _ => malformed["version"] = json!(2),
        }
        let path = Book::path(&store, &repo, 42);
        let bytes = serde_json::to_vec(&malformed).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        assert!(Book::load(&store, &repo, 42, "demo").is_err());
        assert!(book.save(&store).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(DraftStore::maintenance(dir.path().into()).is_err());
        drop(store);
        let maintenance = DraftStore::maintenance(dir.path().into()).unwrap();
        let archived = maintenance.archive_conversation(&repo, 42).unwrap();
        assert_eq!(std::fs::read(archived).unwrap(), bytes);
        assert!(!path.exists());
    }
}

#[test]
fn rest_membership_rejects_foreign_authority_or_decorated_resource_urls() {
    for url in [
        "https://evil.example/repos/example/demo/pulls/42",
        "https://user@api.github.com/repos/example/demo/pulls/42",
        "https://api.github.com/repos/example/demo/pulls/42?other=1",
        "https://api.github.com/repos/example/demo/pulls/42#fragment",
    ] {
        let api = ConversationApi {
            membership_url: Some(url.into()),
            ..Default::default()
        };
        assert!(
            GitHub::with_api("example/demo".parse().unwrap(), &api)
                .submit_conversation(&operation(Target::Inline { root_id: 7 }))
                .is_err()
        );
        assert_eq!(api.mutations.get(), 0);
    }
}

#[test]
fn reply_mouse_scrolling_is_available_during_reads_but_frozen_during_send() {
    use crossterm::event::{MouseEvent, MouseEventKind};
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_at(dir.path());
    app.begin(&Effect::Load(42));
    key(&mut app, 'T', false);
    app.paste(&"scrollable body\n".repeat(80));
    key(&mut app, 's', true);
    let (g, _) = frame(&mut app, 80, 24);
    let wheel = MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: g.conversation.x + 2,
        row: g.conversation.y + 2,
        modifiers: KeyModifiers::NONE,
    };
    assert!(crate::ui::mouse(&mut app, g, wheel).is_none());
    assert!(app.conversation.scroll > 0);
    let effect = key(&mut app, 'y', false).unwrap();
    app.begin(&effect);
    let top = app.conversation.scroll;
    assert!(crate::ui::mouse(&mut app, g, wheel).is_none());
    assert_eq!(app.conversation.scroll, top);
    assert!(key(&mut app, 'y', false).is_none());
    assert!(app.conversation.uncertain());
}

#[test]
fn confirmed_resolution_updates_activity_and_sidebar_without_changing_review() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_at(dir.path());
    let review = serde_json::to_value(&app.draft).unwrap();
    app.jump_activity(ActivityKey::Remote(ActivitySource::Inline, 2));
    key(&mut app, 'U', false);
    let effect = key(&mut app, 'y', false).unwrap();
    let Effect::Conversation(op) = &effect else {
        panic!()
    };
    let Action::Resolve { thread_id } = &op.action else {
        panic!()
    };
    let response = Response::ConversationSubmitted {
        operation: op.clone(),
        receipt: Receipt::Resolved {
            thread_id: thread_id.clone(),
        },
    };
    let generation = app.begin(&effect);
    app.receive(generation, Ok(response));
    assert!(!app.conversation.active() && !app.conversation.uncertain());
    assert!(frame(&mut app, 200, 60).1.contains("Resolved"));
    assert!(
        app.sidebar_entries
            .iter()
            .any(|e| e.label().contains("resolved"))
    );
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), review);
    key(&mut app, 'U', false);
    assert!(app.conversation.dialog.is_none());
}
