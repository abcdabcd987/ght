use super::*;
use std::{sync::atomic::Ordering, thread, time::Instant};

#[test]
fn resource_identity_uses_canonical_github_authority_for_managed_transport() {
    for (host, expected) in [
        (
            "github.com",
            "https://api.github.com/repos/owner/repo/pulls/42",
        ),
        (
            "git-agent-proxy.perplexity.ai",
            "https://api.github.com/repos/owner/repo/pulls/42",
        ),
        (
            "git.example.org",
            "https://git.example.org/api/v3/repos/owner/repo/pulls/42",
        ),
    ] {
        let api = GhApi {
            progress: None,
            host: host.into(),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        assert_eq!(api.resource_url("repos/owner/repo/pulls/42"), expected);
    }
}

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
    let f =
        parse_file(json!({"filename":"image.png","status":"added","additions":0,"deletions":0}))
            .unwrap();
    assert!(f.lines.is_empty());
    assert_eq!(f.coverage, PatchCoverage::Missing);
    let f = parse_file(
        json!({"filename":"a","additions":1,"deletions":1,"patch":"@@ -1 +1 @@\n+truncated"}),
    )
    .unwrap();
    assert!(matches!(f.coverage, PatchCoverage::Invalid { .. }));
    assert!(f.lines.is_empty());
}
#[test]
fn rename_metadata_requires_explicit_zero_counts_and_never_implies_identical_bytes() {
    let value = json!({"filename":"new.cu","previous_filename":"old.cu","status":"renamed","additions":0,"deletions":0});
    let f = parse_file(value.clone()).unwrap();
    assert_eq!(f.coverage, PatchCoverage::RenameMetadata);
    assert_eq!(f.previous_path.as_deref(), Some("old.cu"));
    assert!(f.lines.is_empty());
    assert!(f.coverage.explanation().contains("not compared"));
    for field in ["additions", "deletions"] {
        for bad in [Value::Null, json!("0"), json!(-1)] {
            let mut v = value.clone();
            v[field] = bad;
            assert!(parse_file(v).is_err());
        }
        let mut v = value.clone();
        v[field] = json!(1);
        assert_eq!(parse_file(v).unwrap().coverage, PatchCoverage::Missing);
    }
}
#[test]
fn whole_hunk_truncation_and_missing_counts_do_not_create_comment_anchors() {
    let v = json!({"filename":"partial.rs","status":"modified","additions":2,"deletions":1,"patch":"@@ -1 +1 @@\n-old\n+new"});
    let f = parse_file(v.clone()).unwrap();
    assert!(matches!(f.coverage, PatchCoverage::Invalid { .. }));
    assert!(f.lines.is_empty());
    let mut missing = v;
    missing["additions"] = Value::Null;
    assert!(parse_file(missing).is_err());
}
#[test]
fn edited_rename_anchors_use_current_path_not_previous_filename() {
    let f = parse_file(json!({"filename":"new.rs","previous_filename":"old.rs","status":"renamed","additions":1,"deletions":1,"patch":"@@ -1 +1 @@\n-old\n+new"})).unwrap();
    assert_eq!(f.coverage, PatchCoverage::Complete);
    for (index, side) in [(1, Side::Left), (2, Side::Right)] {
        let anchor = line_anchor_on_side("head", "base", &f.path, &f.lines[index], side).unwrap();
        assert_eq!(anchor.path(), "new.rs");
        assert_eq!(anchor.comment("review".into()).path, "new.rs");
    }
}
#[test]
fn retained_staged_anchor_is_rejected_when_same_revision_patch_becomes_incomplete() {
    let mut pr = crate::demo::pull_request();
    let mut value = json!({"filename":"source.rs","status":"modified","additions":1,"deletions":1,"patch":"@@ -1 +1 @@\n-old\n+new"});
    let file = parse_file(value.clone()).unwrap();
    let anchor = line_anchor(
        &pr.summary.head_sha,
        &pr.base_sha,
        &file.path,
        &file.lines[2],
    )
    .unwrap();
    pr.files = vec![file];
    let checked = |pr: &PullRequest| {
        ReviewRequest::checked(
            pr,
            &pr.summary.head_sha,
            &pr.base_sha,
            "review".into(),
            ReviewDecision::Comment,
            vec![(anchor.clone(), "retained draft".into())],
        )
    };
    assert!(checked(&pr).is_ok());
    value["additions"] = json!(2); // valid first hunk, omitted subsequent changes
    pr.files = vec![parse_file(value).unwrap()];
    assert!(
        checked(&pr)
            .unwrap_err()
            .to_string()
            .contains("not in the loaded patch")
    );
}
#[test]
fn null_bodies_and_deleted_accounts_are_readable() {
    let pr:RemotePr=serde_json::from_value(json!({"number":7,"title":"fix","user":null,"body":null,"html_url":"url","head":{"sha":"abc"}})).unwrap();
    let summary = pr.summary();
    assert_eq!(summary.author, "deleted");
    assert_eq!(summary.body, "");
}
