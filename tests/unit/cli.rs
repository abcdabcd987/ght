use super::*;

#[test]
fn actions_urls_are_standalone_and_reject_pr_mutation_options_before_bootstrap() {
    for url in [
        "https://github.com/abcdabcd987/ght/actions/runs/39088594125/job/117560274889",
        "https://github.com/flashinfer-ai/flashinfer/actions/runs/39074281984?pr=6706",
        "https://github.com/owner/repo/actions/runs/1/attempts/2",
    ] {
        let args = Args::try_parse_from(["ght", url, "--check"]).unwrap();
        assert_eq!(resolve_target(&args).unwrap().1, None);
        assert!(args.repository.as_ref().unwrap().actions.is_some());
        assert!(validate_url_transport(&args, "github.com").is_ok());
        assert!(validate_url_transport(&args, "git-agent-proxy.perplexity.ai").is_ok());
        assert!(validate_url_transport(&args, "github.enterprise.test").is_err());
        for flag in [
            "--archive-draft",
            "--archive-conversation",
            "--demo",
            "--check-local",
        ] {
            let parsed = Args::try_parse_from(["ght", url, flag]);
            assert!(parsed.is_err() || resolve_target(&parsed.unwrap()).is_err());
        }
        let args = Args::try_parse_from(["ght", url, "--pr", "1"]).unwrap();
        assert!(resolve_target(&args).is_err());
    }
    for url in [
        "http://github.com/a/b/actions/runs/1",
        "https://evil.test/a/b/actions/runs/1",
        "https://me@github.com/a/b/actions/runs/1",
        "https://github.com:444/a/b/actions/runs/1",
        "https://github.com/a/b/actions/runs/0",
        "https://github.com/a/b/actions/runs/1/job/0",
        "https://github.com/a/b/actions/runs/1/jobs/2",
        "https://github.com/a/b/actions/runs/1?pr=0",
        "https://github.com/a/b/actions/runs/1?pr=2&pr=3",
        "https://github.com/a/b/actions/runs/18446744073709551616",
    ] {
        assert!(Args::try_parse_from(["ght", url]).is_err(), "{url}");
    }
}

#[test]
fn url_cli_and_explicit_number_share_one_target() {
    let args =
        Args::try_parse_from(["ght", "https://github.com/ppl-ai/air/pull/15442/changes"]).unwrap();
    let (repo, number) = resolve_target(&args).unwrap();
    assert_eq!(repo.to_string(), "ppl-ai/air");
    assert_eq!(number, Some(15442));
    assert!(validate_url_transport(&args, "github.com").is_ok());
    assert!(validate_url_transport(&args, "git-agent-proxy.perplexity.ai").is_ok());
    assert!(validate_url_transport(&args, "github.enterprise.test").is_err());
    let conflict = Args::try_parse_from([
        "ght",
        "https://github.com/ppl-ai/air/pull/15442",
        "--pr",
        "1",
    ])
    .unwrap();
    assert!(resolve_target(&conflict).is_err());
    let archive = Args::try_parse_from([
        "ght",
        "https://github.com/ppl-ai/air/pull/15442",
        "--archive-draft",
    ])
    .unwrap();
    assert!(resolve_target(&archive).is_ok());
}

struct SlowDiscussion {
    release: std::sync::mpsc::Receiver<()>,
}
impl Api for SlowDiscussion {
    fn request(
        &self,
        endpoint: &str,
        payload: Option<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        use serde_json::json;
        ensure!(payload.is_none(), "no publication in reader");
        if endpoint == "repos/example/demo/pulls/42" {
            return Ok(
                json!({"number":42,"title":"Readable before discussion","head":{"sha":"head"},"base":{"sha":"base"},
                "body":"description","html_url":"https://github.com/example/demo/pull/42","user":{"login":"author"},"changed_files":1}),
            );
        }
        if endpoint.contains("/files?") {
            return Ok(
                json!([{"filename":"src/a.rs","status":"added","additions":1,"deletions":0,"patch":"@@ -0,0 +1 @@\n+hello"}]),
            );
        }
        if endpoint.contains("/issues/") {
            self.release.recv()?;
        }
        Ok(json!([]))
    }
}
#[test]
fn real_staged_reader_delivers_validated_diff_before_blocked_discussion() {
    let (release, gate) = mpsc::channel();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let github = GitHub::with_api(
            "example/demo".parse().unwrap(),
            SlowDiscussion { release: gate },
        );
        read_pr(&github, 42, None, |result| {
            tx.send(result).unwrap();
        });
    });
    let root = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        false,
        DraftStore::new(root.path().into()).unwrap(),
    );
    let generation = app.begin(&Effect::Load(42));
    app.receive(generation, rx.recv_timeout(Duration::from_secs(2)).unwrap());
    assert!(app.diff_pending);
    assert!(app.rows.iter().any(|r| r.text.contains("description")));
    app.key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('A'),
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(app.review_dialog.is_none());
    for c in ['r', 's', 'y'] {
        assert!(
            app.key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE
            ))
            .is_none()
        );
        assert!(app.editor.is_none() && app.review_dialog.is_none());
    }
    app.receive(generation, rx.recv_timeout(Duration::from_secs(2)).unwrap());
    assert!(!app.diff_pending);
    assert_eq!(app.pr.as_ref().unwrap().files.len(), 1);
    assert!(rx.try_recv().is_err(), "discussion must still be blocked");
    release.send(()).unwrap();
    app.receive(generation, rx.recv_timeout(Duration::from_secs(2)).unwrap());
    worker.join().unwrap();
    assert!(
        app.pr.as_ref().unwrap().files[0]
            .lines
            .iter()
            .any(|l| l.text == "+hello")
    );
}

#[test]
fn host_is_explicit_normalized_and_safe_as_a_state_component() {
    assert_eq!(validated_host(None).unwrap(), "github.com");
    assert_eq!(
        validated_host(Some("GIT-Proxy.example.com")).unwrap(),
        "git-proxy.example.com"
    );
    for invalid in [
        "",
        ".",
        "..",
        "github.com/../../other",
        "/tmp",
        "https://github.com",
        "a:443",
        "a..b",
        "-a.com",
    ] {
        assert!(validated_host(Some(invalid)).is_err(), "{invalid}");
    }
    assert!(validated_host(Some(&"a".repeat(254))).is_err());
}
