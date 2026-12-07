use super::*;

#[test]
fn interactive_poll_window_is_short_and_errors_close_and_idle_restore_normal_cadence() {
    let mut state = LocalState::default();
    assert_eq!(state.poll_interval(), Duration::from_millis(50));
    state.request(Action::Since, "waiting");
    assert_eq!(state.poll_interval(), Duration::from_millis(8));
    state.wait_started = Some(Instant::now() - Duration::from_secs(1));
    assert_eq!(state.poll_interval(), Duration::from_millis(50));
    state.request(Action::Since, "waiting");
    state.pane = Some(Pane::Error("unavailable".into()));
    assert_eq!(state.poll_interval(), Duration::from_millis(50));
    state.request(Action::Since, "waiting");
    state.close();
    assert_eq!(state.poll_interval(), Duration::from_millis(50));
}

#[test]
fn context_close_and_reopen_reject_prior_projection_colors() {
    let original = crate::demo::pull_request();
    let themes = crate::theme::catalog();
    let mut state = LocalState::default();
    let document = |full: bool| {
        let mut file = original.files[0].clone();
        file.coverage = PatchCoverage::Local;
        file.review_lines = Some(Vec::new());
        if full {
            file.lines = parse_patch("@@ -0,0 +1 @@\n+let changed = \"different\";\n").unwrap();
        }
        LocalDocument {
            title: "local".into(),
            files: vec![file],
            line: None,
            syntax_contexts: Default::default(),
        }
    };
    state.show_document(document(false), &original, &Default::default(), &themes[0]);
    state.close();
    state.show_document(document(true), &original, &Default::default(), &themes[0]);
    let start = Instant::now();
    while state.syntax.as_ref().unwrap().status().is_some() {
        state.poll_syntax();
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    state.poll_syntax();
    let Some(Pane::Document(doc)) = state.pane.as_ref() else {
        panic!()
    };
    for row in &doc.rows {
        if let Some(cell) = &row.right {
            assert_eq!(cell.rich.to_string(), cell.text);
            assert!(cell.text.contains("different"));
        }
    }
}
