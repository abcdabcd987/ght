use ght::{
    demo,
    domain::{Repo, ReviewDecision, line_anchor},
    drafts::DraftStore,
    web_transfer::{import, snapshot},
};
use serde_json::{Value, json};
use std::fs;
use tempfile::tempdir;

#[test]
fn offline_snapshot_preserves_patches_and_distinct_activity_without_overwrite() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("demo.json");
    let repo: Repo = "example/demo".parse().unwrap();
    let pr = demo::pull_request();
    snapshot(&repo, &pr, &path).unwrap();
    let before = fs::read(&path).unwrap();
    assert!(snapshot(&repo, &pr, &path).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    let data: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(
        data["files"][0]["patch"],
        pr.files[0].patch.as_deref().unwrap()
    );
    assert_eq!(data["files"].as_array().unwrap().len(), pr.files.len());
    assert_ne!(
        data["activity"][0]["identity"],
        data["activity"][1]["identity"]
    );
    assert_eq!(data["activity"][2]["path"], "src/cache.rs");
}
#[test]
fn handoff_validates_identity_revision_and_source_and_never_replaces_a_draft() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("review.json");
    let repo: Repo = "example/demo".parse().unwrap();
    let pr = demo::pull_request();
    let anchor = line_anchor(
        &pr.summary.head_sha,
        &pr.base_sha,
        &pr.files[0].path,
        &pr.files[0].lines[2],
    )
    .unwrap();
    let store = DraftStore::new(tmp.path().join("state")).unwrap();
    let data = json!({"version":1,"repo":repo.to_string(),"number":42,"head":pr.summary.head_sha,"base":pr.base_sha,
 "body":"Check this please","decision":"RequestChanges","comments":[[anchor,"缓存边界"]]});
    for (key, value) in [
        ("base", json!("stale")),
        ("head", json!("old")),
        ("repo", json!("other/repo")),
        ("number", json!(43)),
        ("version", json!(2)),
        ("body", json!("")),
    ] {
        let mut wrong = data.clone();
        wrong[key] = value;
        fs::write(&path, wrong.to_string()).unwrap();
        assert!(import(&store, &repo, &pr, &path).is_err());
    }
    let mut invalid = data.clone();
    invalid["comments"][0][0]["line"] = json!(999_999);
    fs::write(&path, invalid.to_string()).unwrap();
    assert!(import(&store, &repo, &pr, &path).is_err());
    assert!(store.load(&repo, 42).unwrap().is_none());
    fs::write(&path, data.to_string()).unwrap();
    assert_eq!(
        import(&store, &repo, &pr, &path).unwrap(),
        ReviewDecision::RequestChanges
    );
    assert!(import(&store, &repo, &pr, &path).is_err());
    let draft = store.load(&repo, 42).unwrap().unwrap();
    assert_eq!(draft.comments[0].body, "缓存边界");
    assert!(draft.comments[0].staged);
    assert!(matches!(
        draft.submission,
        ght::drafts::SubmissionState::Idle
    ));
}
