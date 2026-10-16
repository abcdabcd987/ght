use super::*;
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
                kind: "review".into(),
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
    assert_eq!(reopened.prefs.sidebar_width, 34);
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
