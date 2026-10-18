use super::*;
use crate::conversation::{Action, Operation, Receipt, Target};

fn membership(api: &impl Api, value: &Value, repo: &Repo, number: u64, kind: &str) -> bool {
    value.as_str().is_some_and(|actual| {
        actual.eq_ignore_ascii_case(&api.resource_url(&format!("repos/{repo}/{kind}/{number}")))
    })
}
impl<T: Api> GitHub<T> {
    /// Caller journals intent first. Every error is conservatively uncertain;
    /// neither this adapter nor the driver retries a mutation.
    pub fn submit_conversation(&self, op: &Operation) -> Result<Receipt> {
        op.validate()?;
        ensure!(
            op.repo == self.repo.to_string(),
            "operation repository mismatch"
        );
        ensure!(
            self.account()? == op.account,
            "GitHub account changed; refusing action"
        );
        match &op.action {
            Action::Reply(draft) => {
                let endpoint = match draft.target {
                    Target::Pr => {
                        let pr = self.api(&self.endpoint(&format!("pulls/{}", op.number)), None)?;
                        ensure!(
                            pr["number"].as_u64() == Some(op.number)
                                && membership(
                                    &self.api, &pr["url"], &self.repo, op.number, "pulls"
                                ),
                            "PR membership mismatch"
                        );
                        self.endpoint(&format!("issues/{}/comments", op.number))
                    }
                    Target::Inline { root_id } => {
                        let root =
                            self.api(&self.endpoint(&format!("pulls/comments/{root_id}")), None)?;
                        ensure!(
                            root["id"].as_u64() == Some(root_id)
                                && root.get("in_reply_to_id").is_none_or(Value::is_null)
                                && membership(
                                    &self.api,
                                    &root["pull_request_url"],
                                    &self.repo,
                                    op.number,
                                    "pulls"
                                ),
                            "root comment does not belong to this PR, or is itself a reply"
                        );
                        self.endpoint(&format!("pulls/{}/comments/{root_id}/replies", op.number))
                    }
                };
                let response = self.api(&endpoint, Some(json!({"body":draft.body})))?;
                ensure!(
                    response["body"].as_str() == Some(&draft.body)
                        && response["user"]["login"].as_str() == Some(&op.account),
                    "comment receipt body/account mismatch; outcome uncertain"
                );
                match draft.target {
                    Target::Pr => ensure!(
                        membership(
                            &self.api,
                            &response["issue_url"],
                            &self.repo,
                            op.number,
                            "issues"
                        ),
                        "comment receipt PR mismatch"
                    ),
                    Target::Inline { root_id } => ensure!(
                        membership(
                            &self.api,
                            &response["pull_request_url"],
                            &self.repo,
                            op.number,
                            "pulls"
                        ) && response["in_reply_to_id"].as_u64() == Some(root_id),
                        "reply receipt target mismatch"
                    ),
                }
                let id = response["id"]
                    .as_u64()
                    .filter(|&n| n > 0)
                    .context("missing comment receipt ID")?;
                let url = response["html_url"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .context("missing comment receipt URL")?
                    .to_owned();
                Ok(Receipt::Comment { id, url })
            }
            Action::Resolve { thread_id } | Action::Unresolve { thread_id } => {
                let resolve = matches!(&op.action, Action::Resolve { .. });
                let value = self.api("graphql", Some(json!({
                    "query":"query($id:ID!) { node(id:$id) { ... on PullRequestReviewThread { id isResolved viewerCanResolve viewerCanUnresolve pullRequest { number repository { nameWithOwner } } } } }",
                    "variables":{"id":thread_id}
                })))?;
                ensure!(value.get("errors").is_none(), "thread preflight failed");
                let node = &value["data"]["node"];
                ensure!(
                    node["id"].as_str() == Some(thread_id)
                        && node["isResolved"].as_bool() == Some(!resolve)
                        && node[if resolve {
                            "viewerCanResolve"
                        } else {
                            "viewerCanUnresolve"
                        }]
                        .as_bool()
                            == Some(true),
                    "thread unavailable, resolution state changed, or action not permitted"
                );
                ensure!(
                    node["pullRequest"]["number"].as_u64() == Some(op.number)
                        && node["pullRequest"]["repository"]["nameWithOwner"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(&op.repo)),
                    "thread belongs to a different PR"
                );
                let query = if resolve {
                    "mutation($id:ID!) { resolveReviewThread(input:{threadId:$id}) { thread { id isResolved viewerCanResolve viewerCanUnresolve } } }"
                } else {
                    "mutation($id:ID!) { unresolveReviewThread(input:{threadId:$id}) { thread { id isResolved viewerCanResolve viewerCanUnresolve } } }"
                };
                let value = self.api(
                    "graphql",
                    Some(json!({
                        "query":query,
                        "variables":{"id":thread_id}
                    })),
                )?;
                ensure!(
                    value.get("errors").is_none(),
                    "resolution failed; outcome uncertain"
                );
                let node = &value["data"][if resolve {
                    "resolveReviewThread"
                } else {
                    "unresolveReviewThread"
                }]["thread"];
                ensure!(
                    node["id"].as_str() == Some(thread_id)
                        && node["isResolved"].as_bool() == Some(resolve),
                    "resolution receipt mismatch; outcome uncertain"
                );
                let can_resolve = node["viewerCanResolve"].as_bool();
                let can_unresolve = node["viewerCanUnresolve"].as_bool();
                Ok(if resolve {
                    Receipt::Resolved {
                        thread_id: thread_id.clone(),
                        can_resolve,
                        can_unresolve,
                    }
                } else {
                    Receipt::Unresolved {
                        thread_id: thread_id.clone(),
                        can_resolve,
                        can_unresolve,
                    }
                })
            }
        }
    }
}
