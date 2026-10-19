use super::*;

#[test]
fn github_web_cookie_is_removed_from_all_native_child_environments() {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg("test -z \"${GHT_GITHUB_USER_SESSION+x}\"")
        .env(crate::web_summary::ENV, "synthetic-test-value");
    run(
        command,
        None,
        &AtomicBool::new(false),
        Duration::from_secs(3),
        None,
        None,
    )
    .unwrap();
}

#[test]
fn fast_commands_observe_cache_budget_before_and_after_exit() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    std::fs::create_dir(&cache).unwrap();
    let source = dir.path().join("sparse");
    std::fs::File::create(&source)
        .unwrap()
        .set_len(CACHE_LIMIT + 1)
        .unwrap();
    let mut copy = Command::new("cp");
    copy.arg("--sparse=always")
        .arg(&source)
        .arg(cache.join("large"));
    let cancel = AtomicBool::new(false);
    let error = run(
        copy,
        None,
        &cancel,
        Duration::from_secs(5),
        None,
        Some(&cache),
    )
    .unwrap_err();
    assert!(error.to_string().contains("budget"));
    let marker = dir.path().join("should-not-exist");
    let mut child = Command::new("touch");
    child.arg(&marker);
    assert!(
        run(
            child,
            None,
            &cancel,
            Duration::from_secs(5),
            None,
            Some(&cache)
        )
        .is_err()
    );
    assert!(!marker.exists());
}

#[test]
fn progress_child_cancels_and_is_reaped() {
    let cancel = Arc::new(AtomicBool::new(false));
    let other = cancel.clone();
    let progress: Progress = Default::default();
    let mut command = Command::new("sh");
    command.args([
        "-c",
        "while :; do printf '\\rReceiving objects: 10%%' >&2; sleep .01; done",
    ]);
    let thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        other.store(true, Ordering::Relaxed);
    });
    let start = Instant::now();
    assert!(
        run(
            command,
            None,
            &cancel,
            Duration::from_secs(5),
            Some(progress),
            None
        )
        .is_err()
    );
    thread.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
}
