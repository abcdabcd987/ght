use super::*;

fn target() -> Target {
    Target {
        context: ci::Context {
            origin: ci::Origin::Actions { run: 42 },
            head: "abc".into(),
            generation: 1,
        },
        run: ci::RunKey { id: 42, attempt: 2 },
        account: "tester".into(),
        jobs: vec![(77, "build".into())],
    }
}

#[test]
fn discovers_emitted_job_namespace_without_deriving_ids() {
    let html = r#"<meta name="user-login" content="tester"><job-summaries>
    <job-summary
        id="summary-77"><a href="/owner/repo/actions/runs/42/jobs/999/summary_raw">Raw</a>
    </job-summary></job-summaries>"#;
    let result = reader::discover(&"owner/repo".parse().unwrap(), &target(), html).unwrap();
    assert_eq!(result[0].0, 77);
    assert_eq!(
        result[0].1.path(),
        "/owner/repo/actions/runs/42/jobs/999/summary_raw"
    );
    assert!(
        reader::discover(
            &"owner/repo".parse().unwrap(),
            &target(),
            &html.replace("tester", "other")
        )
        .is_err()
    );
    assert!(
        reader::discover(
            &"owner/repo".parse().unwrap(),
            &target(),
            &html.replace("summary-77", "summary-78")
        )
        .is_err()
    );
    assert!(
        reader::discover(
            &"owner/repo".parse().unwrap(),
            &target(),
            "<html>Login</html>"
        )
        .is_err()
    );
}

#[test]
fn hostile_and_cross_run_links_are_never_accepted() {
    let repo = "owner/repo".parse().unwrap();
    for path in [
        "https://evil.test/owner/repo/actions/runs/42/jobs/999/summary_raw",
        "//github.com.evil.test/owner/repo/actions/runs/42/jobs/999/summary_raw",
        "http://github.com/owner/repo/actions/runs/42/jobs/999/summary_raw",
        "https://user@github.com/owner/repo/actions/runs/42/jobs/999/summary_raw",
        "/owner/repo/actions/runs/43/jobs/999/summary_raw",
        "/owner/other/actions/runs/42/jobs/999/summary_raw",
        "/owner/repo/actions/runs/42/jobs/999/summary_raw?redirect=evil",
        "/owner/repo/actions/runs/42/jobs/999/summary_raw#fragment",
    ] {
        assert!(reader::raw_url(&repo, 42, path).is_err(), "{path}");
    }
}

#[test]
fn invalid_cookies_are_redacted_and_late_results_ignored() {
    for value in [
        "",
        "user_session=secret",
        "secret\r\nHost: evil",
        "secret;other=evil",
        "\"secret\"",
    ] {
        let err = browser::validate(zeroize::Zeroizing::new(value.to_string()))
            .unwrap_err()
            .to_string();
        assert!(!err.contains("secret"));
    }
    let request = Request {
        mode: ReadMode::OnDemand,
        target: target(),
        source: Source::Chrome,
        profile: "Default".into(),
        serial: 1,
    };
    let mut state = State {
        pending: Some(request.clone()),
        ..Default::default()
    };
    state.cancel();
    assert!(!state.receive(request, Ok(vec![])));
    assert!(state.result.is_none());
}

fn app() -> (tempfile::TempDir, crate::app::App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::app::App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        crate::drafts::DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(
        0,
        Ok(crate::app::Response::Loaded(crate::demo::pull_request())),
    );
    let mut worker = crate::ci_worker::Worker::new(app.repo.clone(), "github.com".into());
    worker.drive(&mut app);
    app.open_ci(None).unwrap();
    worker.drive(&mut app);
    app.ci.select_job(None);
    app.web_summary.sources = vec![Source::Environment, Source::Chrome, Source::Comet];
    (dir, app)
}
fn key(app: &mut crate::app::App, code: crossterm::event::KeyCode) {
    app.key(crossterm::event::KeyEvent::new(
        code,
        crossterm::event::KeyModifiers::NONE,
    ));
}
fn render(
    app: &mut crate::app::App,
    terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
) -> crate::ui::Geometry {
    let mut geometry = Default::default();
    terminal
        .draw(|f| geometry = crate::ui::draw(f, app))
        .unwrap();
    geometry
}
fn rendered(terminal: &ratatui::Terminal<ratatui::backend::TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}

#[test]
fn environment_requires_initial_consent_then_permission_lasts_only_for_the_session() {
    use crossterm::event::KeyCode;
    for (width, height) in [(80, 24), (86, 29), (160, 48)] {
        let (_dir, mut app) = app();
        app.web_summary.environment_available = true;
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        key(&mut app, KeyCode::Char('s'));
        render(&mut app, &mut terminal);
        assert!(rendered(&terminal).contains("Allow GitHub web cookie?"));
        assert_eq!(
            app.web_summary.dialog.as_ref().unwrap().source(),
            Source::Environment
        );
        key(&mut app, KeyCode::Enter);
        assert!(app.web_summary.next.is_none());
        assert!(
            app.web_summary.dialog.as_ref().unwrap().fits,
            "{}",
            rendered(&terminal)
        );
        key(&mut app, KeyCode::Enter);
        assert!(app.web_summary.next.is_none());
        key(&mut app, KeyCode::Char('y'));
        assert!(app.web_summary.dialog.is_none());
        assert_eq!(
            app.web_summary.next.as_ref().unwrap().source,
            Source::Environment
        );
        app.web_summary.cancel();
        key(&mut app, KeyCode::Char('s'));
        assert!(
            app.web_summary.dialog.is_none(),
            "the session remembers permission"
        );
        assert!(app.web_summary.next.is_some());
        key(&mut app, KeyCode::Char('S'));
        render(&mut app, &mut terminal);
        assert!(app.web_summary.dialog.is_some());
        key(&mut app, KeyCode::Char('x'));
        assert!(app.web_summary.grant.is_none());
        assert!(app.web_summary.next.is_none());
        key(&mut app, KeyCode::Char('s'));
        assert!(app.web_summary.dialog.is_some());
        key(&mut app, KeyCode::Esc);
        assert!(app.web_summary.next.is_none());
    }
}

#[test]
fn native_permission_click_waits_for_release_and_rejects_drag_or_resized_target() {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    for case in 0..3 {
        let (_dir, mut app) = app();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(86, 29)).unwrap();
        key(&mut app, KeyCode::Char('s'));
        let mut geometry = render(&mut app, &mut terminal);
        let button = geometry
            .shortcuts
            .iter()
            .flatten()
            .find(|h| h.key.code == KeyCode::Char('y'))
            .unwrap()
            .area;
        let event = |kind| MouseEvent {
            kind,
            column: button.x,
            row: button.y,
            modifiers: KeyModifiers::NONE,
        };
        assert!(
            crate::selection::mouse(
                &mut app,
                geometry,
                event(MouseEventKind::Down(MouseButton::Left))
            )
            .is_none()
        );
        assert!(app.web_summary.grant.is_none() && app.web_summary.next.is_none());
        if case == 0 {
            crate::selection::mouse(
                &mut app,
                geometry,
                MouseEvent {
                    row: button.y - 1,
                    ..event(MouseEventKind::Drag(MouseButton::Left))
                },
            );
        } else if case == 1 {
            terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(86, 35)).unwrap();
            geometry = render(&mut app, &mut terminal);
        }
        assert!(
            crate::selection::mouse(
                &mut app,
                geometry,
                event(MouseEventKind::Up(MouseButton::Left))
            )
            .is_none()
        );
        if case < 2 {
            assert!(app.web_summary.grant.is_none() && app.web_summary.next.is_none());
            assert!(app.web_summary.dialog.is_some());
        } else {
            assert!(app.web_summary.grant.is_some() && app.web_summary.next.is_some());
            assert!(app.web_summary.dialog.is_none());
        }
    }
}

#[test]
fn one_page_disclosure_and_browser_selector_are_visible_styled_and_clickable() {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(86, 29)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    let geometry = render(&mut app, &mut terminal);
    assert!(
        app.web_summary.dialog.as_ref().unwrap().fits,
        "{}",
        rendered(&terminal)
    );
    for text in [
        "Chrome",
        "Comet",
        "WHY",
        "HOW",
        "WHAT",
        "USE",
        "RISK",
        "ENV",
        "on demand",
    ] {
        assert!(
            rendered(&terminal).contains(text),
            "{text}: {}",
            rendered(&terminal)
        );
    }
    assert!(!rendered(&terminal).contains("Safari"));
    assert!(!rendered(&terminal).contains("Brave"));
    let chrome = geometry.web_summary_sources[1].unwrap();
    let comet = geometry.web_summary_sources[2].unwrap();
    let cell = &terminal.backend().buffer()[(chrome.x, chrome.y)];
    assert_eq!(cell.bg, crate::theme::rgb(app.theme().fg));
    assert!(cell.modifier.contains(ratatui::style::Modifier::BOLD));
    assert_ne!(cell.bg, terminal.backend().buffer()[(comet.x, comet.y)].bg);
    crate::ui::mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: comet.x,
            row: comet.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(
        app.web_summary.dialog.as_ref().unwrap().source(),
        Source::Comet
    );
    assert!(app.web_summary.grant.is_none());
    key(&mut app, KeyCode::Right);
    assert_eq!(
        app.web_summary.dialog.as_ref().unwrap().source(),
        Source::Environment
    );
    key(&mut app, KeyCode::Left);
    assert_eq!(
        app.web_summary.dialog.as_ref().unwrap().source(),
        Source::Comet
    );
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(
        app.web_summary.grant.as_ref().unwrap().source,
        Source::Comet
    );
}

#[test]
fn small_terminal_cannot_approve_hidden_disclosure_and_resize_recovers() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    let mut small = ratatui::Terminal::new(ratatui::backend::TestBackend::new(55, 12)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    render(&mut app, &mut small);
    key(&mut app, KeyCode::Char('y'));
    key(&mut app, KeyCode::Char('Y'));
    assert!(app.web_summary.grant.is_none());
    assert!(app.web_summary.next.is_none());
    assert!(rendered(&small).contains("One-page permission"));
    let mut large = ratatui::Terminal::new(ratatui::backend::TestBackend::new(86, 29)).unwrap();
    render(&mut app, &mut large);
    assert!(app.web_summary.dialog.as_ref().unwrap().fits);
    assert!(app.web_summary.dialog.as_ref().unwrap().error.is_none());
    key(&mut app, KeyCode::Char('y'));
    assert!(app.web_summary.next.is_some());
}

#[test]
fn session_permission_does_not_silently_change_source_profile_account_or_repository() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 32)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('y'));
    let first = app.web_summary.next.clone().unwrap();
    let grant = app.web_summary.grant.clone().unwrap();
    let repo = app.repo.to_string();
    assert!(grant.allows(&repo, &first));
    let mut other_run = first.clone();
    other_run.target.run.id += 1;
    assert!(
        grant.allows(&repo, &other_run),
        "permission covers selected runs in this session"
    );
    assert!(!grant.allows("elsewhere/repo", &first));
    for changed in [
        Request {
            source: Source::Comet,
            ..first.clone()
        },
        Request {
            profile: "Profile 1".into(),
            ..first.clone()
        },
        Request {
            target: Target {
                account: "different".into(),
                ..first.target.clone()
            },
            ..first.clone()
        },
    ] {
        assert!(!grant.allows(&repo, &changed));
    }
    app.web_summary.cancel();
    key(&mut app, KeyCode::Char('S'));
    key(&mut app, KeyCode::Right);
    assert_eq!(app.web_summary.grant.as_ref(), Some(&grant));
    assert!(app.web_summary.next.is_none());
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('s'));
    assert_eq!(
        app.web_summary.next.as_ref().unwrap().source,
        Source::Chrome
    );
    app.web_summary.cancel();
    app.account = "different".into();
    key(&mut app, KeyCode::Char('s'));
    assert!(app.web_summary.dialog.is_some());
    assert!(app.web_summary.next.is_none());
    assert!(
        State::default().grant.is_none(),
        "permission never survives process state"
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn browser_inventory_uses_only_existing_roots_and_config_overrides() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let xdg = root.path().join("xdg");
    let chrome = root.path().join("chrome-config");
    assert_eq!(
        detection::detect("linux", &home, &xdg, &chrome),
        vec![Source::Environment]
    );
    for path in [
        xdg.join("google-chrome"), // shadowed by the explicit Chrome override
        xdg.join("comet"),
        home.join(".var/app/org.chromium.Chromium/config/chromium"),
        home.join("snap/brave/current/.config/BraveSoftware/Brave-Browser"),
    ] {
        std::fs::create_dir_all(path).unwrap();
    }
    assert_eq!(
        detection::detect("linux", &home, &xdg, &chrome),
        vec![
            Source::Environment,
            Source::Chromium,
            Source::Comet,
            Source::Brave
        ]
    );
    std::fs::create_dir_all(chrome.join("google-chrome-beta")).unwrap();
    assert!(detection::detect("linux", &home, &xdg, &chrome).contains(&Source::Chrome));
    assert_eq!(
        detection::detect("unsupported", &home, &xdg, &chrome),
        vec![Source::Environment]
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn macos_inventory_requires_installed_apps_not_leftover_browser_data() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let system = root.path().join("system-applications");
    let global = root.path().join("applications");
    let user = home.join("Applications");
    let locations = detection::Locations::new(Some(home.clone()), None, None)
        .with_application_dirs(vec![global.clone(), system.clone(), user.clone()]);
    let detect = || detection::detect_at("macos", &locations);
    // Reproduce retained/placeholder data for browsers the user does not have.
    for path in [
        "Google/Chrome",
        "Comet",
        "Microsoft Edge",
        "Microsoft Edge Beta",
        "Vivaldi",
        "Arc/User Data",
    ] {
        std::fs::create_dir_all(home.join("Library/Application Support").join(path)).unwrap();
    }
    assert_eq!(detect(), vec![Source::Environment]);
    std::fs::create_dir_all(global.join("Microsoft Edge.app")).unwrap();
    assert_eq!(
        detect(),
        vec![Source::Environment],
        "empty .app is not enough"
    );
    let install = |directory: &std::path::Path, name: &str| {
        let contents = directory.join(name).join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        // Detection only stats this fixture; it does not parse/read the plist.
        std::fs::write(contents.join("Info.plist"), b"synthetic bundle metadata").unwrap();
    };
    install(&global, "Google Chrome Beta.app");
    install(&user, "Comet.app");
    install(&system, "Safari.app");
    let expected = vec![
        Source::Environment,
        Source::Chrome,
        Source::Comet,
        Source::Safari,
    ];
    assert_eq!(detect(), expected);
    install(&global, "Arc.app");
    assert!(detect().contains(&Source::Arc));
    std::fs::remove_dir_all(global.join("Arc.app")).unwrap();
    assert_eq!(
        detect(),
        expected,
        "uninstall leaves data but hides the source"
    );
    let (_dir, mut app) = app();
    app.web_summary.sources = detect();
    key(&mut app, crossterm::event::KeyCode::Char('s'));
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    let geometry = render(&mut app, &mut terminal);
    assert_eq!(geometry.web_summary_sources.iter().flatten().count(), 4);
    let text = rendered(&terminal);
    for absent in ["Edge", "Vivaldi", "Arc"] {
        assert!(!text.contains(absent), "{text}");
    }
    assert!(app.web_summary.dialog.as_ref().unwrap().fits);
}

#[test]
fn demo_and_enterprise_reject_before_effects_and_results_preserve_read_position() {
    use crossterm::event::KeyCode;
    for host in ["github.com", "enterprise.example"] {
        let (_dir, mut app) = app();
        let mut worker = Worker::new(app.repo.clone(), host.into(), Environment::absent());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
        key(&mut app, KeyCode::Char('s'));
        key(&mut app, KeyCode::End);
        render(&mut app, &mut terminal);
        key(&mut app, KeyCode::Char('y'));
        let request = app.web_summary.pending.clone().unwrap();
        if host != "github.com" {
            app.demo = false;
        }
        worker.drive(&mut app);
        assert!(app.web_summary.pending.is_none());
        assert!(
            app.web_summary
                .error
                .as_ref()
                .unwrap()
                .1
                .contains(if host == "github.com" {
                    "Demo mode"
                } else {
                    "github.com only"
                })
        );
        app.web_summary.pending = Some(request.clone());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 12)).unwrap();
        let view = app.ci.view.as_mut().unwrap();
        view.scroll.top = 3;
        view.tree_focus = false;
        assert!(app.web_summary.receive(
            request,
            Ok(vec![Summary {
                check: 77,
                name: "build".into(),
                markdown: "# runtime marker\n\nDetails\n\n".repeat(80),
            }])
        ));
        app.ci.revision += 1;
        render(&mut app, &mut terminal);
        assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, 3);
        assert!(!app.ci.view.as_ref().unwrap().tree_focus);
        key(&mut app, KeyCode::Char('G'));
        render(&mut app, &mut terminal);
        assert!(
            rendered(&terminal).contains("Details"),
            "{}",
            rendered(&terminal)
        );
    }
}

#[test]
fn refreshing_cached_markdown_keeps_the_visible_text_and_other_target_error_is_not_empty() {
    let (_dir, mut app) = app();
    let target = app.web_summary_target().unwrap();
    let summaries = vec![Summary {
        check: 77,
        name: "build".into(),
        markdown: (0..100)
            .map(|i| format!("visible sentinel {i}\n\n"))
            .collect(),
    }];
    app.web_summary.result = Some((target.clone(), summaries.clone()));
    app.ci.revision += 1;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 24)).unwrap();
    render(&mut app, &mut terminal);
    app.ci.view.as_mut().unwrap().scroll.top = 81; // includes the authored s/S action row
    app.ci.view.as_mut().unwrap().tree_focus = false;
    let geometry = render(&mut app, &mut terminal);
    let top = |t: &ratatui::Terminal<ratatui::backend::TestBackend>| {
        (geometry.ci_content.x..geometry.ci_content.right())
            .map(|x| t.backend().buffer()[(x, geometry.ci_content.y)].symbol())
            .collect::<String>()
    };
    let before = top(&terminal);
    assert!(before.contains("sentinel"), "{before}");
    let request = Request {
        mode: ReadMode::OnDemand,
        target: target.clone(),
        source: Source::Chrome,
        profile: "Default".into(),
        serial: 9,
    };
    app.web_summary.pending = Some(request.clone());
    app.ci.revision += 1;
    render(&mut app, &mut terminal);
    assert_eq!(top(&terminal), before);
    app.web_summary.receive(
        request.clone(),
        Err("A long failing source explanation. ".repeat(20)),
    );
    app.ci.revision += 1;
    render(&mut app, &mut terminal);
    assert_eq!(top(&terminal), before);
    app.web_summary.pending = Some(request.clone());
    let mut changed = summaries;
    changed[0]
        .markdown
        .insert_str(0, "New content inserted above the current reader.\n\n");
    app.web_summary.receive(request, Ok(changed));
    app.ci.revision += 1;
    render(&mut app, &mut terminal);
    assert_eq!(top(&terminal), before);
    let mut other = target;
    other.run.id += 1;
    app.web_summary.result = None;
    app.web_summary.error = Some((other, "another run's failure".into()));
    app.ci.revision += 1;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(180, 48)).unwrap();
    render(&mut app, &mut terminal);
    assert!(rendered(&terminal).contains("Not read."));
    assert!(!rendered(&terminal).contains("another run's failure"));
}

#[test]
fn modal_owns_mouse_keyboard_paste_and_rejects_stale_consent_target() {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    let old_target = app.ci.view.as_ref().unwrap().run;
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('p'));
    key(&mut app, KeyCode::Char('y'));
    assert!(
        app.web_summary
            .dialog
            .as_ref()
            .unwrap()
            .profile
            .ends_with('y')
    );
    assert!(app.web_summary.next.is_none());
    app.paste("do not deliver to background editor");
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::End);
    let geometry = render(&mut app, &mut terminal);
    let hit = geometry
        .shortcuts
        .iter()
        .flatten()
        .find(|h| h.key.code == KeyCode::Char('y'))
        .unwrap()
        .area;
    // Keyboard changes invalidate an old click geometry even within the modal.
    key(&mut app, KeyCode::Left);
    crate::ui::mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: hit.x,
            row: hit.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert!(app.web_summary.next.is_none());
    assert_eq!(app.ci.view.as_ref().unwrap().run, old_target);
    app.ci.view.as_mut().unwrap().run.as_mut().unwrap().attempt += 1;
    key(&mut app, KeyCode::Char('y'));
    assert!(
        app.web_summary
            .dialog
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("changed")
    );
    assert!(app.web_summary.next.is_none());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn only_exact_unambiguous_unexpired_secure_github_session_is_selected() {
    use rookie_cookies::enums::Cookie;
    let cookie = Cookie {
        domain: ".github.com".into(),
        path: "/".into(),
        secure: true,
        expires: None,
        name: "user_session".into(),
        value: "synthetic-session".into(),
        http_only: true,
        same_site: 1,
    };
    assert_eq!(
        &**browser::select(vec![cookie.clone()]).unwrap(),
        "synthetic-session"
    );
    for invalid in [
        Cookie {
            domain: "github.com.evil.test".into(),
            ..cookie.clone()
        },
        Cookie {
            domain: "sub.github.com".into(),
            ..cookie.clone()
        },
        Cookie {
            name: "other".into(),
            ..cookie.clone()
        },
        Cookie {
            secure: false,
            ..cookie.clone()
        },
        Cookie {
            path: "/other".into(),
            ..cookie.clone()
        },
        Cookie {
            expires: Some(1),
            ..cookie.clone()
        },
    ] {
        assert!(browser::select(vec![invalid]).is_err());
    }
    assert!(
        browser::select(vec![
            cookie.clone(),
            Cookie {
                value: "different-synthetic".into(),
                ..cookie
            }
        ])
        .is_err()
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn inventory_and_comet_import_share_empty_relative_and_home_absent_semantics() {
    use std::path::PathBuf;
    let empty = PathBuf::new();
    let locations = detection::Locations::new(
        Some("/example/home".into()),
        Some(empty.clone()),
        Some(empty),
    );
    assert_eq!(
        locations.comet_root("linux").unwrap(),
        PathBuf::from("/example/home/.config/comet")
    );
    let relative = detection::Locations::new(
        None,
        Some("relative".into()),
        Some("chrome-relative".into()),
    );
    assert_eq!(
        relative.comet_root("linux").unwrap(),
        PathBuf::from("relative/comet")
    );
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("google-chrome")).unwrap();
    std::fs::create_dir_all(root.path().join("comet")).unwrap();
    let without_home = detection::Locations::new(None, Some(root.path().into()), None);
    assert_eq!(
        detection::detect_at("linux", &without_home),
        vec![Source::Environment, Source::Chrome, Source::Comet]
    );
}

#[test]
fn all_browser_choices_fit_one_page_at_80_by_24_and_hover_is_not_selection() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    app.web_summary.sources = Source::candidates("macos");
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    for index in 0..app.web_summary.sources.len() {
        app.select_web_summary_source(index);
        let geometry = render(&mut app, &mut terminal);
        assert!(
            app.web_summary.dialog.as_ref().unwrap().fits,
            "source {index}: {}",
            rendered(&terminal)
        );
        assert_eq!(
            geometry.web_summary_sources.iter().flatten().count(),
            app.web_summary.sources.len()
        );
        for key in ['y', 'Y'] {
            let hit = geometry
                .shortcuts
                .iter()
                .flatten()
                .find(|h| h.key.code == KeyCode::Char(key))
                .unwrap();
            assert!(hit.area.right() < 80);
            assert!(
                terminal.backend().buffer()[(hit.area.x, hit.area.y)]
                    .modifier
                    .contains(ratatui::style::Modifier::BOLD)
            );
        }
        let selected = geometry.web_summary_sources[index].unwrap();
        let other =
            geometry.web_summary_sources[(index + 1) % app.web_summary.sources.len()].unwrap();
        app.pointer = Some((other.x, other.y));
        render(&mut app, &mut terminal);
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(selected.x, selected.y)].symbol(), "›");
        assert_ne!(
            buffer[(selected.x, selected.y)].bg,
            buffer[(other.x, other.y)].bg
        );
    }
}

fn prefetch_grant() -> Grant {
    Grant {
        repo: "owner/repo".into(),
        account: "tester".into(),
        source: Source::Comet,
        profile: "Default".into(),
        mode: ReadMode::Prefetch,
    }
}

#[test]
fn prefetch_is_explicit_once_per_cached_run_and_restores_snapshots() {
    let mut state = State::default();
    let a = target();
    assert!(!state.plan("owner/repo", Some(&a), false));
    state.authorize(Grant {
        mode: ReadMode::OnDemand,
        ..prefetch_grant()
    });
    assert!(!state.plan("owner/repo", Some(&a), false));
    state.authorize(prefetch_grant());
    assert!(!state.plan("owner/repo", Some(&a), true));
    assert!(!state.plan("elsewhere/repo", Some(&a), false));
    let wrong_account = Target {
        account: "different".into(),
        ..a.clone()
    };
    assert!(!state.plan("owner/repo", Some(&wrong_account), false));
    assert!(state.plan("owner/repo", Some(&a), false));
    let request = state.pending.clone().unwrap();
    assert_eq!(request.mode, ReadMode::Prefetch);
    assert!(state.grant.as_ref().unwrap().allows("owner/repo", &request));
    let rows = vec![Summary {
        check: 77,
        name: "build".into(),
        markdown: "snapshot A".into(),
    }];
    state.receive(request, Ok(rows.clone()));
    let serial = state.serial;
    for _ in 0..10 {
        state.plan("owner/repo", Some(&a), false);
    }
    assert_eq!(serial, state.serial, "no summary polling");
    let b = Target {
        run: ci::RunKey { id: 43, attempt: 1 },
        ..a.clone()
    };
    state.plan("owner/repo", Some(&b), false);
    state.receive(state.pending.clone().unwrap(), Ok(vec![]));
    state.plan("owner/repo", Some(&a), false);
    assert!(state.pending.is_none());
    assert_eq!(state.result, Some((a.clone(), rows)));
    let mut updated_jobs = a;
    updated_jobs.jobs.push((78, "newly enumerated job".into()));
    state.plan("owner/repo", Some(&updated_jobs), false);
    assert!(
        state.pending.is_none(),
        "metadata changes are not a cookie polling trigger"
    );
    assert!(
        state.result.is_none(),
        "changed job membership invalidates cached presentation"
    );
    assert!(state.error.as_ref().unwrap().1.contains("Job list changed"));
}

#[test]
fn prefetch_failures_cancellation_revoke_and_mode_changes_do_not_retry() {
    let mut state = State::default();
    state.authorize(prefetch_grant());
    let a = target();
    state.plan("owner/repo", Some(&a), false);
    let first = state.pending.clone().unwrap();
    state.receive(first, Err("fixture error".into()));
    let serial = state.serial;
    state.plan("owner/repo", Some(&a), false);
    assert_eq!(state.serial, serial);
    // A different attempt is a distinct authorized visit.
    let b = Target {
        run: ci::RunKey {
            attempt: 3,
            ..a.run
        },
        ..a.clone()
    };
    state.plan("owner/repo", Some(&b), false);
    let cancelled = state.pending.clone().unwrap();
    state.cancel();
    state.plan("owner/repo", Some(&b), false);
    assert!(state.pending.is_none());
    assert!(!state.receive(cancelled, Ok(vec![])));
    state.plan("owner/repo", Some(&a), false);
    assert_eq!(state.error, Some((a.clone(), "fixture error".into())));
    state.authorize(Grant {
        mode: ReadMode::OnDemand,
        ..prefetch_grant()
    });
    state.plan("owner/repo", Some(&a), false);
    assert!(state.pending.is_none());
    let request = Request {
        target: a.clone(),
        source: Source::Comet,
        profile: "Default".into(),
        serial: 0,
        mode: ReadMode::Prefetch,
    };
    assert!(!state.grant.as_ref().unwrap().allows("owner/repo", &request));
    state.grant = None;
    state.plan("owner/repo", Some(&a), false);
    assert!(state.pending.is_none());
}

#[test]
fn prefetch_history_is_bounded_and_lru_without_persistent_permission() {
    let mut state = State::default();
    state.authorize(prefetch_grant());
    for id in 0..10 {
        let t = Target {
            run: ci::RunKey { id, attempt: 1 },
            ..target()
        };
        state.plan("owner/repo", Some(&t), false);
        state.receive(state.pending.clone().unwrap(), Ok(vec![]));
        assert!(state.snapshots.len() <= 8);
    }
    assert_eq!(state.snapshots.front().unwrap().target.run.id, 2);
    let t = Target {
        run: ci::RunKey { id: 2, attempt: 1 },
        ..target()
    };
    state.plan("owner/repo", Some(&t), false);
    assert!(state.pending.is_none());
    assert_eq!(state.snapshots.back().unwrap().target.run.id, 2);
    let old = Target {
        run: ci::RunKey { id: 0, attempt: 1 },
        ..target()
    };
    state.plan("owner/repo", Some(&old), false);
    assert!(
        state.pending.is_none(),
        "eviction must not retry a previously attempted run"
    );
    assert_eq!(state.snapshots.front().unwrap().target.run.id, 3);
    assert!(State::default().grant.is_none());
}

#[test]
fn prefetch_history_survives_generation_changes_eviction_and_has_a_hard_limit() {
    let mut state = State::default();
    state.authorize(prefetch_grant());
    for id in 0..64 {
        let t = Target {
            run: ci::RunKey { id, attempt: 1 },
            ..target()
        };
        state.plan("owner/repo", Some(&t), false);
        if id == 0 {
            state.cancel();
        } else {
            state.receive(state.pending.clone().unwrap(), Ok(vec![]));
        }
    }
    let mut cancelled = target();
    cancelled.run = ci::RunKey { id: 0, attempt: 1 };
    cancelled.context.generation += 100;
    state.plan("owner/repo", Some(&cancelled), false);
    assert!(
        state.pending.is_none(),
        "refresh and content eviction cannot reimport after cancellation"
    );
    let mut new = cancelled.clone();
    new.run.id = 64;
    state.plan("owner/repo", Some(&new), false);
    assert!(state.pending.is_none());
    assert!(state.error.as_ref().unwrap().1.contains("paused after 64"));
    assert_eq!(state.visits.len(), 64);
    state.authorize(prefetch_grant());
    state.plan("owner/repo", Some(&new), false);
    assert!(
        state.pending.is_some(),
        "only renewed permission resets the automatic budget"
    );
}

#[test]
fn snapshot_keeps_original_provenance_across_ui_generation_changes() {
    let mut state = State::default();
    state.authorize(prefetch_grant());
    let original = target();
    state.plan("owner/repo", Some(&original), false);
    state.receive(state.pending.clone().unwrap(), Ok(vec![]));
    let mut current = original.clone();
    current.context.generation += 1;
    state.plan("owner/repo", Some(&current), false);
    assert!(state.pending.is_none());
    assert_eq!(state.result.as_ref().unwrap().0, original);
    assert!(state.result.as_ref().unwrap().0.matches_snapshot(&current));
    current.context.head = "different head".into();
    state.plan("owner/repo", Some(&current), false);
    assert!(state.pending.is_some());
}

#[test]
fn incomplete_detail_refresh_holds_new_reads_without_cancelling_valid_permission() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('Y'));
    let pending = app.web_summary.pending.clone().unwrap();
    app.ci
        .detail
        .as_mut()
        .unwrap()
        .warnings
        .push("Loading jobs; final attempt verification pending".into());
    assert!(app.web_summary_target().is_none());
    assert_eq!(
        app.web_summary_display_target(),
        Some(pending.target.clone())
    );
    let mut worker = Worker::new(app.repo.clone(), "github.com".into(), Environment::absent());
    for _ in 0..3 {
        worker.drive(&mut app);
    }
    assert_eq!(app.web_summary.pending.as_ref(), Some(&pending));
    assert!(
        app.web_summary.next.is_some(),
        "new launches wait for final validated detail"
    );
    app.ci.detail.as_mut().unwrap().warnings.clear();
    worker.drive(&mut app);
    assert!(app.web_summary.pending.is_none());
    assert!(
        app.web_summary
            .error
            .as_ref()
            .unwrap()
            .1
            .contains("Demo mode")
    );
    // A real selection loss still cancels immediately.
    app.web_summary
        .begin(pending.target, pending.source, pending.profile);
    app.ci.view = None;
    worker.drive(&mut app);
    assert!(app.web_summary.pending.is_none());
    assert!(app.web_summary.next.is_none());
}

#[test]
fn settings_can_revoke_during_partial_detail_but_cannot_approve_a_new_read() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('Y'));
    let pending = app.web_summary.pending.clone().unwrap();
    app.ci
        .detail
        .as_mut()
        .unwrap()
        .warnings
        .push("Loading jobs".into());
    key(&mut app, KeyCode::Char('S'));
    render(&mut app, &mut terminal);
    assert!(app.web_summary.dialog.is_some());
    key(&mut app, KeyCode::Char('Y'));
    assert_eq!(app.web_summary.pending.as_ref(), Some(&pending));
    key(&mut app, KeyCode::Char('x'));
    assert!(app.web_summary.grant.is_none());
    assert!(app.web_summary.pending.is_none());
    assert!(!app.web_summary.receive(pending, Ok(vec![])));
}

#[test]
fn worker_rejects_automatic_request_under_on_demand_grant_before_credentials() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    app.web_summary.environment_available = true;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('y'));
    let mut forged = app.web_summary.pending.clone().unwrap();
    assert_eq!(forged.source, Source::Environment);
    forged.mode = ReadMode::Prefetch;
    app.web_summary.pending = Some(forged.clone());
    app.web_summary.next = Some(forged);
    // Even a broken gate can only obtain an absent synthetic ENV, never a store.
    app.demo = false;
    let mut worker = Worker::new(app.repo.clone(), "github.com".into(), Environment::absent());
    worker.drive(&mut app);
    assert!(
        app.web_summary
            .error
            .as_ref()
            .unwrap()
            .1
            .contains("Session permission changed")
    );
    assert!(app.web_summary.pending.is_none());
}

#[test]
fn uppercase_y_and_mouse_opt_in_prefetch_and_job_settings_can_downgrade() {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    let geometry = render(&mut app, &mut terminal);
    let hit = geometry
        .shortcuts
        .iter()
        .flatten()
        .find(|h| h.key.code == KeyCode::Char('Y'))
        .unwrap()
        .area;
    crate::ui::mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: hit.x,
            row: hit.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(
        app.web_summary.grant.as_ref().unwrap().mode,
        ReadMode::Prefetch
    );
    app.web_summary
        .receive(app.web_summary.pending.clone().unwrap(), Ok(vec![]));
    // Visit a different run while reading one of its jobs, without pressing s.
    let detail = app.ci.detail.as_mut().unwrap();
    detail.run.key.id += 100;
    for job in &mut detail.jobs {
        job.key.run = detail.run.key;
    }
    let job = detail.jobs[0].key;
    let view = app.ci.view.as_mut().unwrap();
    view.run = Some(detail.run.key);
    view.job = Some(job);
    view.scroll.top = 3;
    view.tree_focus = false;
    let target = app.web_summary_target().unwrap();
    app.web_summary
        .plan(&app.repo.to_string(), Some(&target), false);
    assert_eq!(
        app.web_summary.pending.as_ref().unwrap().mode,
        ReadMode::Prefetch
    );
    assert_eq!(app.ci.view.as_ref().unwrap().job, Some(job));
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, 3);
    key(&mut app, KeyCode::Char('S'));
    render(&mut app, &mut terminal);
    assert!(rendered(&terminal).contains("prefetch ON"));
    let stale = app.web_summary.pending.clone().unwrap();
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(
        app.web_summary.grant.as_ref().unwrap().mode,
        ReadMode::OnDemand
    );
    assert!(!app.web_summary.receive(stale, Ok(vec![])));
    let mut worker = Worker::new(app.repo.clone(), "github.com".into(), Environment::absent());
    worker.drive(&mut app);
    assert!(
        app.web_summary
            .error
            .as_ref()
            .unwrap()
            .1
            .contains("Demo mode")
    );
    let serial = app.web_summary.serial;
    worker.drive(&mut app);
    assert_eq!(app.web_summary.serial, serial);
}

#[test]
fn authored_summary_shortcut_is_keycapped_and_clickable_in_the_body() {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(160, 48)).unwrap();
    let geometry = render(&mut app, &mut terminal);
    let hit = geometry
        .shortcuts
        .iter()
        .flatten()
        .find(|h| {
            h.key.code == KeyCode::Char('s')
                && geometry.ci_content.contains((h.area.x, h.area.y).into())
        })
        .unwrap();
    let cell = &terminal.backend().buffer()[(hit.area.x, hit.area.y)];
    assert!(cell.modifier.contains(ratatui::style::Modifier::BOLD));
    assert_ne!(cell.bg, crate::theme::rgb(app.theme().bg));
    let area = hit.area;
    crate::ui::mouse(
        &mut app,
        geometry,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: area.x,
            row: area.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert!(app.web_summary.dialog.is_some());
}

#[test]
fn worker_refuses_unapproved_or_retargeted_session_requests_before_effects() {
    use crossterm::event::KeyCode;
    let (_dir, mut app) = app();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 32)).unwrap();
    key(&mut app, KeyCode::Char('s'));
    render(&mut app, &mut terminal);
    key(&mut app, KeyCode::Char('y'));
    let mut forged = app.web_summary.next.clone().unwrap();
    forged.source = Source::Comet;
    app.web_summary.next = Some(forged.clone());
    app.web_summary.pending = Some(forged.clone());
    let mut worker = Worker::new(app.repo.clone(), "github.com".into(), Environment::absent());
    worker.drive(&mut app);
    assert!(
        app.web_summary
            .error
            .as_ref()
            .unwrap()
            .1
            .contains("permission changed")
    );
    app.web_summary.grant = None;
    app.web_summary.next = Some(forged.clone());
    app.web_summary.pending = Some(forged);
    worker.drive(&mut app);
    assert!(
        app.web_summary
            .error
            .as_ref()
            .unwrap()
            .1
            .contains("permission changed")
    );
    assert!(app.web_summary.pending.is_none());
}

#[test]
fn missing_duplicate_and_wrong_job_markup_is_not_reported_as_empty() {
    let repo = "owner/repo".parse().unwrap();
    let wrap = |body| {
        format!(r#"<meta name="user-login" content="tester"><job-summaries>{body}</job-summaries>"#)
    };
    assert!(
        reader::discover(&repo, &target(), &wrap(""))
            .unwrap()
            .is_empty()
    );
    for body in [
        r#"<job-summary id="summary-77"></job-summary>"#,
        r#"<job-summary id="summary-77"><a href="/bad/summary_raw">Raw</a></job-summary>"#,
        r#"<job-summary id="summary-77"><a href="/owner/repo/actions/runs/42/jobs/999/summary_raw">Raw</a><a href="/owner/repo/actions/runs/42/jobs/999/summary_raw">Duplicate</a></job-summary>"#,
    ] {
        assert!(reader::discover(&repo, &target(), &wrap(body)).is_err());
    }
}

#[test]
fn destination_transfer_preserves_session_budget_and_cache_without_old_requests() {
    let repo = "owner/repo".parse().unwrap();
    let mut state = State::default();
    state.authorize(Grant {
        repo: "owner/repo".into(),
        account: "tester".into(),
        source: Source::Environment,
        profile: String::new(),
        mode: ReadMode::Prefetch,
    });
    let mut visible = target();
    for run in 1..=64 {
        visible.run.id = run;
        state.plan("owner/repo", Some(&visible), false);
        let request = state.next.take().unwrap();
        assert!(state.receive(request, Ok(vec![])));
    }
    let old_serial = state.serial;
    let mut next = state.take_for_navigation(&repo, &repo);
    assert_eq!(next.visits.len(), 64);
    assert_eq!(next.snapshots.len(), 8);
    assert!(next.grant.is_some() && next.pending.is_none() && next.next.is_none());
    assert!(next.serial > old_serial);
    visible.context.generation += 1;
    next.plan("owner/repo", Some(&visible), false);
    assert!(next.result.is_some(), "qualified snapshot remains readable");
    visible.run.id = 1000;
    next.plan("owner/repo", Some(&visible), false);
    assert!(next.next.is_none() && next.pending.is_none());
    assert!(next.error.as_ref().unwrap().1.contains("64 run visits"));
    let other = next.take_for_navigation(&repo, &"owner/other".parse().unwrap());
    assert!(other.grant.is_none() && other.visits.is_empty() && other.snapshots.is_empty());

    let mut pending = State::default();
    pending.begin(target(), Source::Environment, String::new());
    let late = pending.next.take().unwrap();
    let mut transferred = pending.take_for_navigation(&repo, &repo);
    assert!(transferred.pending.is_none() && transferred.next.is_none());
    assert!(!transferred.receive(late, Ok(vec![])));
    assert!(transferred.result.is_none());
}
