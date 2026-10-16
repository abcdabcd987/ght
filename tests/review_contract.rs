//! Real documents/store composed with a handwritten API boundary.
use anyhow::{Result, bail};
use ght::{
    demo,
    domain::*,
    drafts::*,
    github::{Api, GitHub},
};
use serde_json::{Value, json};
use std::cell::RefCell;

/// A functional remote owns revisions, account, and accepted reviews.
/// Recording accepted payloads checks the wire contract, not UI call counts.
struct ReviewServer {
    head: String,
    base: String,
    account: String,
    accepted: RefCell<Vec<Value>>,
}
impl Api for &ReviewServer {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        if endpoint == "user" {
            return Ok(json!({"login":self.account}));
        }
        if endpoint.ends_with("/reviews") {
            self.accepted
                .borrow_mut()
                .push(payload.ok_or_else(|| anyhow::anyhow!("review must be a POST"))?);
            return Ok(
                json!({"id":123,"html_url":"https://github.com/example/demo/pull/42#pullrequestreview-123"}),
            );
        }
        if endpoint.ends_with("/pulls/42") {
            assert!(payload.is_none());
            return Ok(json!({"head":{"sha":self.head},"base":{"sha":self.base}}));
        }
        bail!("unsupported test resource {endpoint}");
    }
}
fn server(pr: &PullRequest) -> ReviewServer {
    ReviewServer {
        head: pr.summary.head_sha.clone(),
        base: pr.base_sha.clone(),
        account: "reader".into(),
        accepted: RefCell::new(Vec::new()),
    }
}
fn draft(pr: &PullRequest) -> ReviewDraft {
    let mut draft = ReviewDraft::new(pr.summary.head_sha.clone(), pr.base_sha.clone());
    draft.review_body = "Overall\nreview".into();
    for (index, line) in pr.files[0]
        .lines
        .iter()
        .filter(|l| matches!(l.kind, LineKind::Added | LineKind::Removed))
        .take(2)
        .enumerate()
    {
        draft.comments.push(InlineDraft {
            id: index as u64,
            anchor: line_anchor(&pr.summary.head_sha, &pr.base_sha, &pr.files[0].path, line)
                .unwrap(),
            body: format!("comment {index}"),
            staged: true,
        });
    }
    draft
}
#[test]
fn checked_source_anchors_serialize_both_sides_and_review_event() {
    let pr = demo::pull_request();
    let request = draft(&pr)
        .prepare(&pr, ReviewDecision::RequestChanges)
        .unwrap();
    let remote = server(&pr);
    let github = GitHub::with_api("example/demo".parse().unwrap(), &remote);
    assert_eq!(github.submit_review(&request, "reader").unwrap().id, 123);
    let payloads = remote.accepted.borrow();
    let payload = &payloads[0];
    assert_eq!(payload["event"], "REQUEST_CHANGES");
    assert_eq!(payload["commit_id"], pr.summary.head_sha);
    assert_eq!(payload["body"], "Overall\nreview");
    assert_eq!(payload["comments"][0]["side"], "LEFT");
    assert_eq!(payload["comments"][0]["line"], 19);
    assert_eq!(payload["comments"][1]["side"], "RIGHT");
    assert_eq!(payload["comments"][1]["line"], 19);
    assert_eq!(payload["comments"][0]["path"], "src/cache.rs");
    assert_eq!(payload["comments"][0]["body"], "comment 0");
}
#[test]
fn stale_head_base_or_changed_account_never_posts() {
    let pr = demo::pull_request();
    let request = draft(&pr).prepare(&pr, ReviewDecision::Comment).unwrap();
    for changed in ["head", "base", "account"] {
        let mut remote = server(&pr);
        match changed {
            "head" => remote.head = "new".into(),
            "base" => remote.base = "new".into(),
            _ => remote.account = "other".into(),
        }
        let github = GitHub::with_api("example/demo".parse().unwrap(), &remote);
        assert!(github.submit_review(&request, "reader").is_err());
        assert!(remote.accepted.borrow().is_empty());
    }
}
#[test]
fn base_only_change_rejects_old_left_anchor_before_network() {
    let pr = demo::pull_request();
    let mut draft = draft(&pr);
    let mut newer = pr.clone();
    newer.base_sha = "new-base".into();
    assert!(draft.prepare(&newer, ReviewDecision::Comment).is_err());
    draft.base_sha = newer.base_sha.clone();
    assert!(draft.prepare(&newer, ReviewDecision::Comment).is_err());
}
#[test]
fn confirmed_send_clears_only_included_compositions_and_keeps_journal() {
    let pr = demo::pull_request();
    let mut draft = draft(&pr);
    let mut unfinished = draft.comments[0].clone();
    unfinished.id = 99;
    unfinished.staged = false;
    unfinished.body = "not included".into();
    draft.comments.push(unfinished);
    let request = draft.prepare(&pr, ReviewDecision::Comment).unwrap();
    draft.submission = SubmissionState::Uncertain {
        payload: serde_json::to_value(&request).unwrap(),
        message: "sending".into(),
    };
    draft
        .confirmed(
            &request,
            Submission {
                id: 1,
                url: "url".into(),
            },
        )
        .unwrap();
    assert!(draft.review_body.is_empty());
    assert_eq!(draft.comments.len(), 1);
    assert_eq!(draft.comments[0].body, "not included");
    let dir = tempfile::tempdir().unwrap();
    let store = DraftStore::new(dir.path().into()).unwrap();
    let repo = "example/demo".parse().unwrap();
    store.save(&repo, 42, &draft).unwrap();
    assert!(matches!(
        store.load(&repo, 42).unwrap().unwrap().submission,
        SubmissionState::Confirmed { .. }
    ));
}
