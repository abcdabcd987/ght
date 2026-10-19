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
fn consent_is_required_even_for_environment_and_not_enter_or_profile_text() {
    use crossterm::event::KeyCode;
    for (width, height) in [(55, 12), (86, 29), (160, 48)] {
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
        key(&mut app, KeyCode::Char('y'));
        assert!(app.web_summary.next.is_none());
        key(&mut app, KeyCode::End);
        render(&mut app, &mut terminal);
        assert!(app.web_summary.dialog.as_ref().unwrap().read_to_end);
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
            app.web_summary.dialog.is_some(),
            "there is no remembered consent"
        );
        key(&mut app, KeyCode::Esc);
        assert!(app.web_summary.next.is_none());
    }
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
    app.ci.view.as_mut().unwrap().scroll.top = 80;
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
