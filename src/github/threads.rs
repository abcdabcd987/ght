//! Bounded read-only qualification of remote thread coordinates.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

impl<T: Api> GitHub<T> {
    pub(super) fn thread_metadata(
        &self,
        number: u64,
        head: &str,
        base: &str,
    ) -> Result<(BTreeMap<u64, ThreadInfo>, bool)> {
        let mut threads = BTreeMap::new();
        let mut cursors = BTreeSet::new();
        let mut node_ids = BTreeSet::new();
        let mut after: Option<String> = None;
        let mut complete = false;
        for _ in 0..3 {
            let value = self.api("graphql", Some(json!({
                "query": "query($owner:String!,$name:String!,$number:Int!,$after:String) { repository(owner:$owner,name:$name) { nameWithOwner pullRequest(number:$number) { number headRefOid baseRefOid reviewThreads(first:100,after:$after) { totalCount pageInfo { hasNextPage endCursor } nodes { id path line diffSide isOutdated isResolved viewerCanResolve viewerCanUnresolve comments(first:1) { totalCount pageInfo { hasNextPage } nodes { fullDatabaseId replyTo { id } } } } } } } }",
                "variables": {"owner":self.repo.owner(),"name":self.repo.name(),"number":number,"after":after}
            })))?;
            ensure!(value.get("errors").is_none(), "thread query failed");
            let repo = &value["data"]["repository"];
            ensure!(
                repo["nameWithOwner"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&self.repo.to_string())),
                "thread repository mismatch"
            );
            let pr = &repo["pullRequest"];
            ensure!(pr["number"].as_u64() == Some(number), "thread PR mismatch");
            ensure!(
                pr["headRefOid"].as_str() == Some(head) && pr["baseRefOid"].as_str() == Some(base),
                "thread comparison changed"
            );
            let connection = &pr["reviewThreads"];
            let nodes = connection["nodes"].as_array().context("missing threads")?;
            ensure!(nodes.len() <= 100, "oversized thread page");
            for node in nodes {
                let id = node["id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .context("missing thread identity")?;
                ensure!(node_ids.insert(id.to_owned()), "duplicate thread identity");
                // This is a root lookup, deliberately not a complete comment feed.
                let comments = &node["comments"];
                ensure!(
                    comments["totalCount"].as_u64().is_some_and(|n| n > 0)
                        && comments["pageInfo"]["hasNextPage"].as_bool().is_some(),
                    "invalid thread comments metadata"
                );
                let roots = comments["nodes"]
                    .as_array()
                    .context("missing thread root")?;
                ensure!(roots.len() == 1, "missing/ambiguous thread root");
                let root = &roots[0];
                ensure!(
                    root.get("replyTo").is_some_and(Value::is_null),
                    "thread root is not a top-level comment"
                );
                let root_id = root["fullDatabaseId"]
                    .as_u64()
                    .or_else(|| root["fullDatabaseId"].as_str().and_then(|s| s.parse().ok()))
                    .filter(|&n| n > 0)
                    .context("invalid full comment ID")?;
                ensure!(!threads.contains_key(&root_id), "duplicate thread root");
                threads.insert(
                    root_id,
                    ThreadInfo {
                        node_id: id.into(),
                        root_id,
                        head_sha: head.into(),
                        base_sha: base.into(),
                        path: node["path"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                        side: match node["diffSide"].as_str() {
                            Some("LEFT") => Some(Side::Left),
                            Some("RIGHT") => Some(Side::Right),
                            _ => None,
                        },
                        line: node["line"]
                            .as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                            .filter(|&n| n > 0),
                        outdated: node["isOutdated"].as_bool(),
                        resolved: node["isResolved"].as_bool(),
                        can_resolve: node["viewerCanResolve"].as_bool(),
                        can_unresolve: node["viewerCanUnresolve"].as_bool(),
                    },
                );
            }
            let more = connection["pageInfo"]["hasNextPage"]
                .as_bool()
                .context("missing thread pagination")?;
            let total = connection["totalCount"]
                .as_u64()
                .context("missing thread count")?;
            ensure!(total >= threads.len() as u64, "inconsistent thread count");
            if !more {
                complete = total == threads.len() as u64;
                break;
            }
            let cursor = connection["pageInfo"]["endCursor"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("missing thread cursor")?;
            ensure!(cursors.insert(cursor.to_owned()), "repeated thread cursor");
            after = Some(cursor.to_owned());
        }
        let (final_head, final_base) = self.revisions(number)?;
        ensure!(
            final_head == head && final_base == base,
            "comparison changed during thread read"
        );
        Ok((threads, complete))
    }
}
