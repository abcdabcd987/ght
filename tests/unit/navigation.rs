use super::*;
use crate::{
    app::{App, Effect, Response},
    drafts::DraftStore,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> Option<Effect> {
    app.key(KeyEvent::new(code, modifiers))
}
fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(crate::demo::pull_request())));
    (dir, app)
}
fn navigate(app: &mut App, value: &str) -> (u64, Effect) {
    key(app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    assert!(app.navigation.dialog.is_some());
    app.paste(value);
    let effect = key(app, KeyCode::Enter, KeyModifiers::NONE).unwrap();
    let generation = app.begin(&effect);
    (generation, effect)
}
#[test]
fn typed_addresses_route_internally_or_explicitly_to_browser() {
    let repo = "example/demo".parse().unwrap();
    for input in [
        "42",
        "#42",
        "example/demo#42",
        "https://github.com/example/demo/pull/42/files",
    ] {
        assert!(matches!(
            Destination::parse(input, &repo).unwrap(),
            Destination::Internal(Target { pr: Some(42), .. })
        ));
    }
    for input in [
        "example/other",
        "https://github.com/example/other",
        "https://github.com/example/other/",
    ] {
        assert!(matches!(
            Destination::parse(input, &repo).unwrap(),
            Destination::Internal(Target {
                pr: None,
                actions: None,
                ..
            })
        ));
    }
    assert!(matches!(
        Destination::parse(
            "https://github.com/example/demo/actions/runs/100/job/10021",
            &repo
        )
        .unwrap(),
        Destination::Internal(Target {
            actions: Some(_),
            ..
        })
    ));
    for url in [
        "https://example.org/path?q=x",
        "https://github.com/example/demo/issues/7",
        "http://example.org",
        "https://github.com/example/demo/actions/runs/100/job/10021#step:4:10",
        "https://github.com/example/demo/pull/42#discussion_r123",
    ] {
        let destination = Destination::parse(url, &repo).unwrap();
        assert!(matches!(destination, Destination::Browser(_)));
        assert!(destination.label().contains("browser"));
    }
    for invalid in [
        "",
        "#0",
        "#bad",
        "##42",
        "javascript:alert(1)",
        "file:///tmp/a",
        "https://user:secret@example.org",
        "https://github.com/a/b/actions/runs/0",
        "a/b#1\n#2",
    ] {
        assert!(Destination::parse(invalid, &repo).is_err(), "{invalid}");
    }
}

#[test]
fn history_uses_actual_list_pr_and_job_not_the_initial_route() {
    let (_dir, mut app) = fixture();
    app.navigation.current = Some(Target {
        repo: app.repo.clone(),
        pr: Some(42),
        actions: None,
    });
    app.receive(
        app.generation,
        Ok(Response::Loaded(crate::demo::pull_request_at(
            &app.repo, 41,
        ))),
    );
    let (generation, effect) = navigate(&mut app, "#43");
    app.receive(generation, Ok(app.demo_response(&effect).unwrap()));
    assert_eq!(app.navigation.history.last().unwrap().pr, Some(41));
    let (run, job) = crate::demo::ci_entry(crate::domain::ActionsTarget {
        run: 100,
        attempt: None,
        job: Some(10021),
        pr_hint: None,
    })
    .unwrap();
    app.open_ci_entry(run, job);
    let view = app.ci.view.as_mut().unwrap();
    view.run = Some(crate::ci::RunKey { id: 99, attempt: 1 });
    view.job = Some(crate::ci::JobKey {
        run: view.run.unwrap(),
        id: 9911,
    });
    let (generation, effect) = navigate(&mut app, "#44");
    app.receive(generation, Ok(app.demo_response(&effect).unwrap()));
    let last = app.navigation.history.last().unwrap();
    assert_eq!(last.pr, None);
    assert_eq!(last.actions.unwrap().run, 99);
    assert_eq!(last.actions.unwrap().job, Some(9911));
}

#[test]
fn interrupted_progressive_read_becomes_truthful_retry_not_a_permanent_spinner() {
    for cancel in [false, true] {
        let (_dir, mut app) = fixture();
        let load = app.begin(&Effect::Load(41));
        let mut header = crate::demo::pull_request_at(&app.repo, 41);
        header.files.clear();
        header.discussion.clear();
        header.discussion_state = crate::domain::DiscussionState::Loading;
        app.receive(load, Ok(Response::Header(header)));
        assert!(app.diff_pending && app.busy);
        let (generation, _) = navigate(&mut app, "#44");
        if cancel {
            key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        } else {
            app.receive(generation, Err("Unavailable".into()));
            key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        }
        assert!(!app.busy);
        let retained = app.pr.as_ref().unwrap();
        assert_eq!(retained.summary.number, 41);
        assert_eq!(
            retained.discussion_state,
            crate::domain::DiscussionState::Partial
        );
        assert!(
            retained
                .warnings
                .iter()
                .any(|w| w.contains("Ctrl+r retries"))
        );
        assert!(
            app.diff_pending,
            "unvalidated data must not become commentable"
        );
        assert!(matches!(
            key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL),
            Some(Effect::Load(41))
        ));
    }
}

#[test]
fn failed_context_install_rejects_queued_diff_even_for_same_pr_number() {
    let (dir, mut app) = fixture();
    let (generation, effect) = navigate(&mut app, "example/other#42");
    std::fs::remove_dir_all(dir.path()).unwrap();
    std::fs::write(dir.path(), "not a profile directory").unwrap();
    app.receive(generation, Ok(app.demo_response(&effect).unwrap()));
    assert!(app.generation > generation);
    let mut late = crate::demo::pull_request_at(&"example/other".parse().unwrap(), 42);
    late.summary.title = "MUST NOT INSTALL".into();
    app.receive(generation, Ok(Response::Loaded(late)));
    assert_eq!(app.repo.to_string(), "example/demo");
    assert_ne!(app.pr.as_ref().unwrap().summary.title, "MUST NOT INSTALL");
    std::fs::remove_file(dir.path()).unwrap();
}

#[test]
fn stack_receipts_are_qualified_and_refresh_preserves_readable_selection() {
    use crate::stack::{Owner, State};
    let owner = Owner {
        repo: "example/demo".parse().unwrap(),
        pr: 42,
        generation: 8,
    };
    let mut state = State {
        owner: Some(owner.clone()),
        serial: 3,
        loading: true,
        ..Default::default()
    };
    for bad in [
        Owner {
            repo: "example/other".parse().unwrap(),
            ..owner.clone()
        },
        Owner {
            pr: 41,
            ..owner.clone()
        },
        Owner {
            generation: 7,
            ..owner.clone()
        },
    ] {
        state.receive(&bad, 3, Ok(crate::stack::demo(42)));
        assert!(!state.loaded && state.data.is_none() && state.loading);
    }
    state.receive(&owner, 2, Err("stale".into()));
    assert!(state.error.is_none());
    state.receive(&owner, 3, Ok(crate::stack::demo(42)));
    state.selected = 5;
    assert_eq!(
        state.data.as_ref().unwrap().members[state.selected].number,
        40
    );
    state.receive(&owner, 3, Err("offline".into()));
    assert_eq!(
        state.data.as_ref().unwrap().members[state.selected].number,
        40
    );
    let mut reordered = crate::stack::demo(42).unwrap();
    reordered.members.reverse();
    state.receive(&owner, 3, Ok(Some(reordered)));
    assert_eq!(
        state.data.as_ref().unwrap().members[state.selected].number,
        40
    );
    assert!(state.error.is_none());
}

#[test]
fn modal_background_clicks_are_inert_and_stack_drag_never_navigates() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use ratatui::{Terminal, backend::TestBackend};
    for (width, height) in [(55, 12), (80, 24)] {
        let (_dir, mut app) = fixture();
        let mut worker = crate::stack_worker::Worker::new("github.com".into());
        worker.drive(&mut app);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut geometry = crate::ui::Geometry::default();
        key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
        app.paste("example/other#42");
        terminal
            .draw(|f| geometry = crate::ui::draw(f, &mut app))
            .unwrap();
        assert!(
            geometry
                .shortcuts
                .iter()
                .flatten()
                .all(|h| geometry.navigation.contains(h.area.as_position()))
        );
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Up(MouseButton::Left),
        ] {
            assert!(
                crate::selection::mouse(
                    &mut app,
                    geometry,
                    MouseEvent {
                        kind,
                        column: width - 4,
                        row: 0,
                        modifiers: KeyModifiers::NONE,
                    }
                )
                .is_none()
            );
        }
        assert_eq!(
            app.navigation.dialog.as_ref().unwrap().text.lines(),
            &["example/other#42"]
        );
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
        terminal
            .draw(|f| geometry = crate::ui::draw(f, &mut app))
            .unwrap();
        let (row, _) = geometry.stack_items.iter().flatten().next().unwrap();
        let row = *row;
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Drag(MouseButton::Left),
            MouseEventKind::Up(MouseButton::Left),
        ] {
            assert!(
                crate::selection::mouse(
                    &mut app,
                    geometry,
                    MouseEvent {
                        kind,
                        column: row.x + 2,
                        row: row.y + u16::from(kind != MouseEventKind::Down(MouseButton::Left)),
                        modifiers: KeyModifiers::NONE,
                    }
                )
                .is_none()
            );
        }
        assert!(app.stack.popup && app.navigation.pending.is_none());
        // Cached coordinates cannot commit after the stack membership generation changes.
        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: row.x + 2,
            row: row.y,
            modifiers: KeyModifiers::NONE,
        };
        crate::selection::mouse(&mut app, geometry, event);
        app.stack.serial += 1;
        assert!(
            crate::selection::mouse(
                &mut app,
                geometry,
                MouseEvent {
                    kind: MouseEventKind::Up(MouseButton::Left),
                    ..event
                }
            )
            .is_none()
        );
        assert!(app.navigation.pending.is_none());
    }
}

#[test]
fn relative_navigation_keeps_host_but_explicit_url_cannot_redirect() {
    let (_dir, mut app) = fixture();
    app.navigation.url_transport = false;
    let (_, _) = navigate(&mut app, "#43");
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    app.paste("https://github.com/example/demo/pull/43");
    assert!(key(&mut app, KeyCode::Enter, KeyModifiers::NONE).is_none());
    assert!(app.navigation.pending.is_none());
    assert!(
        app.navigation
            .dialog
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("GH_HOST")
    );
}

#[test]
fn same_repo_keeps_web_policy_cross_repo_resets_it_and_uncertain_journals_survive_return() {
    use crate::conversation::{Action, Journal};
    use crate::drafts::SubmissionState;
    use crate::web_summary::{Grant, ReadMode, Source};
    let (dir, mut app) = fixture();
    let store = DraftStore::new(dir.path().into()).unwrap();
    store.load(&app.repo, 42).unwrap();
    app.draft.as_mut().unwrap().submission = SubmissionState::Uncertain {
        payload: serde_json::json!({"head": "frozen"}),
        message: "Receipt not known".into(),
    };
    store
        .save(&app.repo, 42, app.draft.as_ref().unwrap())
        .unwrap();
    let mut book = crate::conversation::Book::load(&store, &app.repo, 42, &app.account).unwrap();
    let operation = book
        .prepare(Action::Resolve {
            thread_id: "PRRT_demo".into(),
        })
        .unwrap();
    book.intent(&operation).unwrap();
    book.save(&store).unwrap();
    app.conversation.book = Some(book);
    let original_review = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    let original_book = serde_json::to_value(app.conversation.book.as_ref().unwrap()).unwrap();
    app.web_summary.authorize(Grant {
        repo: app.repo.to_string(),
        account: app.account.clone(),
        source: Source::Environment,
        profile: String::new(),
        mode: ReadMode::Prefetch,
    });
    let stale_generation = app.generation;
    let (generation, effect) = navigate(&mut app, "#43");
    app.receive(generation, Ok(app.demo_response(&effect).unwrap()));
    assert_eq!(
        app.web_summary.grant.as_ref().unwrap().mode,
        ReadMode::Prefetch
    );
    let (generation, effect) = navigate(&mut app, "example/other#42");
    app.receive(generation, Ok(app.demo_response(&effect).unwrap()));
    assert!(app.web_summary.grant.is_none());
    assert!(matches!(
        app.draft.as_ref().unwrap().submission,
        SubmissionState::Idle
    ));
    assert!(matches!(
        app.conversation.book.as_ref().unwrap().journal,
        Journal::Idle
    ));
    let mut stale = crate::demo::pull_request();
    stale.summary.title = "STALE CROSS REPO".into();
    app.receive(stale_generation, Ok(Response::Loaded(stale)));
    assert_ne!(app.pr.as_ref().unwrap().summary.title, "STALE CROSS REPO");
    let (generation, effect) = navigate(&mut app, "example/demo#42");
    app.receive(generation, Ok(app.demo_response(&effect).unwrap()));
    assert_eq!(
        serde_json::to_value(app.draft.as_ref().unwrap()).unwrap(),
        original_review
    );
    assert_eq!(
        serde_json::to_value(app.conversation.book.as_ref().unwrap()).unwrap(),
        original_book
    );
    assert!(
        app.draft
            .as_ref()
            .unwrap()
            .prepare(
                app.pr.as_ref().unwrap(),
                crate::domain::ReviewDecision::Approve
            )
            .is_err()
    );
    assert!(app.conversation.book.as_ref().unwrap().editable().is_err());
}
#[test]
fn successful_cross_repository_same_number_is_new_context_and_old_drafts_survive() {
    let (dir, mut app) = fixture();
    key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    app.paste("Original repository review");
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    app.cursor = 4;
    let (generation, effect) = navigate(&mut app, "example/other#42");
    assert_eq!(
        app.repo.to_string(),
        "example/demo",
        "Do not relabel old content during a read"
    );
    let response = app.demo_response(&effect).unwrap();
    app.receive(generation, Ok(response));
    assert_eq!(app.repo.to_string(), "example/other");
    assert_eq!(app.pr.as_ref().unwrap().summary.number, 42);
    assert_eq!(app.cursor, 0);
    assert_eq!(app.navigation.epoch, 1);
    assert_eq!(app.generation, generation);
    assert!(app.draft.as_ref().unwrap().review_body.is_empty());
    let saved = DraftStore::new(dir.path().into())
        .unwrap()
        .load(&"example/demo".parse().unwrap(), 42)
        .unwrap()
        .unwrap();
    assert_eq!(saved.review_body, "Original repository review");
    let effect = key(&mut app, KeyCode::Left, KeyModifiers::ALT).unwrap();
    let generation = app.begin(&effect);
    let response = app.demo_response(&effect).unwrap();
    app.receive(generation, Ok(response));
    assert_eq!(app.repo.to_string(), "example/demo");
    assert_eq!(app.draft.as_ref().unwrap().review_body, saved.review_body);
}
#[test]
fn failed_or_cancelled_navigation_never_relabels_or_accepts_late_payload() {
    let (_dir, mut app) = fixture();
    let (generation, effect) = navigate(&mut app, "#43");
    app.receive(generation, Err("Not authorized".into()));
    assert_eq!(app.pr.as_ref().unwrap().summary.number, 42);
    assert!(
        app.navigation
            .dialog
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("Not authorized")
    );
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    let (generation, _) = navigate(&mut app, "#43");
    let response = app.demo_response(&effect).unwrap();
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    app.receive(generation, Ok(response));
    assert_eq!(app.pr.as_ref().unwrap().summary.number, 42);
    assert!(app.navigation.dialog.is_none());
    assert!(!app.busy);
}
#[test]
fn editor_owns_shortcuts_and_dialog_owns_paste_even_from_ci() {
    let (_dir, mut app) = fixture();
    key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    app.paste("draft");
    key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
    assert!(app.navigation.dialog.is_none() && !app.stack.popup);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    let (run, job) = crate::demo::ci_entry(crate::domain::ActionsTarget {
        run: 100,
        job: Some(10021),
        attempt: None,
        pr_hint: None,
    })
    .unwrap();
    app.open_ci_entry(run, job);
    let (generation, effect) = navigate(&mut app, "example/other#43");
    assert_eq!(
        app.navigation.dialog.as_ref().unwrap().text.lines(),
        &["example/other#43"]
    );
    let response = app.demo_response(&effect).unwrap();
    app.receive(generation, Ok(response));
    assert!(app.ci_standalone.is_none() && app.ci.view.is_none());
}
#[test]
fn stack_background_lane_is_independent_and_every_status_can_navigate() {
    let (_dir, mut app) = fixture();
    let original_generation = app.generation;
    let mut worker = crate::stack_worker::Worker::new("github.com".into());
    worker.drive(&mut app);
    assert_eq!(app.generation, original_generation);
    assert_eq!(app.stack.data.as_ref().unwrap().members.len(), 12);
    for number in [35, 40, 42, 46] {
        key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
        app.stack.selected = app
            .stack
            .data
            .as_ref()
            .unwrap()
            .members
            .iter()
            .position(|m| m.number == number)
            .unwrap();
        let effect = key(&mut app, KeyCode::Enter, KeyModifiers::NONE).unwrap();
        let generation = app.begin(&effect);
        let response = app.demo_response(&effect).unwrap();
        app.receive(generation, Ok(response));
        assert_eq!(app.pr.as_ref().unwrap().summary.number, number);
        worker.drive(&mut app);
    }
}
#[test]
fn stack_members_use_one_line_with_metadata_title_and_exact_mouse_hits() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use ratatui::{Terminal, backend::TestBackend};
    for (width, height) in [(55, 12), (80, 24)] {
        let (_dir, mut app) = fixture();
        let mut worker = crate::stack_worker::Worker::new("github.com".into());
        worker.drive(&mut app);
        for member in &mut app.stack.data.as_mut().unwrap().members {
            member.title = format!("界e\u{301} title{}", member.number);
        }
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
        key(&mut app, KeyCode::Home, KeyModifiers::NONE);
        for selected in 0..12 {
            let mut geometry = crate::ui::Geometry::default();
            terminal
                .draw(|f| geometry = crate::ui::draw(f, &mut app))
                .unwrap();
            assert_eq!(app.stack.selected, selected);
            let rows: Vec<_> = geometry.stack_items.iter().flatten().copied().collect();
            assert_eq!(
                rows.len(),
                12.min(geometry.navigation.height.saturating_sub(3) as usize)
            );
            for pair in rows.windows(2) {
                assert_eq!(pair[1].0.y, pair[0].0.y + 1);
            }
            for (rect, number) in &rows {
                assert_eq!(rect.height, 1);
                let text: String = (rect.x..rect.right())
                    .map(|x| terminal.backend().buffer()[(x, rect.y)].symbol())
                    .collect();
                let state = match number {
                    35..=39 => "MERGED",
                    40 => "CLOSED",
                    44..=46 => "DRAFT",
                    _ => "OPEN",
                };
                assert!(text.contains(&format!("#{number}")), "{text}");
                assert!(text.contains(state), "{text}");
                assert!(text.contains('界') && text.contains("e\u{301}"), "{text}");
                assert!(text.contains(&format!("title{number}")), "{text}");
                assert_eq!(text.contains("current"), *number == 42, "{text}");
                assert_eq!(text.starts_with('›'), *number == 35 + selected as u64);
            }
            if selected < 11 {
                key(&mut app, KeyCode::Down, KeyModifiers::NONE);
            }
        }
        // Every visible one-cell row commits its own identity, including its title.
        let mut geometry = crate::ui::Geometry::default();
        terminal
            .draw(|f| geometry = crate::ui::draw(f, &mut app))
            .unwrap();
        let numbers: Vec<_> = geometry.stack_items.iter().flatten().map(|r| r.1).collect();
        for number in numbers {
            app.stack.selected = 11;
            terminal
                .draw(|f| geometry = crate::ui::draw(f, &mut app))
                .unwrap();
            let (rect, _) = geometry
                .stack_items
                .iter()
                .flatten()
                .find(|r| r.1 == number)
                .unwrap();
            let event = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.right() - 2,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            };
            assert!(crate::selection::mouse(&mut app, geometry, event).is_none());
            let effect = crate::selection::mouse(
                &mut app,
                geometry,
                MouseEvent {
                    kind: MouseEventKind::Up(MouseButton::Left),
                    ..event
                },
            );
            assert!(matches!(effect, Some(Effect::Navigate(target)) if target.pr == Some(number)));
            key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
            key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
        }
    }
}

#[test]
fn stack_single_rows_clip_long_titles_and_scroll_large_cached_stacks() {
    use ratatui::{Terminal, backend::TestBackend};
    for (width, height) in [(55, 12), (80, 24)] {
        let (_dir, mut app) = fixture();
        let mut worker = crate::stack_worker::Worker::new("github.com".into());
        worker.drive(&mut app);
        let stack = app.stack.data.as_mut().unwrap();
        let mut member = stack.members[7].clone();
        member.title = "界e\u{301}👩‍💻".repeat(80);
        stack.members[7] = member.clone();
        for number in 100..124 {
            member.number = number;
            stack.members.push(member.clone());
        }
        app.stack.error = Some("offline; cached members retained".into());
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
        for selected in [7, 0, 35] {
            app.stack.selected = selected;
            let mut geometry = crate::ui::Geometry::default();
            terminal
                .draw(|f| geometry = crate::ui::draw(f, &mut app))
                .unwrap();
            let number = app.stack.data.as_ref().unwrap().members[selected].number;
            let (rect, _) = geometry
                .stack_items
                .iter()
                .flatten()
                .find(|r| r.1 == number)
                .unwrap();
            assert_eq!(rect.height, 1);
            let text: String = (rect.x..rect.right())
                .map(|x| terminal.backend().buffer()[(x, rect.y)].symbol())
                .collect();
            assert!(
                text.starts_with('›') && text.contains(&format!("#{number}")),
                "{text}"
            );
            if selected != 0 {
                assert!(
                    text.contains("OPEN") && text.contains('界') && text.contains("e\u{301}👩‍💻"),
                    "{text}"
                );
                assert!(text.ends_with('›'), "{text}");
            }
            assert_eq!(text.contains("current"), number == 42, "{text}");
            let all: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(all.contains("Refresh failed:") && all.contains("Esc"));
        }
        assert!(app.stack.offset > 0);
    }
}

#[test]
fn native_dialog_and_stack_render_in_compact_and_normal_terminals() {
    use ratatui::{Terminal, backend::TestBackend};
    for (width, height) in [(55, 12), (80, 24)] {
        let (_dir, mut app) = fixture();
        let mut worker = crate::stack_worker::Worker::new("github.com".into());
        worker.drive(&mut app);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
        app.paste("https://example.org/docs");
        terminal
            .draw(|f| {
                crate::ui::draw(f, &mut app);
            })
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("Open PR / log / URL") && text.contains("browser"));
        key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
        key(&mut app, KeyCode::End, KeyModifiers::NONE);
        terminal
            .draw(|f| {
                crate::ui::draw(f, &mut app);
            })
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("#46") && text.contains("DRAFT"));
    }
}
