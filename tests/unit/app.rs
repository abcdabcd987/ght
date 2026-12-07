use super::*;
use crate::{
    local::{Recovery, SearchResult, Snapshot},
    local_worker::{Event as LocalEvent, Reply as LocalReply},
    reading::Pane,
};

fn local_loaded() -> (tempfile::TempDir, App, Snapshot) {
    let (dir, mut app) = loaded();
    let mut pr = demo::pull_request();
    pr.summary.head_sha = "a".repeat(40);
    pr.base_sha = "b".repeat(40);
    app.receive(0, Ok(Response::Loaded(pr)));
    app.local.enabled = true;
    let snapshot = Snapshot::from_pr(app.pr.as_ref().unwrap()).unwrap();
    (dir, app, snapshot)
}
#[test]
fn local_query_is_text_not_global_quit_and_closed_results_stay_closed() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.local.ready = true;
    app.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    for c in "query".chars() {
        app.key(key(c));
    }
    assert!(!app.quit);
    assert!(matches!(&app.local.pane, Some(Pane::Query(query)) if query == "query"));
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let id = app.local.id;
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.receive_local(LocalEvent {
        revision: None,
        snapshot,
        id,
        result: Ok(LocalReply::Search(SearchResult {
            hits: Vec::new(),
            limited: false,
            query: "query".into(),
        })),
    });
    assert!(app.local.pane.is_none());
}
#[test]
fn git_enrichment_keeps_failed_editor_save_source_view_and_api_busy_state() {
    let (dir, mut app, snapshot) = local_loaded();
    let file = &mut app.pr.as_mut().unwrap().files[1];
    let mut recovered = file.clone();
    recovered.coverage = PatchCoverage::Local;
    recovered.review_lines = Some(Vec::new());
    file.lines.clear();
    file.coverage = PatchCoverage::Missing;
    app.rebuild_rows();
    let mut projected_pr = app.pr.as_ref().unwrap().clone();
    projected_pr.files[1] = recovered.clone();
    let prepared = crate::projection::PreparedView::build(&projected_pr, app.view_spec());
    app.jump_diff();
    let anchor = app.current_anchor().cloned();
    let top = app.content_view.top;
    let landmark = (
        app.rows[top].anchor.clone(),
        app.rows[top].band,
        app.rows[top].file,
    );
    app.key(key('r'));
    let state = app.store.root().to_path_buf();
    let parked = dir.path().join("parked");
    std::fs::rename(&state, &parked).unwrap();
    std::fs::write(&state, "blocks directory").unwrap();
    app.paste("unsaved local words");
    assert!(app.unsaved);
    let before = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    app.busy = true;
    app.receive_local(LocalEvent {
        revision: None,
        snapshot,
        id: 0,
        result: Ok(LocalReply::Recovered(
            app.local.revision,
            Recovery {
                projection: Some(Box::new(prepared)),
                files: vec![recovered],
                notes: Vec::new(),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert!(app.busy);
    assert!(app.unsaved);
    assert_eq!(
        app.editor.as_ref().unwrap().text.lines().join("\n"),
        "unsaved local words"
    );
    assert_eq!(
        serde_json::to_value(app.draft.as_ref().unwrap()).unwrap(),
        before
    );
    assert_eq!(app.current_anchor(), anchor.as_ref());
    let actual = &app.rows[app.content_view.top];
    assert_eq!(
        (actual.anchor.as_ref(), &actual.band, actual.file),
        (landmark.0.as_ref(), &landmark.1, landmark.2)
    );
    assert!(app.status.starts_with("SAVE FAILED"));
}
#[test]
fn local_results_are_bound_to_query_snapshot_and_api_revision() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.local.id = 10;
    app.local.pane = Some(Pane::Query("new".into()));
    app.receive_local(LocalEvent {
        revision: None,
        snapshot: snapshot.clone(),
        id: 9,
        result: Ok(LocalReply::Search(SearchResult {
            hits: Vec::new(),
            limited: false,
            query: "old".into(),
        })),
    });
    assert!(matches!(&app.local.pane, Some(Pane::Query(q)) if q == "new"));
    let mut wrong = snapshot.clone();
    wrong.head = "c".repeat(40).try_into().unwrap();
    app.receive_local(LocalEvent {
        revision: None,
        snapshot: wrong,
        id: 0,
        result: Ok(LocalReply::Ready),
    });
    assert!(!app.local.ready);
    app.receive_local(LocalEvent {
        revision: None,
        snapshot,
        id: 0,
        result: Ok(LocalReply::Recovered(
            app.local.revision.saturating_sub(1),
            Recovery {
                projection: None,
                files: Vec::new(),
                notes: Vec::new(),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert!(!app.local.qualified);
}
#[test]
fn local_document_never_publishes_and_search_back_restores_original_view() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.jump_diff();
    app.horizontal = 7;
    let anchor = app.current_anchor().cloned();
    let top = app.content_view.top;
    app.local.id = 2;
    app.local.back = Some(crate::reading::SearchPane {
        result: SearchResult {
            hits: Vec::new(),
            limited: false,
            query: "kept".into(),
        },
        selected: 0,
        view: Default::default(),
    });
    app.receive_local(LocalEvent {
        revision: None,
        snapshot,
        id: 2,
        result: Ok(LocalReply::Document(crate::local::LocalDocument {
            title: "local read".into(),
            files: app.pr.as_ref().unwrap().files.clone(),
            line: Some((Side::Right, 1)),
            syntax_contexts: Default::default(),
        })),
    });
    for c in ['c', 's', 'A', 'y', 'B'] {
        assert!(app.key(key(c)).is_none());
    }
    assert!(app.review_dialog.is_none());
    assert!(app.editor.is_none());
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(&app.local.pane, Some(Pane::Search(s)) if s.result.query == "kept"));
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.local.pane.is_none());
    assert_eq!(app.current_anchor(), anchor.as_ref());
    assert_eq!(app.content_view.top, top);
    assert_eq!(app.horizontal, 7);
}
#[test]
fn checkpoint_completion_cannot_hide_editor_or_export_errors() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.local.qualified = true;
    app.key(key('B'));
    app.status = "SAVE FAILED: retained recovery path /private/export.json".into();
    app.unsaved = true;
    app.receive_local(LocalEvent {
        revision: None,
        snapshot,
        id: app.local.id,
        result: Ok(LocalReply::Marked),
    });
    assert!(app.status.starts_with("SAVE FAILED"));
    assert!(app.unsaved);
    assert!(
        app.local
            .details
            .iter()
            .any(|s| s.contains("checkpoint saved"))
    );
}
#[test]
fn old_background_projection_cannot_restore_old_prose_or_layout() {
    let (_dir, mut app, snapshot) = local_loaded();
    let file = &mut app.pr.as_mut().unwrap().files[1];
    let mut recovered = file.clone();
    recovered.coverage = PatchCoverage::Local;
    recovered.review_lines = Some(Vec::new());
    file.lines.clear();
    file.coverage = PatchCoverage::Missing;
    app.rebuild_rows();
    let mut pr = app.pr.as_ref().unwrap().clone();
    pr.files[1] = recovered.clone();
    let projected = crate::projection::PreparedView::build(&pr, app.view_spec());
    app.key(key('2'));
    app.pr.as_mut().unwrap().summary.body = "new prose received after Git request".into();
    app.rebuild_rows();
    app.jump_diff();
    let anchor = app.current_anchor().cloned();
    app.receive_local(LocalEvent {
        revision: Some(app.local.revision),
        snapshot,
        id: 0,
        result: Ok(LocalReply::Recovered(
            app.local.revision,
            Recovery {
                projection: Some(Box::new(projected)),
                files: vec![recovered],
                notes: Vec::new(),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert!(
        app.rows
            .iter()
            .any(|r| r.text.contains("new prose received"))
    );
    assert_eq!(app.prefs.layout, DiffLayout::Split);
    assert_eq!(app.current_anchor(), anchor.as_ref());
}
#[test]
fn recovery_preserves_selected_file_landmark_not_only_top_and_source() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.prefs.all_files = true;
    let mut recovered = app.pr.as_ref().unwrap().files[0].clone();
    recovered.coverage = PatchCoverage::Local;
    recovered.review_lines = Some(Vec::new());
    app.pr.as_mut().unwrap().files[0].lines.clear();
    app.pr.as_mut().unwrap().files[0].coverage = PatchCoverage::Missing;
    app.rebuild_rows();
    let selected = app
        .rows
        .iter()
        .position(|r| r.band == Some(document::Band::File) && r.file == Some(1))
        .unwrap();
    app.select_content(selected, None);
    let mut projected_pr = app.pr.as_ref().unwrap().clone();
    projected_pr.files[0] = recovered.clone();
    let prepared = crate::projection::PreparedView::build(&projected_pr, app.view_spec());
    app.receive_local(LocalEvent {
        revision: Some(app.local.revision),
        snapshot,
        id: 0,
        result: Ok(LocalReply::Recovered(
            app.local.revision,
            Recovery {
                files: vec![recovered],
                notes: Vec::new(),
                projection: Some(Box::new(prepared)),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert_eq!(app.rows[app.cursor].band, Some(document::Band::File));
    assert_eq!(app.rows[app.cursor].file, Some(1));
    assert_eq!(app.file, 1);
}
#[test]
fn recovery_keeps_intentionally_empty_split_half_without_comment_authority() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.prefs.all_files = true;
    app.prefs.layout = DiffLayout::Split;
    app.pr.as_mut().unwrap().files[1].lines =
        crate::domain::parse_patch("@@ -1,3 +1 @@\n-old1\n-old2\n-old3\n+new1\n").unwrap();
    let mut recovered = app.pr.as_ref().unwrap().files[0].clone();
    recovered.coverage = PatchCoverage::Local;
    recovered.review_lines = Some(Vec::new());
    app.pr.as_mut().unwrap().files[0].lines.clear();
    app.pr.as_mut().unwrap().files[0].coverage = PatchCoverage::Missing;
    app.rebuild_rows();
    let index = app
        .rows
        .iter()
        .position(|r| r.file == Some(1) && r.left.is_some() && r.right.is_none())
        .unwrap();
    app.select_content(index, Some(Side::Right));
    let other_anchor = app.rows[index].left.as_ref().unwrap().anchor.clone();
    let mut projected_pr = app.pr.as_ref().unwrap().clone();
    projected_pr.files[0] = recovered.clone();
    let prepared = crate::projection::PreparedView::build(&projected_pr, app.view_spec());
    app.receive_local(LocalEvent {
        revision: Some(app.local.revision),
        snapshot,
        id: 0,
        result: Ok(LocalReply::Recovered(
            app.local.revision,
            Recovery {
                files: vec![recovered],
                notes: Vec::new(),
                projection: Some(Box::new(prepared)),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert_eq!(app.side, Side::Right);
    assert!(app.current_anchor().is_none());
    assert_eq!(
        app.rows[app.cursor].left.as_ref().unwrap().anchor,
        other_anchor
    );
    assert!(app.key(key('c')).is_none());
    assert!(app.editor.is_none());
}
#[test]
fn old_recovery_failure_is_ignored_and_success_clears_current_failure_only() {
    let (_dir, mut app, snapshot) = local_loaded();
    app.receive_local(LocalEvent {
        revision: Some(app.local.revision - 1),
        snapshot: snapshot.clone(),
        id: 0,
        result: Err("obsolete failed recovery".into()),
    });
    assert!(!app.local.failed);
    app.local.failed = true;
    app.receive_local(LocalEvent {
        revision: None,
        snapshot,
        id: 0,
        result: Ok(LocalReply::Ready),
    });
    assert!(!app.local.failed);
    app.local.control = Some(false);
    app.local.reset();
    assert!(app.local.control.is_none());
}
fn loaded() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = DraftStore::new(dir.path().join("state")).unwrap();
    let mut app = App::new("example/demo".parse().unwrap(), "demo".into(), true, store);
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    (dir, app)
}
fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}
#[test]
fn layout_roundtrips_keep_selected_removed_source_and_comment_coordinates() {
    let (_dir, mut app) = loaded();
    let index = app
        .rows
        .iter()
        .position(|r| r.kind == LineKind::Removed)
        .unwrap();
    app.cursor = index;
    app.side = Side::Right; // Unified ignores side.
    let expected = app.current_anchor().unwrap().clone();
    app.key(key('2'));
    assert_eq!(app.current_anchor(), Some(&expected));
    app.key(key('1'));
    assert_eq!(app.current_anchor(), Some(&expected));
    app.key(key('c'));
    assert_eq!(app.draft.as_ref().unwrap().comments[0].anchor, expected);
}
#[test]
fn left_context_after_unequal_change_keeps_side_and_source_line_across_layouts() {
    let (_dir, mut app) = loaded();
    let pr = app.pr.as_mut().unwrap();
    pr.files[0].lines =
        parse_patch("@@ -10,3 +20,4 @@\n before\n-old\n+new\n+extra\n after").unwrap();
    app.rebuild_rows();
    app.key(key('2'));
    app.cursor = app
        .rows
        .iter()
        .position(|r| r.left.as_ref().is_some_and(|c| c.text == "after"))
        .unwrap();
    app.side = Side::Left;
    let expected = app.current_anchor().cloned().unwrap();
    assert_eq!(expected.line(), 12);
    for c in ['1', '2', '1'] {
        app.key(key(c));
        assert_eq!(app.current_anchor(), Some(&expected));
    }
}
#[test]
fn late_discussion_preserves_unsaved_editor_and_source_cursor() {
    let (_dir, mut app) = loaded();
    app.jump_diff();
    let anchor = app.current_anchor().cloned();
    app.key(key('r'));
    app.paste("kept");
    app.unsaved = true;
    let pr = app.pr.as_ref().unwrap();
    app.receive(
        0,
        Ok(Response::Discussion(crate::github::DiscussionUpdate {
            number: 42,
            head_sha: pr.summary.head_sha.clone(),
            base_sha: pr.base_sha.clone(),
            entries: vec![DiscussionEntry {
                author: "reviewer".into(),
                body: "arrived".into(),
                kind: DiscussionKind::Review(PublishedReviewState::Commented),
                ..Default::default()
            }],
            warnings: vec!["some feed failed".into()],
        })),
    );
    assert_eq!(app.draft.as_ref().unwrap().review_body, "kept");
    assert!(app.unsaved);
    assert!(app.editor.is_some());
    assert_eq!(app.current_anchor(), anchor.as_ref());
}
#[test]
fn view_preferences_survive_restart_without_touching_review_data() {
    let (dir, mut app) = loaded();
    app.key(key('r'));
    app.paste("review");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    for c in ['2', 'v', 'm', 'f', ']'] {
        app.key(key(c));
    }
    app.set_theme("github-light").unwrap();
    let root = app.store.root().to_path_buf();
    drop(app);
    let mut reopened = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(root).unwrap(),
    );
    reopened.receive(0, Ok(Response::Loaded(demo::pull_request())));
    assert_eq!(reopened.prefs.layout, DiffLayout::Split);
    assert!(reopened.prefs.tree && reopened.prefs.all_files && !reopened.prefs.markdown);
    assert_eq!(reopened.prefs.sidebar_width, 42);
    assert_eq!(reopened.theme().id, "github-light");
    assert_eq!(reopened.draft.unwrap().review_body, "review");
    drop(dir);
}
#[test]
fn independent_compositions_survive_navigation_and_restart() {
    let (_dir, mut app) = loaded();
    app.key(key('r'));
    app.paste("overall\nmessage");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.jump_diff();
    app.key(key('c'));
    app.paste("inline");
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert_eq!(app.draft.as_ref().unwrap().review_body, "overall\nmessage");
    assert!(app.draft.as_ref().unwrap().comments[0].staged);
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    assert_eq!(app.draft.as_ref().unwrap().comments[0].body, "inline");
    assert_eq!(app.draft.as_ref().unwrap().review_body, "overall\nmessage");
}
#[test]
fn multiline_enter_and_escape_do_not_publish() {
    let (_dir, mut app) = loaded();
    app.key(key('r'));
    app.paste("hello");
    assert!(
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
            .is_none()
    );
    assert!(
        app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .is_none()
    );
    assert!(matches!(
        app.draft.as_ref().unwrap().submission,
        SubmissionState::Idle
    ));
}
#[test]
fn late_response_cannot_replace_current_page() {
    let (_dir, mut app) = loaded();
    app.generation = 2;
    app.receive(1, Ok(Response::List(Vec::new())));
    assert_eq!(app.page, Page::Review);
}
#[test]
fn demo_preview_never_emits_a_write() {
    let (_dir, mut app) = loaded();
    app.key(key('A'));
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(app.key(key('y')).is_none());
    assert!(app.status.contains("demo is read-only"));
}
#[test]
fn send_intent_is_durable_before_effect_and_unknown_blocks_retry() {
    let (_dir, mut app) = loaded();
    app.demo = false;
    app.key(key('r'));
    app.paste("review");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    app.key(key('s'));
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(matches!(app.key(key('y')), Some(Effect::Submit(_))));
    let saved = app.store.load(&app.repo, 42).unwrap().unwrap();
    assert!(matches!(
        saved.submission,
        SubmissionState::Uncertain { .. }
    ));
    app.receive(0, Err("timeout".into()));
    assert!(app.key(key('y')).is_none());
    assert_eq!(app.draft.as_ref().unwrap().review_body, "review");
}
#[test]
fn detected_stale_head_keeps_old_text_and_refuses_prepare() {
    let (_dir, mut app) = loaded();
    app.key(key('r'));
    app.paste("old draft");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let mut changed = demo::pull_request();
    changed.summary.head_sha = "different".into();
    app.receive(0, Ok(Response::Loaded(changed)));
    assert!(app.key(key('s')).is_none());
    assert!(app.review_dialog.is_none());
    assert_eq!(app.draft.as_ref().unwrap().review_body, "old draft");
}
#[test]
fn refresh_after_failed_save_preserves_active_composition() {
    let (dir, mut app) = loaded();
    let generation = app.begin(&Effect::Load(42));
    app.jump_diff();
    app.key(key('c'));
    let root = app.store.root().to_path_buf();
    let backup = dir.path().join("backup");
    std::fs::rename(&root, &backup).unwrap();
    std::fs::write(&root, "not a directory").unwrap();
    app.paste("unsaved inline");
    assert!(app.unsaved);
    std::fs::remove_file(&root).unwrap();
    std::fs::rename(&backup, &root).unwrap();
    app.receive(generation, Ok(Response::Loaded(demo::pull_request())));
    assert!(app.unsaved);
    assert_eq!(
        app.draft.as_ref().unwrap().comments[0].body,
        "unsaved inline"
    );
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.unsaved);
    assert!(app.editor.is_none());
    assert_eq!(
        app.store.load(&app.repo, 42).unwrap().unwrap().comments[0].body,
        "unsaved inline"
    );
}
#[test]
fn failed_intent_save_can_retry_after_storage_repair() {
    let (dir, mut app) = loaded();
    app.demo = false;
    app.key(key('A'));
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let root = app.store.root().to_path_buf();
    let backup = dir.path().join("backup");
    std::fs::rename(&root, &backup).unwrap();
    std::fs::write(&root, "blocked").unwrap();
    assert!(app.key(key('y')).is_none());
    assert!(matches!(
        app.draft.as_ref().unwrap().submission,
        SubmissionState::Idle
    ));
    std::fs::remove_file(&root).unwrap();
    std::fs::rename(&backup, &root).unwrap();
    assert!(matches!(app.key(key('y')), Some(Effect::Submit(_))));
}
#[test]
fn failed_direct_load_retries_the_same_pr() {
    let (_dir, mut app) = loaded();
    app.page = Page::List;
    let generation = app.begin(&Effect::Load(99));
    app.receive(generation, Err("offline".into()));
    assert!(matches!(
        app.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
        Some(Effect::Load(99))
    ));
}
#[test]
fn remote_success_local_save_failure_keeps_uncertain_journal() {
    let (dir, mut app) = loaded();
    app.demo = false;
    app.key(key('A'));
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(matches!(app.key(key('y')), Some(Effect::Submit(_))));
    let root = app.store.root().to_path_buf();
    let backup = dir.path().join("backup");
    std::fs::rename(&root, &backup).unwrap();
    std::fs::write(&root, "blocked").unwrap();
    app.receive(
        0,
        Ok(Response::Submitted(Submission {
            id: 123,
            url: "url".into(),
        })),
    );
    assert!(app.status.contains("sent but local save failed"));
    std::fs::remove_file(&root).unwrap();
    std::fs::rename(&backup, &root).unwrap();
    assert!(matches!(
        app.store.load(&app.repo, 42).unwrap().unwrap().submission,
        SubmissionState::Uncertain { .. }
    ));
}
