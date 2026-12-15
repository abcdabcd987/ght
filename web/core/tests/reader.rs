use ght_web::{Comparison, destination};
use serde_json::{Value, json};

#[test]
fn never_change_navigation_identity() {
    assert!(destination("https://github.com/a/b/actions/runs/9007199254740993").is_err());
    assert!(destination("https://github.com/a/b/pull/4294967296").is_err());
    assert!(destination("https://other.com/a/b/pull/1").is_err());
    assert!(
        destination("https://github.com/A/b/actions/runs/2/job/3")
            .unwrap()
            .contains("\"repo\":\"a/b\"")
    );
}
#[test]
fn worker_viewport_matches_checked_native_coordinates() {
    let mut doc = Comparison::new(17, "new".into(), "old".into());
    let mut file = json!({"filename":"src/thing.rs","status":"modified","additions":1,"deletions":1,"patch":"@@ -13,2 +13,2 @@\n ctx\n-before\n+新"});
    doc.append(&file.to_string()).unwrap();
    let rows: Value = serde_json::from_str(&doc.rows(0, 1, 2).unwrap()).unwrap();
    assert_eq!(rows[1]["old_line"], 14);
    let a: Value = serde_json::from_str(&doc.anchor(0, 2, true).unwrap()).unwrap();
    assert_eq!(a["side"], "LEFT");
    assert!(doc.anchor(0, 2, false).is_err());
    assert!(doc.anchor(0, 0, false).is_err());
    assert_eq!(doc.find("新", false, 0, 1).unwrap(), "[0,3]");
    let mut proposal = json!({"head":"new","base":"old","comments":[[a,"Comment"]],"body":"","decision":"Comment"});
    assert!(doc.check(&proposal.to_string()).is_ok());
    proposal["base"] = json!("stale");
    assert!(doc.check(&proposal.to_string()).is_err());
    assert!(doc.append(&file.to_string()).is_err());
    file["filename"] = json!("other");
    file["additions"] = json!(2);
    let bad: Value = serde_json::from_str(&doc.append(&file.to_string()).unwrap()).unwrap();
    assert_eq!(bad["count"], 0);
    assert!(bad["notice"].as_str().unwrap().contains("line counts"));
    assert!(doc.anchor(1, 1, false).is_err());
}
#[test]
fn bound_a_single_oversized_patch_before_allocating_rows() {
    let mut doc = Comparison::new(1, "new".into(), "old".into());
    assert_eq!(doc.find("x", false, 0, 0), None);
    let file = json!({"filename":"large","status":"added","additions":1_200_000,"deletions":0,
 "patch":format!("@@ -0,0 +1,1200000 @@\n{}","+\n".repeat(1_200_000))});
    let info: Value = serde_json::from_str(&doc.append(&file.to_string()).unwrap()).unwrap();
    assert_eq!(info["count"], 0);
    assert!(info["notice"].as_str().unwrap().contains("budget"));
}
