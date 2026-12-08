use super::*;

fn key(size: ContextSize) -> ContextKey {
    ContextKey {
        comparison: Comparison {
            snapshot: Snapshot {
                number: 7,
                base: "a".repeat(40).try_into().unwrap(),
                head: "b".repeat(40).try_into().unwrap(),
            },
            merge_base: "c".repeat(40).try_into().unwrap(),
        },
        path: "src/cache.rs".into(),
        previous_path: None,
        size,
    }
}
fn document() -> LocalDocument {
    let mut file = crate::demo::pull_request().files.remove(0);
    file.coverage = PatchCoverage::Local;
    file.review_lines = Some(Vec::new());
    LocalDocument {
        title: "local read-only".into(),
        files: vec![file],
        line: Some((Side::Right, 18)),
        syntax_contexts: Default::default(),
    }
}

#[test]
fn context_cache_binds_comparison_paths_size_and_does_not_reuse_cursor() {
    let mut cache = ContextCache::default();
    cache.insert(key(ContextSize::Expanded), &document());
    let hit = cache.get(&key(ContextSize::Expanded)).unwrap();
    assert!(hit.line.is_none());
    assert_eq!(hit.files[0].review_lines, Some(Vec::new()));
    assert!(cache.get(&key(ContextSize::Full)).is_none());
    for changed in 0..6 {
        let mut miss = key(ContextSize::Expanded);
        match changed {
            0 => miss.comparison.snapshot.head = "d".repeat(40).try_into().unwrap(),
            1 => miss.comparison.snapshot.base = "d".repeat(40).try_into().unwrap(),
            2 => miss.comparison.merge_base = "d".repeat(40).try_into().unwrap(),
            3 => miss.comparison.snapshot.number += 1,
            4 => miss.path = "another.rs".into(),
            _ => miss.previous_path = Some("old.rs".into()),
        }
        assert!(cache.get(&miss).is_none());
    }
}

#[test]
fn context_cache_has_aggregate_entry_row_and_text_limits() {
    let mut cache = ContextCache::default();
    for i in 0..3 {
        let mut key = key(ContextSize::Expanded);
        key.path = format!("{i}.rs");
        cache.insert(key, &document());
    }
    assert_eq!(cache.entries.len(), 2);
    let mut large = document();
    large.files[0].lines = vec![large.files[0].lines[0].clone(); 30_000];
    cache.insert(key(ContextSize::Full), &large);
    cache.insert(key(ContextSize::Expanded), &large);
    assert_eq!(cache.entries.len(), 1);
    let mut large = document();
    large.files[0].lines[0].text = "x".repeat(16 * 1024 * 1024 + 1);
    cache.insert(key(ContextSize::Full), &large);
    assert_eq!(cache.entries.len(), 1);
    assert!(cache.get(&key(ContextSize::Full)).is_none());
}

#[test]
fn idle_local_worker_reports_inactive_and_drive_reports_no_change_when_settled() {
    let dir = tempfile::tempdir().unwrap();
    let repo: Repo = "example/demo".parse().unwrap();
    let mut app = crate::app::App::new(
        repo.clone(),
        "demo".into(),
        true,
        crate::drafts::DraftStore::new(dir.path().join("state")).unwrap(),
    );
    let mut worker = Worker::new(dir.path().to_path_buf(), repo, "github.com".into()).unwrap();
    assert!(!worker.is_active());
    let _ = drive(&mut app, &mut worker);
    assert!(!drive(&mut app, &mut worker));
    let guard = InFlightGuard::new(&worker.in_flight);
    assert!(worker.is_active());
    drop(guard);
    assert!(!worker.is_active());

    // A queued result left in worker.rx must be drained when returning to Page::List.
    let mut pr = crate::demo::pull_request();
    pr.base_sha = "A".repeat(40);
    pr.summary.head_sha = "B".repeat(40);
    let snapshot = Snapshot::from_pr(&pr).unwrap();
    // Snapshot::matches must be case-insensitive for uppercase hex SHAs.
    assert!(snapshot.matches(&pr));
    let (tx, rx) = mpsc::channel();
    worker.rx = rx;
    let cancel = Arc::new(AtomicBool::new(true));
    tx.send((
        cancel,
        Event {
            snapshot,
            id: 1,
            revision: None,
            result: Err("stale".into()),
        },
        InFlightGuard::new(&worker.in_flight),
    ))
    .unwrap();
    assert!(worker.is_active());
    assert_eq!(app.page, crate::app::Page::List);
    let _ = drive(&mut app, &mut worker);
    assert!(
        !worker.is_active(),
        "stale queued local_worker result should be drained on Page::List"
    );
}
