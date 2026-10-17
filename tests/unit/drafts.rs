use super::*;
fn repo() -> Repo {
    "owner/repo".parse().unwrap()
}
#[test]
fn real_store_roundtrip_and_concurrent_readers() {
    let tmp = tempfile::tempdir().unwrap();
    let store = DraftStore::new(tmp.path().join("profile")).unwrap();
    let other = DraftStore::new(store.root.clone()).unwrap();
    let mut draft = ReviewDraft::new("abc".into(), "base".into());
    draft.review_body = "hello\n世界".into();
    store.save(&repo(), 3, &draft).unwrap();
    assert_eq!(
        other.load(&repo(), 3).unwrap().unwrap().review_body,
        draft.review_body
    );
    drop(other);
    let root = store.root.clone();
    drop(store);
    let reopened = DraftStore::new(root).unwrap();
    assert_eq!(
        reopened.load(&repo(), 3).unwrap().unwrap().review_body,
        "hello\n世界"
    );
    assert!(reopened.load(&repo(), 4).unwrap().is_none());
}
#[test]
fn corrupt_or_future_schema_is_preserved() {
    let tmp = tempfile::tempdir().unwrap();
    let store = DraftStore::new(tmp.path().into()).unwrap();
    let path = store.path(&repo(), 1);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"broken").unwrap();
    assert!(store.load(&repo(), 1).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    let mut draft = ReviewDraft::new("x".into(), "base".into());
    draft.version = 99;
    fs::write(&path, serde_json::to_vec(&draft).unwrap()).unwrap();
    assert!(store.load(&repo(), 1).is_err());
}
#[test]
fn unknown_send_survives_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let store = DraftStore::new(tmp.path().into()).unwrap();
    let mut draft = ReviewDraft::new("abc".into(), "base".into());
    draft.review_body = "never lose this".into();
    draft.submission = SubmissionState::Uncertain {
        payload: serde_json::json!({"body":"never lose this"}),
        message: "sending".into(),
    };
    store.save(&repo(), 1, &draft).unwrap();
    let loaded = store.load(&repo(), 1).unwrap().unwrap();
    assert!(matches!(
        loaded.submission,
        SubmissionState::Uncertain { .. }
    ));
    assert_eq!(loaded.review_body, "never lose this");
}
#[test]
fn case_aliases_and_long_names_share_recoverable_state() {
    let tmp = tempfile::tempdir().unwrap();
    let store = DraftStore::new(tmp.path().into()).unwrap();
    let mixed: Repo = "Owner/Repo".parse().unwrap();
    store
        .save(&mixed, 9, &ReviewDraft::new("h".into(), "b".into()))
        .unwrap();
    assert!(store.load(&repo(), 9).unwrap().is_some());
    let long: Repo = format!("{}/{}", "o".repeat(39), "r".repeat(100))
        .parse()
        .unwrap();
    store
        .save(&long, 1, &ReviewDraft::new("h".into(), "b".into()))
        .unwrap();
    assert!(store.load(&long, 1).unwrap().is_some());
    let root = store.root.clone();
    drop(store);
    let store = DraftStore::maintenance(root).unwrap();
    let archived = store.archive(&long, 1).unwrap();
    assert!(archived.is_file());
    assert!(store.load(&long, 1).unwrap().is_none());
}
#[cfg(unix)]
#[test]
fn state_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let store = DraftStore::new(tmp.path().join("state")).unwrap();
    store
        .save(&repo(), 1, &ReviewDraft::new("abc".into(), "base".into()))
        .unwrap();
    assert_eq!(
        fs::metadata(store.root()).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(store.path(&repo(), 1))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}
