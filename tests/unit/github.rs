use super::*;

struct BootstrapApi;
impl Api for BootstrapApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(endpoint == "graphql", "bootstrap is one read-only query");
        let payload = payload.unwrap();
        ensure!(
            payload["variables"] == json!({"owner":"owner","name":"repo","number":12}),
            "wrong target"
        );
        ensure!(
            payload["query"].as_str().unwrap().starts_with("query("),
            "never a mutation"
        );
        Ok(
            json!({"data":{"viewer":{"login":"REVIEWER"},"repository":{"pullRequest":{
                "number":12,"title":"Ready","author":null,"headRefOid":"head","baseRefOid":"base","body":"**Description**","url":"url","changedFiles":101,
                "state":"OPEN","isDraft":true,"baseRefName":"main","headRefName":"feature","additions":123,"deletions":45
            }}}}),
        )
    }
}
#[test]
fn bootstrap_combines_validated_account_and_header_without_fetching_feeds() {
    let (account, header) = GitHub::with_api("Owner/Repo".parse().unwrap(), BootstrapApi)
        .bootstrap(12)
        .unwrap();
    assert_eq!(account, "reviewer");
    assert_eq!(header.pr.base_sha, "base");
    assert_eq!(header.total_files, Some(101));
    assert_eq!(header.pr.context.state, PrState::Draft);
    assert_eq!(header.pr.context.base_branch.as_deref(), Some("main"));
    assert_eq!(header.pr.context.head_branch.as_deref(), Some("feature"));
    assert_eq!(header.pr.context.additions, Some(123));
    assert!(header.pr.files.is_empty());
}

struct ListApi {
    unavailable: bool,
}
impl Api for ListApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(endpoint == "graphql", "unexpected endpoint");
        let payload = payload.context("missing query")?;
        ensure!(
            payload["variables"] == json!({"owner":"owner","name":"repo"}),
            "wrong repository"
        );
        if self.unavailable {
            return Ok(json!({"errors":[{"message":"not authorized"}]}));
        }
        Ok(json!({"data":{"repository":{"pullRequests":{"nodes":[{
            "number":12,"title":"Review this","author":null,"headRefOid":"head","body":"multiline\nbody","url":"https://github.com/owner/repo/pull/12"
        }]}}}}))
    }
}
#[test]
fn graphql_list_preserves_review_metadata_and_rejects_remote_errors() {
    let repo: Repo = "Owner/Repo".parse().unwrap();
    let prs = GitHub::with_api(repo.clone(), ListApi { unavailable: false })
        .list_pull_requests()
        .unwrap();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].number, 12);
    assert_eq!(prs[0].author, "deleted");
    assert_eq!(prs[0].body, "multiline\nbody");
    assert!(
        GitHub::with_api(repo, ListApi { unavailable: true })
            .list_pull_requests()
            .is_err()
    );
}

struct ReadApi {
    revision_reads: std::cell::Cell<u32>,
    change_base: bool,
}
impl Api for ReadApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "read must not publish");
        if endpoint == "repos/owner/repo/pulls/12" {
            let reads = self.revision_reads.get();
            self.revision_reads.set(reads + 1);
            return Ok(
                json!({"number":12,"title":"Review this","head":{"sha":"head"},"base":{"sha":if self.change_base && reads>0{"base2"}else{"base"}},"body":"","html_url":"https://github.com/owner/repo/pull/12","user":{"login":"author"},"changed_files":101}),
            );
        }
        if endpoint.contains("/files?") {
            let range = if endpoint.ends_with("page=1") {
                0..100
            } else {
                100..101
            };
            return Ok(Value::Array(range.map(|n|json!({"filename":format!("src/{n}.rs"),"status":"added","additions":1,"deletions":0,"patch":"@@ -0,0 +1 @@\n+line"})).collect()));
        }
        if endpoint.contains("/reviews?") {
            bail!("review feed unavailable");
        }
        Ok(json!([]))
    }
}
#[test]
fn paginated_read_retains_files_when_secondary_feed_fails_and_rejects_comparison_race() {
    let repo: Repo = "owner/repo".parse().unwrap();
    let pr = GitHub::with_api(
        repo.clone(),
        ReadApi {
            revision_reads: 0.into(),
            change_base: false,
        },
    )
    .load_pull_request(12)
    .unwrap();
    assert_eq!(pr.files.len(), 101);
    assert_eq!(pr.files[100].path, "src/100.rs");
    assert_eq!(pr.files[100].lines[1].new_line, Some(1));
    assert!(
        pr.warnings
            .iter()
            .any(|w| w.contains("review feed unavailable"))
    );
    assert!(
        GitHub::with_api(
            repo,
            ReadApi {
                revision_reads: 0.into(),
                change_base: true
            }
        )
        .load_pull_request(12)
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn owned_process_group_does_not_leave_pipe_holding_descendants_on_timeout_or_exit() {
    for script in ["sleep 30 & wait", "sleep 30 & exit 0"] {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        let start = Instant::now();
        let result = run_command(
            command,
            None,
            &AtomicBool::new(false),
            Duration::from_millis(100),
        );
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "descendant held process pipes"
        );
        if script.ends_with("wait") {
            assert!(result.is_err());
        } else {
            assert!(result.is_ok());
        }
    }
}

#[cfg(unix)]
#[test]
fn cancellation_reaps_the_owned_process_group() {
    let cancel = Arc::new(AtomicBool::new(false));
    let trigger = cancel.clone();
    let worker = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        trigger.store(true, Ordering::Relaxed);
    });
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 30 & wait"]);
    let start = Instant::now();
    let result = run_command(command, Some(b"payload"), &cancel, Duration::from_secs(10));
    worker.join().unwrap();
    assert!(result.is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
}
#[test]
fn missing_and_malformed_patches_are_explicit() {
    let mut warnings = Vec::new();
    let f = parse_file(
        json!({"filename":"image.png","status":"added"}),
        &mut warnings,
    )
    .unwrap();
    assert!(f.lines.is_empty());
    assert_eq!(warnings.len(), 1);
    parse_file(
        json!({"filename":"a","patch":"@@ -1 +1 @@\n+truncated"}),
        &mut warnings,
    )
    .unwrap();
    assert_eq!(warnings.len(), 2);
}
#[test]
fn null_bodies_and_deleted_accounts_are_readable() {
    let pr:RemotePr=serde_json::from_value(json!({"number":7,"title":"fix","user":null,"body":null,"html_url":"url","head":{"sha":"abc"}})).unwrap();
    let summary = pr.summary();
    assert_eq!(summary.author, "deleted");
    assert_eq!(summary.body, "");
}
