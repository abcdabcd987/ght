//! Explicit, offline handoff. Neither operation has a publication capability.
use crate::{
    domain::{DiscussionKind, LineAnchor, PullRequest, Repo, ReviewDecision},
    drafts::{DraftStore, InlineDraft, ReviewDraft},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::json;
use std::{io::Read, path::Path};

pub fn snapshot(repo: &Repo, pr: &PullRequest, path: &Path) -> Result<()> {
    snapshot_with_images(repo, pr, path, &Default::default())
}

pub fn snapshot_with_images(
    repo: &Repo,
    pr: &PullRequest,
    path: &Path,
    images: &crate::description::Images,
) -> Result<()> {
    let s = &pr.summary;
    let c = &pr.context;
    let files = pr
        .files
        .iter()
        .map(|file| {
            json!({
                "filename":file.path, "previous_filename":file.previous_path,
                "status":file.status, "additions":file.additions, "deletions":file.deletions,
                "patch":file.patch,
            })
        })
        .collect::<Vec<_>>();
    let activity = pr
        .discussion
        .iter()
        .enumerate()
        .map(|(index, d)| {
            let kind = match &d.kind {
                DiscussionKind::Inline(_) => "inline".into(),
                DiscussionKind::Review(state) => format!("reviewed ({state:?})"),
                DiscussionKind::Conversation => "commented".into(),
            };
            let mut value = json!({"author":d.author,"body":d.body,"kind":kind,"date":d.posted_at,
                "identity":format!("{:?}",d.key(index))});
            if let Some(id) = d.id {
                value["id"] = json!(id)
            }
            if let DiscussionKind::Inline(loc) = &d.kind {
                value["path"] = json!(loc.path);
                value["line"] = json!(loc.line);
                value["side"] = json!(loc.side);
                value["parent"] = json!(loc.in_reply_to);
                if let Some(anchor) = loc.thread.as_ref().and_then(|t| t.anchor(pr)) {
                    value["commit"] = json!(anchor.head_sha());
                    value["path"] = json!(anchor.path());
                    value["line"] = json!(anchor.line());
                    value["side"] = json!(anchor.side());
                }
            }
            value
        })
        .collect::<Vec<_>>();
    let mut data = json!({
        "version":1, "repo":repo.to_string(), "number":s.number, "title":s.title,
        "author":s.author, "body":s.body, "head":s.head_sha, "base":pr.base_sha,
        "branch":c.head_branch,"target":c.base_branch, "state":c.state,
        "total":c.changed_files, "files":files, "activity":activity, "warnings":pr.warnings,
    });
    // Reserve the review first. An oversized image never breaks a readable PR.
    if !images.0.is_empty() {
        let used = serde_json::to_vec(&data)?.len();
        let budget = (32_usize * 1024 * 1024).saturating_sub(used + 32);
        data["images"] = json!(images.embedded(&s.body, budget));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut temp, &data)?;
    ensure!(
        temp.as_file().metadata()?.len() <= 32 * 1024 * 1024,
        "snapshot exceeds the web reader's 32 MiB limit"
    );
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .context("choose a new snapshot filename")?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handoff {
    version: u32,
    repo: String,
    number: u64,
    head: String,
    base: String,
    body: String,
    decision: ReviewDecision,
    comments: Vec<(LineAnchor, String)>,
}

pub fn import(
    store: &DraftStore,
    repo: &Repo,
    pr: &PullRequest,
    path: &Path,
) -> Result<ReviewDecision> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(2_097_153)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 2_097_152, "review exceeds 2 MiB");
    let handoff: Handoff = serde_json::from_slice(&bytes)?;
    ensure!(
        handoff.version == 1
            && handoff.repo == repo.to_string()
            && handoff.number == pr.summary.number,
        "wrong review format or PR"
    );
    let mut draft = ReviewDraft::new(handoff.head, handoff.base);
    draft.review_body = handoff.body;
    draft.comments = handoff
        .comments
        .into_iter()
        .enumerate()
        .map(|(i, (anchor, body))| InlineDraft {
            id: i as u64 + 1,
            anchor,
            body,
            staged: true,
        })
        .collect();
    draft.prepare(pr, handoff.decision)?;
    ensure!(
        store.load(repo, handoff.number)?.is_none(),
        "a native draft or journal already exists; inspect it first, or use an independent --state-dir"
    );
    store.save(repo, handoff.number, &draft)?;
    Ok(handoff.decision)
}
