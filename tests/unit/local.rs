use super::*;
use std::{process::Command, sync::Arc};

struct Fixture {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    store: GitStore,
    ready: Ready,
    cancel: AtomicBool,
    progress: Progress,
}
fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
fn fixture() -> Fixture {
    fixture_with_lines(100)
}
fn fixture_with_lines(lines: usize) -> Fixture {
    fixture_with_changes(lines, &[50])
}
fn fixture_with_changes(lines: usize, changes: &[usize]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("origin");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "uploadpack.allowFilter", "true"]);
    git(&repo, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    git(&repo, &["config", "user.name", "Fixture"]);
    fs::write(
        repo.join("changed.rs"),
        (1..=lines)
            .map(|i| format!("let value_{i} = {i};\n"))
            .collect::<String>(),
    )
    .unwrap();
    fs::write(repo.join("unchanged.txt"), "needle in unchanged file\n").unwrap();
    fs::write(
        repo.join("spaces\tand\nnewlines.txt"),
        "needle unusual path\n",
    )
    .unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "base"]);
    let base: Oid = git(&repo, &["rev-parse", "HEAD"]).try_into().unwrap();
    let text = changes.iter().fold(
        fs::read_to_string(repo.join("changed.rs")).unwrap(),
        |text, i| {
            text.replace(
                &format!("let value_{i} = {i};"),
                &format!("let value_{i} = {}; // needle", i * 10),
            )
        },
    );
    fs::write(repo.join("changed.rs"), text).unwrap();
    fs::write(repo.join("added.txt"), "new source\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "head"]);
    let head = git(&repo, &["rev-parse", "HEAD"]).try_into().unwrap();
    let mut store = GitStore::new(
        &dir.path().join("state"),
        &"example/repo".parse().unwrap(),
        "github.com",
    )
    .unwrap();
    store.remote = format!("file://{}", repo.display());
    store.file_transport = true;
    let comparison = Comparison {
        snapshot: Snapshot {
            number: 7,
            base: base.clone(),
            head,
        },
        merge_base: base,
    };
    let cancel = AtomicBool::new(false);
    let progress = Arc::new(std::sync::Mutex::new(String::new()));
    let ready = store.prepare(comparison, &cancel, &progress).unwrap();
    Fixture {
        _dir: dir,
        repo,
        store,
        ready,
        cancel,
        progress,
    }
}

#[test]
#[ignore = "release-only local context latency measurement, run without competing jobs"]
fn measure_warm_context_latency() {
    use crate::{preferences::Preferences, reading::ReadDocument};
    use std::time::Instant;
    fn percentile(samples: &mut [f64], fraction: f64) -> f64 {
        samples.sort_by(f64::total_cmp);
        samples[((samples.len() - 1) as f64 * fraction).ceil() as usize]
    }
    for count in [100, 10_000] {
        let f = fixture_with_lines(count);
        let file = f
            .store
            .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
            .unwrap();
        let mut pr = crate::demo::pull_request();
        pr.base_sha = f.ready.comparison.snapshot.base.as_str().into();
        pr.summary.head_sha = f.ready.comparison.snapshot.head.as_str().into();
        pr.files = vec![file.clone()];
        let prefs = Preferences::default();
        let themes = crate::theme::catalog();
        let theme = &themes[crate::theme::resolve(&themes, "github-light").unwrap()];
        for size in [ContextSize::Expanded, ContextSize::Full] {
            let mut syntax = crate::syntax::Syntax::default();
            let mut source = Vec::new();
            let mut projection = Vec::new();
            let mut close = Vec::new();
            for _ in 0..20 {
                let start = Instant::now();
                let document = f
                    .store
                    .context(&f.ready, &file, size, &f.cancel, &f.progress)
                    .unwrap();
                source.push(start.elapsed().as_secs_f64() * 1000.);
                let start = Instant::now();
                let document = ReadDocument::new(document, &pr, &prefs, theme, &mut syntax);
                projection.push(start.elapsed().as_secs_f64() * 1000.);
                assert!(!document.rows.is_empty());
                let start = Instant::now();
                drop(document);
                syntax.clear();
                close.push(start.elapsed().as_secs_f64() * 1000.);
            }
            println!(
                "{count} source lines, {size:?}, 20 warm reads: Git p50={:.2}ms p95={:.2}ms; projection p50={:.2}ms p95={:.2}ms; immediate close p50={:.2}ms p95={:.2}ms",
                percentile(&mut source, 0.5),
                percentile(&mut source, 0.95),
                percentile(&mut projection, 0.5),
                percentile(&mut projection, 0.95),
                percentile(&mut close, 0.5),
                percentile(&mut close, 0.95),
            );
        }
    }
}

fn context_app(
    lines: usize,
) -> (
    tempfile::TempDir,
    crate::app::App,
    crate::local_worker::Worker,
) {
    context_app_from_fixture(fixture_with_lines(lines), lines)
}
fn context_app_from_fixture(
    f: Fixture,
    lines: usize,
) -> (
    tempfile::TempDir,
    crate::app::App,
    crate::local_worker::Worker,
) {
    let mut file = f
        .store
        .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
        .unwrap();
    // Real Git supplies a canonical fixture patch; local expansion stays Local.
    file.coverage = PatchCoverage::Complete;
    file.review_lines = None;
    let snapshot = f.ready.comparison.snapshot.clone();
    atomic_json(&f.store.comparison_path(&snapshot), &f.ready.comparison).unwrap();
    let mut pr = crate::demo::pull_request();
    pr.summary.title = format!("Context latency fixture — {lines} lines");
    pr.summary.body.clear();
    pr.summary.number = snapshot.number;
    pr.summary.head_sha = snapshot.head.as_str().into();
    pr.base_sha = snapshot.base.as_str().into();
    pr.files = vec![file];
    pr.discussion.clear();
    let mut app = crate::app::App::new(
        "example/repo".parse().unwrap(),
        "fixture".into(),
        true,
        crate::drafts::DraftStore::new(f._dir.path().join("drafts")).unwrap(),
    );
    app.local.enabled = true;
    app.receive(0, Ok(crate::app::Response::Loaded(pr)));
    let mut worker = crate::local_worker::Worker::with_store(
        f.store,
        "example/repo".parse().unwrap(),
        "github.com".into(),
    )
    .unwrap();
    let start = std::time::Instant::now();
    while !app.local.qualified {
        crate::local_worker::drive(&mut app, &mut worker);
        assert!(!app.local.failed, "{}", app.local.status);
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
    app.jump_diff();
    (f._dir, app, worker)
}
fn context_frame(
    app: &mut crate::app::App,
    worker: &mut crate::local_worker::Worker,
    terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
) {
    let start = std::time::Instant::now();
    loop {
        crate::local_worker::drive(app, worker);
        app.poll_syntax();
        terminal
            .draw(|f| {
                crate::ui::draw(f, app);
            })
            .unwrap();
        if matches!(app.local.pane, Some(crate::reading::Pane::Document(_))) {
            return;
        }
        assert!(!app.local.failed, "{}", app.local.status);
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(app.local.poll_interval());
    }
}
fn press_context(app: &mut crate::app::App, code: crossterm::event::KeyCode) {
    app.key(crossterm::event::KeyEvent::new(
        code,
        crossterm::event::KeyModifiers::NONE,
    ));
}

#[test]
fn expanding_an_unchanged_gap_keeps_its_reading_neighborhood_without_a_comment_anchor() {
    use crate::{document::Band, preferences::DiffLayout, reading::Pane};
    use crossterm::event::KeyCode;
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        for side in [Side::Left, Side::Right] {
            let (_dir, mut app, mut worker) =
                context_app_from_fixture(fixture_with_changes(300, &[50, 250]), 300);
            app.prefs.layout = layout;
            app.rebuild_rows();
            let gap = app
                .rows
                .iter()
                .position(
                    |r| matches!(r.band, Some(Band::Gap { old, new }) if old > 30 && new > 30),
                )
                .unwrap();
            let Some(Band::Gap { old, new }) = app.rows[gap].band else {
                unreachable!()
            };
            let expected = if side == Side::Left { old } else { new };
            app.select_content(gap, Some(side));
            assert!(app.current_anchor().is_none());
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
            press_context(&mut app, KeyCode::Char('o'));
            context_frame(&mut app, &mut worker, &mut terminal);
            let Some(Pane::Document(document)) = &app.local.pane else {
                unreachable!()
            };
            assert!(document.cursor > 0);
            let anchor = document.rows[document.cursor]
                .selected_anchor(layout, side)
                .unwrap();
            assert_eq!((anchor.side(), anchor.line()), (side, expected));
            assert!(document.view.contains(document.cursor));
            let Some(Pane::Document(document)) = &mut app.local.pane else {
                unreachable!()
            };
            let gap = document
                .rows
                .iter()
                .position(
                    |r| matches!(r.band, Some(Band::Gap { old, new }) if old > 100 && new > 100),
                )
                .expect("expanded context still separates distant changes");
            let expected = document.rows[gap].reading_position(layout, side).unwrap();
            assert!(document.rows[gap].selected_anchor(layout, side).is_none());
            document.cursor = gap;
            document.side = side;
            press_context(&mut app, KeyCode::Char('o'));
            context_frame(&mut app, &mut worker, &mut terminal);
            let Some(Pane::Document(document)) = &app.local.pane else {
                unreachable!()
            };
            assert_eq!(
                document.rows[document.cursor].reading_position(layout, side),
                Some(expected)
            );
            assert!(document.cursor > 100 && document.view.contains(document.cursor));
            press_context(&mut app, KeyCode::Char('c'));
            assert!(
                app.editor.is_none(),
                "a read-only context gap grants no comment authority"
            );
            assert!(app.draft.as_ref().unwrap().comments.is_empty());
        }
    }
}

#[test]
fn real_context_cache_reopens_at_current_source_and_restart_reprepares() {
    use crate::reading::Pane;
    use crossterm::event::KeyCode;
    let (_dir, mut app, mut worker) = context_app(100);
    app.prefs.layout = crate::preferences::DiffLayout::Split;
    app.rebuild_rows();
    app.cursor = app
        .rows
        .iter()
        .position(|r| {
            r.selected_anchor(app.prefs.layout, Side::Right)
                .is_some_and(|a| a.line() == 50 && a.side() == Side::Right)
        })
        .unwrap();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
    terminal
        .draw(|f| {
            crate::ui::draw(f, &mut app);
        })
        .unwrap();
    let original = (app.cursor, app.side, app.content_view.top, app.horizontal);
    let draft = serde_json::to_value(&app.draft).unwrap();
    let old_rows = app.rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>();
    for side in [Side::Right, Side::Left] {
        app.side = side;
        press_context(&mut app, KeyCode::Char('o'));
        context_frame(&mut app, &mut worker, &mut terminal);
        let Some(Pane::Document(doc)) = &mut app.local.pane else {
            panic!()
        };
        let anchor = doc.rows[doc.cursor]
            .selected_anchor(doc.layout, doc.side)
            .unwrap();
        assert_eq!((anchor.side(), anchor.line()), (side, 50));
        assert!(!doc.pr.allows_review_anchor(anchor));
        doc.cursor = doc
            .rows
            .iter()
            .position(|r| {
                r.selected_anchor(doc.layout, side)
                    .is_some_and(|a| a.line() == 60 && a.side() == side)
            })
            .unwrap();
        press_context(&mut app, KeyCode::Char('o'));
        context_frame(&mut app, &mut worker, &mut terminal);
        let Some(Pane::Document(doc)) = &app.local.pane else {
            panic!()
        };
        assert_eq!(
            doc.rows[doc.cursor]
                .selected_anchor(doc.layout, doc.side)
                .unwrap()
                .line(),
            60
        );
        assert_eq!(doc.side, side);
        press_context(&mut app, KeyCode::Esc);
        app.poll_syntax();
        assert!(app.local.pane.is_none());
        assert_eq!(
            (app.cursor, app.content_view.top, app.horizontal),
            (original.0, original.2, original.3)
        );
        assert_eq!(serde_json::to_value(&app.draft).unwrap(), draft);
        assert_eq!(
            app.rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>(),
            old_rows
        );
    }
    // Cached immutable source needs no new Git command. A changed config blocks
    // any attempted command, so this also proves real reuse rather than timing.
    let root = _dir.path().join("state/git-cache/example/repo.git");
    let config = fs::read(root.join("config")).unwrap();
    fs::write(root.join("config"), b"tampered").unwrap();
    press_context(&mut app, KeyCode::Char('o'));
    context_frame(&mut app, &mut worker, &mut terminal);
    press_context(&mut app, KeyCode::Esc);
    worker.stop();
    worker.restart().unwrap();
    let start = std::time::Instant::now();
    loop {
        if let Some(event) = worker.poll() {
            assert!(event.result.err().unwrap().contains("configuration"));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(2));
    }
    fs::write(root.join("config"), config).unwrap();
}

#[test]
#[ignore = "release-only App/worker/renderer context latency measurement"]
fn measure_context_key_to_frame() {
    use crossterm::event::KeyCode;
    use std::time::Instant;
    if std::env::var_os("GHT_CONTEXT_NATIVE").is_some() {
        let (_dir, mut app, mut worker) = context_app(10_000);
        native_context_view(&mut app, &mut worker);
        return;
    }
    for count in [100, 10_000] {
        let (_dir, mut app, mut worker) = context_app(count);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
        let mut expanded = Vec::new();
        let mut full = Vec::new();
        let mut closed = Vec::new();
        for i in 0..21 {
            for (label, times) in [("expanded", &mut expanded), ("full", &mut full)] {
                let start = Instant::now();
                press_context(&mut app, KeyCode::Char('o'));
                context_frame(&mut app, &mut worker, &mut terminal);
                let ms = start.elapsed().as_secs_f64() * 1000.;
                if i == 0 {
                    println!("{count} lines, first {label} key-to-frame={ms:.2}ms");
                } else {
                    times.push(ms);
                }
            }
            let start = Instant::now();
            press_context(&mut app, KeyCode::Char('o'));
            closed.push(start.elapsed().as_secs_f64() * 1000.);
        }
        for (label, times) in [
            ("expanded", &mut expanded),
            ("full", &mut full),
            ("close", &mut closed),
        ] {
            times.sort_by(f64::total_cmp);
            println!(
                "{count} lines, {label}, warm key-to-frame p50={:.2}ms p95={:.2}ms",
                times[times.len() / 2],
                times[(times.len() * 95 / 100).min(times.len() - 1)]
            );
        }
    }
}

fn native_context_view(app: &mut crate::app::App, worker: &mut crate::local_worker::Worker) {
    use crossterm::{event, execute, terminal};
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = terminal::disable_raw_mode();
            let _ = execute!(
                std::io::stdout(),
                event::DisableMouseCapture,
                terminal::LeaveAlternateScreen,
                crossterm::cursor::Show
            );
        }
    }
    terminal::enable_raw_mode().unwrap();
    let _restore = Restore;
    execute!(
        std::io::stdout(),
        terminal::EnterAlternateScreen,
        event::EnableMouseCapture
    )
    .unwrap();
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout())).unwrap();
    while !app.quit {
        crate::local_worker::drive(app, worker);
        app.poll_syntax();
        let mut geometry = crate::ui::Geometry::default();
        terminal
            .draw(|f| {
                geometry = crate::ui::draw(f, app);
            })
            .unwrap();
        if event::poll(app.local.poll_interval()).unwrap() {
            match event::read().unwrap() {
                event::Event::Key(key) if key.kind != event::KeyEventKind::Release => {
                    app.key(key);
                }
                event::Event::Mouse(mouse) => {
                    crate::ui::mouse(app, geometry, mouse);
                }
                _ => {}
            }
        }
    }
}
#[test]
fn exact_git_recovery_context_search_and_review_checkpoint_roundtrip() {
    let f = fixture();
    let promised = f.ready.new["changed.rs"].oid.clone();
    assert_eq!(
        f.store
            .missing(std::slice::from_ref(&promised), &f.cancel, &f.progress)
            .unwrap(),
        vec![promised.clone()]
    );
    let changed = f
        .store
        .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
        .unwrap();
    assert!(
        f.store
            .missing(&[promised], &f.cancel, &f.progress)
            .unwrap()
            .is_empty()
    );
    let mut missing = changed.clone();
    missing.coverage = PatchCoverage::Missing;
    missing.lines.clear();
    missing.review_lines = None;
    let recovery = f
        .store
        .recover(&f.ready, &[missing], &f.cancel, &f.progress)
        .unwrap();
    assert_eq!(recovery.files.len(), 1);
    assert_eq!(recovery.files[0].review_lines, Some(Vec::new()));
    let expanded = f
        .store
        .context(
            &f.ready,
            &changed,
            ContextSize::Expanded,
            &f.cancel,
            &f.progress,
        )
        .unwrap();
    let full = f
        .store
        .context(
            &f.ready,
            &changed,
            ContextSize::Full,
            &f.cancel,
            &f.progress,
        )
        .unwrap();
    assert!(expanded.files[0].lines.len() > changed.lines.len());
    assert!(full.files[0].lines.iter().any(|l| l.new_line == Some(100)));
    let result = f
        .store
        .search(&f.ready, "needle".into(), &f.cancel, &f.progress)
        .unwrap();
    assert_eq!(result.hits.len(), 3);
    let hit = result
        .hits
        .iter()
        .find(|h| h.path == "unchanged.txt")
        .unwrap();
    assert!(
        f.store
            .open_hit(&f.ready, hit, &f.cancel, &f.progress)
            .unwrap()
            .files[0]
            .lines[0]
            .text
            .contains("needle")
    );
    assert!(result.hits.iter().any(|h| h.path.contains('\n')));
    assert!(
        f.store
            .search(&f.ready, "no-match".into(), &f.cancel, &f.progress)
            .unwrap()
            .hits
            .is_empty()
    );
    f.store
        .checkpoint(&f.ready.comparison.snapshot, &f.cancel, &f.progress)
        .unwrap();
    assert!(
        f.store
            .since(&f.ready, &f.cancel, &f.progress)
            .unwrap()
            .files
            .is_empty()
    );
    fs::write(f.repo.join("later.txt"), "later\n").unwrap();
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-qm", "later"]);
    let mut next = f.ready.comparison.clone();
    next.snapshot.head = git(&f.repo, &["rev-parse", "HEAD"]).try_into().unwrap();
    let ready = f.store.prepare(next, &f.cancel, &f.progress).unwrap();
    let since = f.store.since(&ready, &f.cancel, &f.progress).unwrap();
    assert_eq!(since.files.len(), 1);
    assert_eq!(since.files[0].path, "later.txt");
}
#[test]
fn invalid_identity_historical_merge_and_local_publication_are_rejected() {
    assert!(Oid::try_from("--upload-pack=evil".to_string()).is_err());
    let f = fixture();
    let mut local = f
        .store
        .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
        .unwrap();
    let line = local
        .lines
        .iter()
        .find(|l| l.kind == LineKind::Added)
        .unwrap();
    let mut pr = crate::demo::pull_request();
    pr.summary.head_sha = f.ready.comparison.snapshot.head.as_str().into();
    pr.base_sha = f.ready.comparison.snapshot.base.as_str().into();
    let anchor = line_anchor(&pr.summary.head_sha, &pr.base_sha, &local.path, line).unwrap();
    pr.files = vec![local.clone()];
    assert!(
        ReviewRequest::checked(
            &pr,
            &pr.summary.head_sha,
            &pr.base_sha,
            "".into(),
            ReviewDecision::Comment,
            vec![(anchor.clone(), "text".into())]
        )
        .is_err()
    );
    local.review_lines = None;
    pr.files = vec![local.clone()];
    assert!(!pr.allows_review_anchor(&anchor));
    local.coverage = PatchCoverage::Complete;
    pr.files = vec![local.clone()];
    assert!(
        ReviewRequest::checked(
            &pr,
            &pr.summary.head_sha,
            &pr.base_sha,
            "".into(),
            ReviewDecision::Comment,
            vec![(anchor, "text".into())]
        )
        .is_ok()
    );
    let mut wrong = f.ready.clone();
    wrong.comparison.merge_base = wrong.comparison.snapshot.head.clone();
    assert!(
        f.store
            .recover(&wrong, &[local], &f.cancel, &f.progress)
            .is_err()
    );
}
#[test]
fn binary_symlink_and_hostile_cache_configuration_are_not_executed() {
    let f = fixture();
    let sentinel = f._dir.path().join("executed");
    fs::write(
        f.store.root.join("config"),
        format!(
            "{}\n[alias]\n\tcat-file = !touch {}\n",
            f.store.config(),
            sentinel.display()
        ),
    )
    .unwrap();
    assert!(
        f.store
            .search(&f.ready, "needle".into(), &f.cancel, &f.progress)
            .is_err()
    );
    assert!(!sentinel.exists());
    fs::write(f.store.root.join("config"), f.store.config()).unwrap();
    let mut entry = f.ready.new.get("changed.rs").unwrap().clone();
    entry.mode = "120000".into();
    assert!(f.store.blob(Some(&entry), &f.cancel, &f.progress).is_err());
    f.cancel.store(true, Ordering::Relaxed);
    assert!(
        f.store
            .context(
                &f.ready,
                &f.store
                    .file(
                        &f.ready,
                        "changed.rs",
                        None,
                        3,
                        &AtomicBool::new(false),
                        &f.progress
                    )
                    .unwrap(),
                ContextSize::Full,
                &f.cancel,
                &f.progress
            )
            .is_err()
    );
}

#[test]
fn real_owned_worker_prepares_recovers_searches_and_cancels_without_network() {
    use crate::local_worker::{Action, Reply, Worker};
    let f = fixture();
    let mut file = f
        .store
        .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
        .unwrap();
    file.coverage = PatchCoverage::Missing;
    file.lines.clear();
    let snapshot = f.ready.comparison.snapshot.clone();
    atomic_json(&f.store.comparison_path(&snapshot), &f.ready.comparison).unwrap();
    let mut worker = Worker::with_store(
        f.store,
        "example/repo".parse().unwrap(),
        "github.com".into(),
    )
    .unwrap();
    worker.set_snapshot(snapshot.clone()).unwrap();
    let next = |worker: &Worker| {
        let start = std::time::Instant::now();
        loop {
            if let Some(event) = worker.poll() {
                return event;
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    assert!(matches!(next(&worker).result.unwrap(), Reply::Ready));
    let mut pr = crate::demo::pull_request();
    pr.summary.number = snapshot.number;
    pr.summary.head_sha = snapshot.head.as_str().into();
    pr.base_sha = snapshot.base.as_str().into();
    pr.files = vec![file];
    let spec = crate::projection::ViewSpec {
        folded: Default::default(),
        generation: 1,
        selected: 0,
        prefs: Default::default(),
        width: 80,
        theme: crate::theme::catalog()[0].clone(),
    };
    worker
        .request(0, Action::Recover(5, Box::new(pr), spec))
        .unwrap();
    match next(&worker).result.unwrap() {
        Reply::Recovered(5, result) => assert_eq!(result.files.len(), 1),
        _ => panic!("wrong worker reply"),
    }
    worker.request(9, Action::Search("needle".into())).unwrap();
    let event = next(&worker);
    assert_eq!(event.id, 9);
    assert_eq!(event.snapshot, snapshot);
    assert!(matches!(event.result.unwrap(), Reply::Search(s) if s.hits.len() == 3));
    worker.request(19, Action::Search("needle".into())).unwrap();
    worker.request(0, Action::Mark).unwrap();
    let until = std::time::Instant::now();
    while !worker
        .progress
        .lock()
        .unwrap()
        .contains("local checkpoint saved")
    {
        assert!(until.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    // Serial Mark has started: Search's real completion is already queued.
    let stale_progress = worker.progress.clone();
    worker.stop();
    *stale_progress.lock().unwrap() = "Receiving objects: obsolete".into();
    assert!(worker.progress.lock().unwrap().contains("paused"));
    worker.restart().unwrap();
    *stale_progress.lock().unwrap() = "Receiving objects: obsolete".into();
    assert!(!worker.progress.lock().unwrap().contains("obsolete"));
    let event = next(&worker);
    assert_eq!(event.id, 0);
    assert!(matches!(event.result.unwrap(), Reply::Ready));
    worker.stop();
    assert!(worker.request(10, Action::Since).is_err());
    let start = std::time::Instant::now();
    drop(worker);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn managed_cache_rejects_common_directory_indirection() {
    let f = fixture();
    fs::write(
        f.store.root.join("commondir"),
        format!("{}\n", f.repo.join(".git").display()),
    )
    .unwrap();
    assert!(
        f.store
            .command()
            .unwrap_err()
            .to_string()
            .contains("common directory")
    );
}
#[test]
fn decoded_budget_counts_repeated_source_even_when_objects_are_shared() {
    let lines = vec![DiffLine {
        kind: LineKind::Added,
        old_line: None,
        new_line: Some(1),
        text: "+repeat".into(),
    }];
    let mut remaining = (10, 15);
    assert!(charge(&lines, &mut remaining));
    assert!(charge(&lines, &mut remaining));
    assert!(!charge(&lines, &mut remaining));
    assert_eq!(remaining, (8, 1));
    let mut remaining = (0, 100);
    assert!(!charge(&lines, &mut remaining));
}

#[test]
fn expanded_context_keeps_left_source_and_search_source_is_neutral() {
    let f = fixture();
    let file = f
        .store
        .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
        .unwrap();
    let mut full = f
        .store
        .context(&f.ready, &file, ContextSize::Full, &f.cancel, &f.progress)
        .unwrap();
    full.line = Some((Side::Left, 50));
    let themes = crate::theme::catalog();
    let theme = &themes[crate::theme::resolve(&themes, "github-dark-default").unwrap()];
    let prefs = crate::preferences::Preferences {
        layout: crate::preferences::DiffLayout::Split,
        ..Default::default()
    };
    let original = crate::demo::pull_request();
    let mut syntax = crate::syntax::Syntax::default();
    let read = crate::reading::ReadDocument::new(full, &original, &prefs, theme, &mut syntax);
    let anchor = read.rows[read.cursor]
        .selected_anchor(read.layout, read.side)
        .unwrap();
    assert_eq!((anchor.side(), anchor.line()), (Side::Left, 50));
    let hit = Hit {
        path: "unchanged.txt".into(),
        line: 1,
        text: String::new(),
    };
    let source = f
        .store
        .open_hit(&f.ready, &hit, &f.cancel, &f.progress)
        .unwrap();
    assert!(
        source.files[0]
            .lines
            .iter()
            .all(|l| l.kind == LineKind::Context && l.text.starts_with(' '))
    );
    let read = crate::reading::ReadDocument::new(source, &original, &prefs, theme, &mut syntax);
    assert_eq!(read.layout, crate::preferences::DiffLayout::Unified);
    assert_eq!(prefs.layout, crate::preferences::DiffLayout::Split);
    assert!(read.rows.iter().all(|r| r.kind != LineKind::Added));
}

#[test]
fn unified_expansion_keeps_right_replacement_not_same_number_left() {
    let f = fixture();
    let file = f
        .store
        .file(&f.ready, "changed.rs", None, 3, &f.cancel, &f.progress)
        .unwrap();
    let mut full = f
        .store
        .context(&f.ready, &file, ContextSize::Full, &f.cancel, &f.progress)
        .unwrap();
    full.line = Some((Side::Right, 50));
    let prefs = crate::preferences::Preferences {
        layout: crate::preferences::DiffLayout::Unified,
        ..Default::default()
    };
    let themes = crate::theme::catalog();
    let read = crate::reading::ReadDocument::new(
        full,
        &crate::demo::pull_request(),
        &prefs,
        &themes[0],
        &mut crate::syntax::Syntax::default(),
    );
    let anchor = read.rows[read.cursor]
        .selected_anchor(read.layout, read.side)
        .unwrap();
    assert_eq!((anchor.side(), anchor.line()), (Side::Right, 50));
    assert!(
        read.rows[read.cursor]
            .right
            .as_ref()
            .unwrap()
            .text
            .contains("500")
    );
}

#[test]
fn old_path_reads_deletions_renames_and_binary_since_is_explicit_failure() {
    let f = fixture();
    f.store
        .checkpoint(&f.ready.comparison.snapshot, &f.cancel, &f.progress)
        .unwrap();
    let saved = fs::read(f.store.state.join("7.json")).unwrap();
    let mut base_only = f.ready.clone();
    base_only.comparison.snapshot.base = "c".repeat(40).try_into().unwrap();
    let same = f.store.since(&base_only, &f.cancel, &f.progress).unwrap();
    assert!(same.files.is_empty());
    assert!(same.title.contains("base also changed"));
    fs::rename(f.repo.join("changed.rs"), f.repo.join("renamed.rs")).unwrap();
    fs::remove_file(f.repo.join("unchanged.txt")).unwrap();
    fs::write(f.repo.join("zbinary.bin"), b"binary\0source").unwrap();
    fs::write(f.repo.join("many.txt"), "match me\n".repeat(510)).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("match me", f.repo.join("link")).unwrap();
    git(&f.repo, &["add", "-A"]);
    git(&f.repo, &["commit", "-qm", "rename delete binary"]);
    let mut comparison = f.ready.comparison.clone();
    comparison.snapshot.head = git(&f.repo, &["rev-parse", "HEAD"]).try_into().unwrap();
    let ready = f.store.prepare(comparison, &f.cancel, &f.progress).unwrap();
    let search = f
        .store
        .search(&ready, "match me".into(), &f.cancel, &f.progress)
        .unwrap();
    assert!(search.limited);
    assert_eq!(search.hits.len(), 500);
    assert!(search.hits.iter().all(|h| h.path == "many.txt"));
    assert!(
        f.store
            .search(&ready, "binary".into(), &f.cancel, &f.progress)
            .unwrap()
            .hits
            .is_empty()
    );
    let renamed = f
        .store
        .file(
            &ready,
            "renamed.rs",
            Some("changed.rs"),
            MAX_ROWS,
            &f.cancel,
            &f.progress,
        )
        .unwrap();
    assert_eq!(renamed.previous_path.as_deref(), Some("changed.rs"));
    assert!(renamed.lines.iter().any(|l| l.old_line == Some(50)));
    assert!(renamed.lines.iter().any(|l| l.new_line == Some(50)));
    let deleted = f
        .store
        .file(
            &ready,
            "unchanged.txt",
            None,
            MAX_ROWS,
            &f.cancel,
            &f.progress,
        )
        .unwrap();
    assert!(
        deleted
            .lines
            .iter()
            .any(|l| l.old_line == Some(1) && l.new_line.is_none())
    );
    let error = f
        .store
        .since(&ready, &f.cancel, &f.progress)
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("binary") || error.contains("symlink"));
    assert_eq!(fs::read(f.store.state.join("7.json")).unwrap(), saved);
}

#[test]
fn local_recovery_upgrades_api_patch_syntax_without_moving_cursor_or_drafts() {
    use crate::{
        app::{App, Response},
        domain::*,
        drafts::DraftStore,
        local_worker::Worker,
        reading::Pane,
    };
    use crossterm::event::KeyCode;

    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("remote");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "uploadpack.allowFilter", "true"]);
    git(&repo, &["config", "uploadpack.allowAnySHA1InWant", "true"]);

    // Python file with a multiline docstring spanning lines 45..70.
    let mut old_py = String::new();
    for i in 1..=44 {
        old_py.push_str(&format!("def helper_{i}(x):\n    return x + {i}\n"));
    }
    // Line 89 starts target function; docstring spans 25 lines.
    old_py.push_str("def target_worker(x):\n    \"\"\"\n");
    for i in 0..20 {
        old_py.push_str(&format!("    Step {i} details.\n"));
    }
    old_py.push_str("    return if else old_value\n    \"\"\"\n    return x\n");
    fs::write(repo.join("worker.py"), &old_py).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "base"]);
    let base: Oid = git(&repo, &["rev-parse", "HEAD"]).try_into().unwrap();

    let new_py = old_py.replace("old_value", "new_value");
    fs::write(repo.join("worker.py"), &new_py).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "head"]);
    let head: Oid = git(&repo, &["rev-parse", "HEAD"]).try_into().unwrap();

    let patch = git(
        &repo,
        &[
            "diff",
            "-U3",
            base.as_str(),
            head.as_str(),
            "--",
            "worker.py",
        ],
    );
    let patch_body = patch
        .lines()
        .skip_while(|l| !l.starts_with("@@ "))
        .collect::<Vec<_>>()
        .join("\n");
    let diff_lines = parse_patch(&patch_body).unwrap();

    let pr_repo: Repo = "example/repo".parse().unwrap();
    let state_dir = dir.path().join("state");
    let mut store = GitStore::new(&state_dir, &pr_repo, "github.com").unwrap();
    store.remote = format!("file://{}", repo.display());
    store.file_transport = true;
    let comparison = Comparison {
        snapshot: Snapshot {
            number: 9,
            base: base.clone(),
            head: head.clone(),
        },
        merge_base: base.clone(),
    };
    atomic_json(&store.comparison_path(&comparison.snapshot), &comparison).unwrap();
    let mut worker = Worker::with_store(store, pr_repo.clone(), "github.com".into()).unwrap();

    let mut pr = crate::demo::pull_request();
    pr.summary.number = 9;
    pr.base_sha = base.as_str().into();
    pr.summary.head_sha = head.as_str().into();
    pr.files = vec![ChangedFile {
        path: "worker.py".into(),
        previous_path: None,
        status: "modified".into(),
        additions: 1,
        deletions: 1,
        patch: Some(patch_body),
        lines: diff_lines,
        coverage: PatchCoverage::Complete,
        review_lines: None,
    }];

    let mut app = App::new(
        pr_repo,
        "me".into(),
        false,
        DraftStore::new(state_dir).unwrap(),
    );
    app.local.enabled = true;
    let generation = app.generation;
    app.receive(generation, Ok(Response::Loaded(pr)));
    app.prefs.layout = crate::preferences::DiffLayout::Split;
    app.rebuild_rows();

    // Wait for Phase 1 cold patch syntax highlighting (before local recovery).
    let start = std::time::Instant::now();
    while app.syntax_status().is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        app.poll_syntax();
        std::thread::sleep(Duration::from_millis(2));
    }

    let changed_row_idx = app
        .rows
        .iter()
        .position(|r| {
            r.left
                .as_ref()
                .is_some_and(|c| c.text.contains("old_value"))
        })
        .expect("changed docstring line row");
    let cold_spans = app.rows[changed_row_idx]
        .left
        .as_ref()
        .unwrap()
        .rich
        .as_ref()
        .spans
        .clone();
    // Without context, `return if else` splits into multiple token colors!
    let cold_colors: std::collections::BTreeSet<_> = cold_spans
        .iter()
        .filter(|s| !s.content.trim().is_empty())
        .map(|s| format!("{:?}", s.style.fg))
        .collect();
    assert!(
        cold_colors.len() >= 2,
        "expected cold diff without context to mis-highlight keywords: {cold_spans:?}"
    );

    // Move cursor, scroll viewport, and stage a draft comment before local recovery lands.
    app.cursor = changed_row_idx;
    app.content_view.top = changed_row_idx.saturating_sub(2);
    app.horizontal = 4;
    let saved_cursor = app.cursor;
    let saved_top = app.content_view.top;
    let saved_h = app.horizontal;
    let saved_texts: Vec<String> = app.rows.iter().map(|r| r.text.clone()).collect();
    let saved_anchors: Vec<_> = app
        .rows
        .iter()
        .map(|r| {
            (
                r.left.as_ref().map(|c| c.anchor.clone()),
                r.right.as_ref().map(|c| c.anchor.clone()),
            )
        })
        .collect();
    let saved_draft = serde_json::to_value(&app.draft).unwrap();

    // Phase 2: drive local_worker until recovery qualifies and delivers syntax_contexts.
    let start = std::time::Instant::now();
    while !app.local.qualified {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{}",
            app.local.status
        );
        crate::local_worker::drive(&mut app, &mut worker);
        std::thread::sleep(Duration::from_millis(5));
    }
    // Wait for background contextual syntax recoloring to finish.
    let start = std::time::Instant::now();
    while app.syntax_status().is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        app.poll_syntax();
        std::thread::sleep(Duration::from_millis(2));
    }
    app.poll_syntax();

    let warm_spans = app.rows[changed_row_idx]
        .left
        .as_ref()
        .unwrap()
        .rich
        .as_ref()
        .spans
        .clone();
    let warm_colors: std::collections::BTreeSet<_> = warm_spans
        .iter()
        .filter(|s| !s.content.trim().is_empty())
        .map(|s| format!("{:?}", s.style.fg))
        .collect();
    assert_eq!(
        warm_colors.len(),
        1,
        "expected contextual warmup to color entire docstring line uniformly: {warm_spans:?}"
    );
    assert_ne!(cold_spans, warm_spans);

    // Reader state and canonical coordinates must be 100% preserved!
    assert_eq!(
        (app.cursor, app.content_view.top, app.horizontal),
        (saved_cursor, saved_top, saved_h)
    );
    assert_eq!(serde_json::to_value(&app.draft).unwrap(), saved_draft);
    assert_eq!(
        app.rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>(),
        saved_texts
    );
    let after_anchors: Vec<_> = app
        .rows
        .iter()
        .map(|r| {
            (
                r.left.as_ref().map(|c| c.anchor.clone()),
                r.right.as_ref().map(|c| c.anchor.clone()),
            )
        })
        .collect();
    assert_eq!(after_anchors, saved_anchors);

    // Press `o` for 30-line context and verify ReadDocument also highlights docstring contextually.
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    press_context(&mut app, KeyCode::Char('o'));
    context_frame(&mut app, &mut worker, &mut terminal);
    let start = std::time::Instant::now();
    while app.local.has_pending_syntax() {
        assert!(start.elapsed() < Duration::from_secs(10));
        app.poll_syntax();
        std::thread::sleep(Duration::from_millis(2));
    }
    app.poll_syntax();
    let Some(Pane::Document(doc)) = &app.local.pane else {
        panic!("expected 30-line context document");
    };
    let doc_row = doc
        .rows
        .iter()
        .find(|r| {
            r.left
                .as_ref()
                .is_some_and(|c| c.text.contains("old_value"))
        })
        .expect("changed row in 30-line context");
    let doc_spans = &doc_row.left.as_ref().unwrap().rich.as_ref().spans;
    let doc_colors: std::collections::BTreeSet<_> = doc_spans
        .iter()
        .filter(|s| !s.content.trim().is_empty())
        .map(|s| format!("{:?}", s.style.fg))
        .collect();
    assert_eq!(
        doc_colors.len(),
        1,
        "expected 30-line context to also color docstring uniformly: {doc_spans:?}"
    );
}

#[test]
#[ignore = "release-only contextual syntax benchmark"]
fn measure_contextual_syntax_latency() {
    use crate::syntax::{ContextBudget, Syntax, context::build_file_context};
    use std::time::Instant;

    let palette = crate::theme::catalog()
        .into_iter()
        .find(|t| t.id == "catppuccin-mocha")
        .unwrap();

    let run_case = |label: &str, path: &str, src: &str, patch: &str, budget: ContextBudget| {
        let lines = parse_patch(patch).unwrap();
        let file = ChangedFile {
            path: path.into(),
            previous_path: None,
            status: "modified".into(),
            additions: 1,
            deletions: 1,
            patch: Some(patch.into()),
            lines,
            coverage: PatchCoverage::Complete,
            review_lines: None,
        };
        let t0 = Instant::now();
        let ctx = build_file_context(path, &file.lines, Some(src), Some(src), &budget);
        let ctx_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let ctx_bytes = ctx.approx_bytes();
        let ctx_lines: usize = ctx.old.segments.iter().map(|s| s.lines.len()).sum();

        let mut syntax = Syntax::default();
        // Prime SyntaxSet load once on a tiny file so we measure actual file highlighting.
        let prime = ChangedFile {
            path: "prime.rs".into(),
            previous_path: None,
            status: "added".into(),
            additions: 1,
            deletions: 0,
            patch: None,
            lines: parse_patch("@@ -0,0 +1 @@\n+let p = 1;\n").unwrap(),
            coverage: PatchCoverage::Complete,
            review_lines: None,
        };
        syntax.file(&prime, &palette);
        while syntax.has_pending() {
            syntax.poll();
            std::thread::sleep(Duration::from_millis(1));
        }

        syntax.set_contexts(HashMap::from([(path.into(), ctx)]));
        let t1 = Instant::now();
        syntax.file(&file, &palette);
        while syntax.has_pending() {
            syntax.poll();
            std::thread::sleep(Duration::from_micros(200));
        }
        let hl_ms = t1.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{label}: ctx_extract={ctx_ms:.2}ms warmup_lines={ctx_lines} ctx_bytes={ctx_bytes} highlight={hl_ms:.2}ms"
        );
    };

    // Case 1: 500-line Rust file, hunk near bottom (Tier 1 full top scan)
    let mut rs500 = String::new();
    for i in 1..=500 {
        rs500.push_str(&format!(
            "pub fn func_{i}(x: usize) -> usize {{ x + {i} }}\n"
        ));
    }
    run_case(
        "500-line Rust (Tier 1)",
        "src/normal.rs",
        &rs500,
        "@@ -480,3 +480,3 @@\n pub fn func_480(x: usize) -> usize { x + 480 }\n-pub fn func_481(x: usize) -> usize { x + 481 }\n+pub fn func_481(x: usize) -> usize { x + 999 }\n pub fn func_482(x: usize) -> usize { x + 482 }\n",
        ContextBudget::single_file(),
    );

    // Case 2: 4,000-line Rust file with hunk inside a 2,500-line impl method (Tier 2 method anchor)
    let mut rs_impl = String::from("impl App {\n");
    for i in 1..=3800 {
        rs_impl.push_str(&format!("    fn helper_{i}(&self) -> usize {{ {i} }}\n"));
    }
    rs_impl.push_str("    pub fn big_method(&mut self) -> usize {\n");
    for i in 0..120 {
        rs_impl.push_str(&format!("        let v_{i} = {i} * 2;\n"));
    }
    rs_impl.push_str("        0\n    }\n}\n");
    run_case(
        "4,000-line Rust impl method (Tier 2)",
        "src/app.rs",
        &rs_impl,
        "@@ -3910,3 +3910,3 @@\n         let v_107 = 107 * 2;\n-        let v_108 = 108 * 2;\n+        let v_108 = 108 * 3;\n         let v_109 = 109 * 2;\n",
        ContextBudget::single_file(),
    );

    // Case 3: 4,000-line single giant Rust function (Tier 2 fallback window)
    let mut rs_giant = String::from("pub fn giant_fn(x: usize) -> usize {\n");
    for i in 1..=3950 {
        if i % 25 == 0 {
            rs_giant.push('\n');
        } else {
            rs_giant.push_str(&format!("    let step_{i} = x + {i};\n"));
        }
    }
    rs_giant.push_str("    x\n}\n");
    run_case(
        "4,000-line single Rust fn (Tier 2 fallback)",
        "src/giant.rs",
        &rs_giant,
        "@@ -3900,3 +3900,3 @@\n     let step_3899 = x + 3899;\n-    let step_3901 = x + 3901;\n+    let step_3901 = x + 9999;\n     let step_3902 = x + 3902;\n",
        ContextBudget::single_file(),
    );

    // Case 4: Big-PR budget on 4,000-line Python file inside docstring
    let mut py_big = String::new();
    for i in 1..=3800 {
        py_big.push_str(&format!("def f_{i}(x):\n    return x + {i}\n"));
    }
    py_big.push_str("def doc_fn(x):\n    \"\"\"\n");
    for i in 0..40 {
        py_big.push_str(&format!("    Doc line {i}\n"));
    }
    py_big.push_str("    return if else old\n    \"\"\"\n    return x\n");
    run_case(
        "7,600-line Python docstring (Tier 3 big PR)",
        "pkg/deep.py",
        &py_big,
        "@@ -7640,3 +7640,3 @@\n     Doc line 37\n-    return if else old\n+    return if else new\n     \"\"\"\n",
        ContextBudget::big_pr(),
    );
}
