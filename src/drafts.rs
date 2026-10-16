//! Private, single-writer, atomic durable state. No disposable-cache operations.
use crate::domain::{LineAnchor, PullRequest, Repo, ReviewDecision, ReviewRequest, Submission};
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlineDraft {
    pub id: u64,
    pub anchor: LineAnchor,
    pub body: String,
    pub staged: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SubmissionState {
    Idle,
    /// Persisted BEFORE calling the network; process death cannot enable retry.
    Uncertain {
        payload: serde_json::Value,
        message: String,
    },
    Confirmed {
        receipt: Submission,
        payload: serde_json::Value,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewDraft {
    version: u32,
    pub head_sha: String,
    pub base_sha: String,
    pub review_body: String,
    pub comments: Vec<InlineDraft>,
    pub submission: SubmissionState,
}

impl ReviewDraft {
    pub fn new(head_sha: String, base_sha: String) -> Self {
        Self {
            version: 1,
            head_sha,
            base_sha,
            review_body: String::new(),
            comments: Vec::new(),
            submission: SubmissionState::Idle,
        }
    }
    pub fn prepare(&self, pr: &PullRequest, decision: ReviewDecision) -> Result<ReviewRequest> {
        ensure!(
            !matches!(self.submission, SubmissionState::Uncertain { .. }),
            "previous send is uncertain; inspect GitHub and the saved journal before retrying (see README)"
        );
        ReviewRequest::checked(
            pr,
            &self.head_sha,
            &self.base_sha,
            self.review_body.clone(),
            decision,
            self.comments
                .iter()
                .filter(|c| c.staged)
                .map(|c| (c.anchor.clone(), c.body.clone()))
                .collect(),
        )
    }
    pub fn has_text(&self) -> bool {
        !self.review_body.is_empty() || self.comments.iter().any(|c| !c.body.is_empty())
    }
    pub fn next_id(&self) -> u64 {
        self.comments
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }
    /// Clear only included compositions. Unstaged comments remain independent.
    pub fn confirmed(&mut self, request: &ReviewRequest, receipt: Submission) -> Result<()> {
        ensure!(
            matches!(self.submission, SubmissionState::Uncertain { .. }),
            "no pending send intent"
        );
        self.review_body.clear();
        self.comments.retain(|c| !c.staged);
        self.submission = SubmissionState::Confirmed {
            receipt,
            payload: serde_json::to_value(request)?,
        };
        Ok(())
    }
}

pub struct DraftStore {
    root: PathBuf,
    // Holding the descriptor holds the profile lock until this object drops.
    _lock: File,
}

impl DraftStore {
    pub fn new(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)
            .with_context(|| format!("create state directory {}", root.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
            // A first-run profile can create multiple ancestors. Persist their
            // directory entries before treating any later send journal as saved.
            for directory in root.canonicalize()?.ancestors() {
                File::open(directory)?.sync_all()?;
            }
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(root.join("profile.lock"))?;
        lock.try_lock_exclusive().context(
            "another ght instance owns this state directory; use a separate --state-dir",
        )?;
        Ok(Self { root, _lock: lock })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn path(&self, repo: &Repo, number: u64) -> PathBuf {
        // Parsed, normalized components cannot contain separators or dot traversal.
        self.root
            .join(repo.owner())
            .join(repo.name())
            .join(format!("{number}.json"))
    }
    pub fn load(&self, repo: &Repo, number: u64) -> Result<Option<ReviewDraft>> {
        let path = self.path(repo, number);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
        };
        let draft: ReviewDraft = serde_json::from_slice(&bytes)
            .with_context(|| format!("draft is unreadable; preserved at {}", path.display()))?;
        ensure!(
            draft.version == 1,
            "unsupported draft version {}; preserved at {}",
            draft.version,
            path.display()
        );
        Ok(Some(draft))
    }
    pub fn save(&self, repo: &Repo, number: u64, draft: &ReviewDraft) -> Result<()> {
        use std::io::Write;
        let path = self.path(repo, number);
        let parent = path.parent().context("missing draft parent")?;
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut tmp, draft)?;
        tmp.write_all(b"\n")?;
        tmp.as_file().sync_all()?;
        tmp.persist(&path)
            .with_context(|| format!("replace {}", path.display()))?;
        // Rename, new repository/owner directories, and file data have separate
        // durability boundaries on Unix. The profile ancestry was synced at open.
        #[cfg(unix)]
        for directory in [parent, parent.parent().unwrap(), &self.root] {
            File::open(directory)?.sync_all()?;
        }
        Ok(())
    }
    /// Explicit recovery command: preserve all original bytes, including journals.
    pub fn archive(&self, repo: &Repo, number: u64) -> Result<PathBuf> {
        let path = self.path(repo, number);
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let mut copy = tempfile::Builder::new()
            .prefix(&format!("{number}-archived-"))
            .suffix(".json")
            .tempfile_in(path.parent().context("missing parent")?)?;
        use std::io::Write;
        copy.write_all(&bytes)?;
        copy.as_file().sync_all()?;
        let (_, archive) = copy.keep()?;
        // Only remove the active name after a durable independent copy exists.
        #[cfg(unix)]
        File::open(path.parent().unwrap())?.sync_all()?;
        fs::remove_file(&path)?;
        #[cfg(unix)]
        File::open(path.parent().unwrap())?.sync_all()?;
        Ok(archive)
    }
}

#[cfg(test)]
#[path = "../tests/unit/drafts.rs"]
mod tests;
