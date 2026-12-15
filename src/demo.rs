//! An offline fixture exercising the same document and review path as GitHub.
use crate::domain::*;
mod ci;
pub use ci::entry as ci_entry;
pub use ci::reply as ci_reply;
pub fn pull_request_at(repo: &Repo, number: u64) -> PullRequest {
    let mut pr = pull_request();
    pr.summary.number = number;
    pr.summary.url = format!("https://github.com/{repo}/pull/{number}");
    if number != 42 {
        pr.summary.head_sha = format!("{number:040x}");
        pr.summary.title = format!("Cache layer {number}: independent stack change");
        pr.discussion.clear();
        if number == 43 {
            pr.summary.body = "Report fresh, stale, and missed reads separately.\n\n![Cache read timeline](cache-read.svg)".into();
        }
    }
    if let Some(stack) = crate::stack::demo(number) {
        pr.context.state = stack
            .members
            .into_iter()
            .find(|m| m.number == number)
            .unwrap()
            .state;
    }
    pr
}
pub fn pull_request() -> PullRequest {
    let patches = [
        (
            "src/cache.rs",
            "modified",
            "@@ -18,7 +18,11 @@ impl Cache {\n     pub fn get(&self, key: &Key) -> Option<Entry> {\n-        self.entries.get(key).cloned()\n+        let entry = self.entries.get(key)?;\n+        if entry.expires_at <= self.clock.now() {\n+            return None;\n+        }\n+        Some(entry.clone())\n     }\n \n     pub fn len(&self) -> usize {\n         self.entries.len()\n     }\n",
        ),
        (
            "tests/cache.rs",
            "added",
            "@@ -0,0 +1,8 @@\n+#[test]\n+fn expired_entries_are_not_returned() {\n+    let clock = ManualClock::new();\n+    let mut cache = Cache::new(clock.clone());\n+    cache.insert(\"hello\", \"world\", Duration::from_secs(5));\n+    clock.advance(Duration::from_secs(6));\n+    assert!(cache.get(\"hello\").is_none());\n+}\n",
        ),
    ];
    let files = patches
        .into_iter()
        .map(|(path, status, patch)| {
            let lines = parse_patch(patch).expect("valid demo patch");
            ChangedFile {
                path: path.into(),
                previous_path: None,
                status: status.into(),
                additions: lines.iter().filter(|l| l.kind == LineKind::Added).count() as u64,
                deletions: lines.iter().filter(|l| l.kind == LineKind::Removed).count() as u64,
                patch: Some(patch.into()),
                lines,
                coverage: PatchCoverage::Complete,
                review_lines: None,
            }
        })
        .collect();
    let mut pr = PullRequest {
        ci: None,
        context:PrContext {state:PrState::Open,base_branch:Some("main".into()),head_branch:Some("fix/cache-expiry".into()),changed_files:Some(2),additions:Some(13),deletions:Some(1)},
        summary:PrSummary { number:42,title:"Expire cached entries before returning them".into(),
            author:"octocat".into(),head_sha:"0123456789abcdef0123456789abcdef01234567".into(),
            body:"## Expiration on the read path\n\nCheck the clock **before returning an entry**. Storage and eviction policy are unchanged.\n\n| Case | Policy | Review state | Explanation |\n| --- | --- | --- | --- |\n| Fresh entry | Read-through | Unchanged | Return the cached value without changing storage or eviction policy. |\n| Expired entry | Clock check | Covered | Return `None` when the entry is expired. The regression uses a manual clock, so the result does not depend on real-time sleeps. |\n| Exact boundary | Inclusive expiry | Needs review | An entry expiring exactly now must not be returned. Keep the boundary condition explicit and add a deterministic regression before approval. |\n\nTry `2` for side-by-side, `v` for all files, `m` for raw Markdown, and `t` for themes.\n\nPress `d` for the diff, `c` for an inline comment, or `r` for your overall review. Nothing in demo mode can be published.".into(),
            url:"https://github.com/example/demo/pull/42".into() },
        base_sha:"base".into(),files,
        discussion:vec![
            DiscussionEntry { id: Some(1), author:"reviewer".into(), kind:DiscussionKind::Conversation,
                posted_at: "2026-10-15T09:12:00Z".parse().ok(),
                body:"Please check the exact expiration boundary as well as the expired case.".into() },
            DiscussionEntry { id: Some(1), author:"maintainer".into(), kind:DiscussionKind::Review(PublishedReviewState::ChangesRequested),
                posted_at: "2026-10-15T10:05:00Z".parse().ok(),
                body:"Add a regression for an entry that expires **exactly now**.".into() },
            DiscussionEntry { id: Some(2), author:"reviewer".into(),
                kind:DiscussionKind::Inline(InlineLocation { path: Some("src/cache.rs".into()), line: Some(20), side: Some(Side::Right),
                    review_id: Some(1),
                    original_line: Some(20),
                    thread: Some(Box::new(ThreadInfo {
                        node_id:"DEMO_THREAD_2".into(), root_id:2,
                        head_sha:"0123456789abcdef0123456789abcdef01234567".into(), base_sha:"base".into(),
                        path:Some("src/cache.rs".into()), side:Some(Side::Right), line:Some(20),
                        outdated:Some(false), resolved:Some(false), can_resolve:Some(true), can_unresolve:Some(false),
                    })),
                    diff_hunk: Some("@@ -18,7 +18,11 @@ impl Cache {\n     pub fn get(&self, key: &Key) -> Option<Entry> {\n-        self.entries.get(key).cloned()\n+        let entry = self.entries.get(key)?;\n+        if entry.expires_at <= self.clock.now() {".into()),
                    ..Default::default() }),
                posted_at: "2026-10-15T10:07:00Z".parse().ok(),
                body:"This comparison now includes the boundary. Thanks!".into() },
            DiscussionEntry { id: Some(3), author:"maintainer".into(), kind:DiscussionKind::Review(PublishedReviewState::Approved),
                posted_at: "2026-10-15T11:30:00Z".parse().ok(),
                body:String::new() },
        ],
        discussion_state: DiscussionState::Complete,
        warnings:vec!["Offline demo · real draft persistence · publication disabled".into()],
    };
    // A later review's reply belongs to the original inline thread, not to a
    // second detached comment card. Keep this visible in the offline demo.
    let mut reply = pr.discussion[2].clone();
    reply.id = Some(4);
    reply.author = "octocat".into();
    reply.posted_at = "2026-10-15T11:30:00Z".parse().ok();
    reply.body = "Added the exact-boundary regression. The original check and this reply stay in the same thread.".into();
    if let DiscussionKind::Inline(location) = &mut reply.kind {
        location.review_id = Some(3);
        location.in_reply_to = Some(2);
    }
    pr.discussion.push(reply);
    pr
}
