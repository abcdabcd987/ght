use super::*;
#[test]
fn pull_request_state_preserves_draft_closed_merged_and_unknown() {
    assert_eq!(PrState::from_remote(None, false, false), PrState::Unknown);
    assert_eq!(
        PrState::from_remote(Some("open"), true, false),
        PrState::Draft
    );
    assert_eq!(
        PrState::from_remote(Some("OPEN"), false, false),
        PrState::Open
    );
    assert_eq!(
        PrState::from_remote(Some("closed"), false, false),
        PrState::Closed
    );
    assert_eq!(
        PrState::from_remote(Some("closed"), false, true),
        PrState::Merged
    );
    assert_eq!(
        PrState::from_remote(Some("MERGED"), false, false),
        PrState::Merged
    );
}

#[test]
fn pr_urls_ignore_suffix_query_and_fragment_but_validate_identity() {
    for suffix in ["", "/", "/changes", "/files/anything?diff=split#L12"] {
        let target: Target = format!("https://github.com/PPL-AI/Air/pull/15442{suffix}")
            .parse()
            .unwrap();
        assert_eq!(target.repo.to_string(), "ppl-ai/air");
        assert_eq!(target.pr, Some(15442));
    }
    for bad in [
        "https://evil.test/a/b/pull/1",
        "http://github.com/a/b/pull/1",
        "https://me@github.com/a/b/pull/1",
        "https://github.com/a/b/pull/0",
        "https://github.com/a/b/pull/1x",
        "https://github.com/a/b/issues/1",
        "https://github.com/a/b/pull/18446744073709551616",
    ] {
        assert!(bad.parse::<Target>().is_err(), "{bad}");
    }
}
#[test]
fn repository_rejects_paths_and_arguments() {
    for bad in ["", "x", "x/y/z", "../x", "-x/y", "x/..", "x/y\n", "x/ a"] {
        assert!(bad.parse::<Repo>().is_err(), "{bad}");
    }
    assert_eq!(
        "a-b/c_d.rs".parse::<Repo>().unwrap().to_string(),
        "a-b/c_d.rs"
    );
}
#[test]
fn multiple_hunks_map_both_sides_not_screen_rows() {
    let lines = parse_patch("@@ -2,2 +2,2 @@ fn hi\n old\n-旧\n+新\n@@ -10,0 +11,1 @@\n+tail\n\\ No newline at end of file").unwrap();
    assert_eq!(
        line_anchor("abc", "base", "a.rs", &lines[2])
            .unwrap()
            .side(),
        Side::Left
    );
    assert_eq!(
        line_anchor("abc", "base", "a.rs", &lines[2])
            .unwrap()
            .line(),
        3
    );
    assert_eq!(
        line_anchor("abc", "base", "a.rs", &lines[5])
            .unwrap()
            .line(),
        11
    );
    assert!(line_anchor("abc", "base", "a.rs", &lines[0]).is_none());
    assert!(line_anchor("abc", "base", "a.rs", &lines[6]).is_none());
}
#[test]
fn malformed_or_truncated_patch_is_not_commentable() {
    for patch in [
        "+x",
        "@@ -1 +1 @@\n+x",
        "@@ -1 +1 @@\n x\n+excess",
        "@@ -0 +1 @@\n-a\n+b",
    ] {
        assert!(parse_patch(patch).is_err(), "{patch}");
    }
    assert!(parse_patch("@@ -1 +0,0 @@\n-deleted").is_ok());
    assert!(parse_patch("@@ -0,0 +1 @@\n+added").is_ok());
}
#[test]
fn controls_cannot_escape_terminal() {
    assert_eq!(safe_text("\x1b]52;secret\x07\nok"), "�]52;secret�\nok");
}
