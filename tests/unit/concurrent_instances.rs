use super::*;
use crate::{
    app::{App, Effect, Response},
    demo,
    domain::Repo,
    drafts::{DraftStore, ReviewDraft, SubmissionState},
    preferences::Preferences,
    progress::Progress,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn repo() -> Repo {
    "owner/repo".parse().unwrap()
}
fn app(root: &Path) -> App {
    let mut app = App::new(
        repo(),
        "user".into(),
        false,
        DraftStore::new(root.into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    app
}
fn key(app: &mut App, code: char) -> Option<Effect> {
    app.key(KeyEvent::new(KeyCode::Char(code), KeyModifiers::NONE))
}

#[test]
fn stale_same_pr_saves_conflict_but_other_prs_and_readers_work() {
    let dir = tempfile::tempdir().unwrap();
    let a = DraftStore::new(dir.path().into()).unwrap();
    let b = DraftStore::new(dir.path().into()).unwrap();
    assert!(a.load(&repo(), 42).unwrap().is_none());
    assert!(b.load(&repo(), 42).unwrap().is_none());
    let mut first = ReviewDraft::new("head".into(), "base".into());
    first.review_body = "first".into();
    a.save(&repo(), 42, &first).unwrap();
    let mut second = first.clone();
    second.review_body = "second".into();
    assert!(b.save(&repo(), 42, &second).is_err());
    assert_eq!(a.load(&repo(), 42).unwrap().unwrap().review_body, "first");
    b.save(&repo(), 43, &second).unwrap();
    assert_eq!(b.load(&repo(), 43).unwrap().unwrap().review_body, "second");
    // A corrupt/unknown load never becomes a create or replace capability.
    let path = a.path(&repo(), 42);
    fs::write(&path, b"broken").unwrap();
    assert!(a.load(&repo(), 42).is_err());
    fs::remove_file(&path).unwrap();
    assert!(a.save(&repo(), 42, &first).is_err());
}

#[test]
fn editor_conflict_retains_text_unsaved_and_can_export() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path());
    let mut b = app(dir.path());
    key(&mut a, 'r');
    key(&mut b, 'r');
    a.paste("first composition");
    b.paste("independent unsaved text 世界");
    assert!(!a.unsaved);
    assert!(b.unsaved);
    assert!(b.status.contains("another instance"));
    assert_eq!(
        b.editor.as_ref().unwrap().text.lines()[0],
        "independent unsaved text 世界"
    );
    b.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(b.editor.is_some());
    b.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
    let exported = b
        .status
        .strip_prefix("Exported private draft recovery file: ")
        .unwrap()
        .to_owned();
    let bytes = fs::read(&exported).unwrap();
    let exported_draft: ReviewDraft = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(exported_draft.review_body, "independent unsaved text 世界");
    b.paste(" changed after export");
    b.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(b.editor.is_some());
    assert!(b.unsaved);
    b.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
    let latest_export = b
        .status
        .strip_prefix("Exported private draft recovery file: ")
        .unwrap()
        .to_owned();
    let latest_bytes = fs::read(&latest_export).unwrap();
    fs::write(&latest_export, b"tampered").unwrap();
    b.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(b.editor.is_some() && b.unsaved);
    fs::write(&latest_export, &latest_bytes).unwrap();
    b.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(b.editor.is_none());
    assert!(!b.unsaved);
    assert_eq!(b.draft.as_ref().unwrap().review_body, "first composition");
    key(&mut b, 'q');
    assert!(b.quit);
    fs::remove_file(exported).unwrap();
    fs::remove_file(latest_export).unwrap();
    assert_eq!(
        DraftStore::new(dir.path().into())
            .unwrap()
            .load(&repo(), 42)
            .unwrap()
            .unwrap()
            .review_body,
        "first composition"
    );
}

#[test]
fn only_one_competing_send_intent_can_dispatch_and_uncertainty_survives() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = app(dir.path());
    key(&mut first, 'r');
    first.paste("one review");
    first.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let mut second = app(dir.path());
    key(&mut first, 's');
    key(&mut second, 's');
    first.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    second.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(
        matches!(key(&mut first, 'y'), Some(Effect::Submit(_))),
        "{}",
        first.status
    );
    assert!(key(&mut second, 'y').is_none());
    assert!(second.status.contains("another instance"));
    assert!(second.unsaved);
    let persisted = DraftStore::new(dir.path().into())
        .unwrap()
        .load(&repo(), 42)
        .unwrap()
        .unwrap();
    assert!(matches!(
        persisted.submission,
        SubmissionState::Uncertain { .. }
    ));
    assert_eq!(persisted.review_body, "one review");
    assert!(DraftStore::maintenance(dir.path().into()).is_err());
    drop(first);
    drop(second);
    let restarted = app(dir.path());
    assert!(matches!(
        restarted.draft.unwrap().submission,
        SubmissionState::Uncertain { .. }
    ));
}

#[test]
fn progress_merges_explicit_intent_but_old_comparisons_cannot_erase_newer_marks() {
    let dir = tempfile::tempdir().unwrap();
    let _store = DraftStore::new(dir.path().into()).unwrap();
    let pr = demo::pull_request();
    let a = Progress::load(dir.path(), &repo(), &pr).unwrap();
    let b = Progress::load(dir.path(), &repo(), &pr).unwrap();
    let a = a
        .set_reviewed(dir.path(), &repo(), 42, "a.rs", true)
        .unwrap();
    let b = b
        .set_reviewed(dir.path(), &repo(), 42, "b.rs", true)
        .unwrap();
    assert_eq!(b.reviewed.len(), 2);
    let a = a
        .set_reviewed(dir.path(), &repo(), 42, "a.rs", false)
        .unwrap();
    assert_eq!(a.reviewed.iter().cloned().collect::<Vec<_>>(), ["b.rs"]);
    let mut next_pr = pr.clone();
    next_pr.summary.head_sha = "d".repeat(40);
    let next = Progress::load(dir.path(), &repo(), &next_pr).unwrap();
    next.set_reviewed(dir.path(), &repo(), 42, "new.rs", true)
        .unwrap();
    assert!(
        a.set_reviewed(dir.path(), &repo(), 42, "old.rs", true)
            .is_err()
    );
    assert_eq!(
        Progress::load(dir.path(), &repo(), &next_pr)
            .unwrap()
            .reviewed
            .iter()
            .cloned()
            .collect::<Vec<_>>(),
        ["new.rs"]
    );
}

#[test]
fn busy_writes_fail_promptly_and_preferences_revalidate_before_replacing() {
    let dir = tempfile::tempdir().unwrap();
    let store = DraftStore::new(dir.path().into()).unwrap();
    let guard = write_lock(dir.path()).unwrap();
    let start = Instant::now();
    assert!(
        store
            .save(&repo(), 1, &ReviewDraft::new("h".into(), "b".into()))
            .is_err()
    );
    assert!(start.elapsed() < Duration::from_millis(500));
    drop(guard);
    let prefs = Preferences::default();
    fs::write(dir.path().join("view.json"), b"{\"version\":99}").unwrap();
    assert!(prefs.save(dir.path()).is_err());
    assert_eq!(
        fs::read(dir.path().join("view.json")).unwrap(),
        b"{\"version\":99}"
    );
    let extra = br#"{"version":1,"future_setting":"preserve me"}"#;
    fs::write(dir.path().join("view.json"), extra).unwrap();
    assert!(prefs.save(dir.path()).is_err());
    assert_eq!(fs::read(dir.path().join("view.json")).unwrap(), extra);
}

#[test]
fn transaction_ownership_ends_even_if_another_descriptor_copy_survives() {
    let dir = tempfile::tempdir().unwrap();
    let guard = write_lock(dir.path()).unwrap();
    let inherited_description = guard.0.try_clone().unwrap();
    assert!(write_lock(dir.path()).is_err());
    drop(guard);
    let next = write_lock(dir.path()).unwrap();
    drop(inherited_description);
    assert!(write_lock(dir.path()).is_err());
    drop(next);
    assert!(write_lock(dir.path()).is_ok());
}

#[test]
fn legacy_exclusive_and_maintenance_owners_exclude_new_instances() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = open_lock(&dir.path().join("profile.lock")).unwrap();
    legacy.try_lock_exclusive().unwrap();
    assert!(DraftStore::new(dir.path().into()).is_err());
    // This intentionally raw legacy owner is not our LockGuard. Other parallel
    // tests may fork while it is open; explicitly release the test-owned lock
    // rather than waiting for every unrelated inherited description to close.
    FileExt::unlock(&legacy).unwrap();
    drop(legacy);
    let maintenance = DraftStore::maintenance(dir.path().into()).unwrap();
    assert!(DraftStore::new(dir.path().into()).is_err());
    drop(maintenance);
    let ordinary = DraftStore::new(dir.path().into()).unwrap();
    assert!(DraftStore::maintenance(dir.path().into()).is_err());
    drop(ordinary);
    assert!(DraftStore::maintenance(dir.path().into()).is_ok());
}

#[test]
fn child_process_shares_profile_but_changes_are_not_blindly_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let store = DraftStore::new(dir.path().into()).unwrap();
    assert!(store.load(&repo(), 42).unwrap().is_none());
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "state::tests::profile_child", "--nocapture"])
        .env("GHT_TEST_SHARED_PROFILE", dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        store
            .save(&repo(), 42, &ReviewDraft::new("h".into(), "b".into()))
            .is_err()
    );
    assert_eq!(
        store.load(&repo(), 42).unwrap().unwrap().review_body,
        "child saved"
    );
    drop(store);
    assert!(DraftStore::maintenance(dir.path().into()).is_ok());
}
#[test]
fn profile_child() {
    let Some(path) = std::env::var_os("GHT_TEST_SHARED_PROFILE") else {
        return;
    };
    let store = DraftStore::new(path.into()).unwrap();
    if std::env::var_os("GHT_TEST_PROFILE_HOLD").is_some() {
        fs::write(store.root().join("child-ready"), b"ready").unwrap();
        std::thread::sleep(Duration::from_secs(5));
        return;
    }
    let mut draft = ReviewDraft::new("h".into(), "b".into());
    draft.review_body = "child saved".into();
    store.save(&repo(), 42, &draft).unwrap();
}

#[test]
fn child_death_releases_shared_profile_and_maintenance_refuses_live_child() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "state::tests::profile_child", "--nocapture"])
        .env("GHT_TEST_SHARED_PROFILE", dir.path())
        .env("GHT_TEST_PROFILE_HOLD", "1")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !dir.path().join("child-ready").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let reader = DraftStore::new(dir.path().into()).unwrap();
    drop(reader);
    assert!(DraftStore::maintenance(dir.path().into()).is_err());
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(DraftStore::maintenance(dir.path().into()).is_ok());
}

#[test]
fn git_action_lock_wait_is_cancellable_and_other_repositories_are_independent() {
    let dir = tempfile::tempdir().unwrap();
    let first = crate::local::GitStore::new(dir.path(), &repo(), "github.com").unwrap();
    let second = crate::local::GitStore::new(dir.path(), &repo(), "github.com").unwrap();
    let progress: crate::process::Progress = Default::default();
    let cancel = Arc::new(AtomicBool::new(false));
    let guard = first.action_lock(&cancel, &progress).unwrap();
    let p = progress.clone();
    let c = cancel.clone();
    let waiter = std::thread::spawn(move || second.action_lock(&c, &p));
    let until = Instant::now() + Duration::from_secs(2);
    while !progress.lock().unwrap().contains("waiting") {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    let unrelated =
        crate::local::GitStore::new(dir.path(), &"owner/other".parse().unwrap(), "github.com")
            .unwrap();
    let unrelated_guard = unrelated
        .action_lock(&AtomicBool::new(false), &Default::default())
        .unwrap();
    let start = Instant::now();
    cancel.store(true, Ordering::Relaxed);
    assert!(waiter.join().unwrap().is_err());
    assert!(start.elapsed() < Duration::from_millis(500));
    drop(guard);
    drop(unrelated_guard);
    first
        .action_lock(&AtomicBool::new(false), &Default::default())
        .unwrap();
}
