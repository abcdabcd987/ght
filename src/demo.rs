//! An offline fixture exercising the same document and review path as GitHub.
use crate::domain::*;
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
                status: status.into(),
                additions: lines.iter().filter(|l| l.kind == LineKind::Added).count() as u64,
                deletions: lines.iter().filter(|l| l.kind == LineKind::Removed).count() as u64,
                patch: Some(patch.into()),
                lines,
            }
        })
        .collect();
    PullRequest {
        summary:PrSummary { number:42,title:"Expire cached entries before returning them".into(),
            author:"octocat".into(),head_sha:"0123456789abcdef0123456789abcdef01234567".into(),
            body:"Keep expired data out of the read path.\n\nThis change checks the clock before returning an entry, with a focused behavioral test. Storage and eviction policy are unchanged.\n\nTry it: press d to jump to the diff, c to write an inline comment, and r for your overall review. Nothing in demo mode can be published.".into(),
            url:"https://github.com/example/demo/pull/42".into() },
        base_sha:"base".into(),files,
        discussion:vec![DiscussionEntry {author:"reviewer".into(),kind:"conversation".into(),
            body:"Please check the exact expiration boundary as well as the expired case.".into()}],
        warnings:vec!["Offline demo · real draft persistence · publication disabled".into()],
    }
}
