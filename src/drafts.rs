//! Private atomic state with compare-and-swap saves across concurrent instances.
use crate::domain::{LineAnchor, PullRequest, Repo, ReviewDecision, ReviewRequest, Submission};
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::{self, File},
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
    // Shared with current versions; excludes old exclusive owners/maintenance.
    _lock: crate::state::LockGuard,
    maintenance: bool,
    observed: RefCell<BTreeMap<PathBuf, Observation>>,
}
enum Observation {
    Invalid,
    Valid(Option<Vec<u8>>),
}

impl DraftStore {
    pub fn new(root: PathBuf) -> Result<Self> {
        Self::open(root, false)
    }
    pub fn maintenance(root: PathBuf) -> Result<Self> {
        Self::open(root, true)
    }
    fn open(root: PathBuf, maintenance: bool) -> Result<Self> {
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
        let lock = crate::state::open_lock(&root.join("profile.lock"))?;
        if maintenance {
            lock.try_lock_exclusive()
                .context("Close other ght instances before archiving drafts or send journals")?;
        } else {
            FileExt::try_lock_shared(&lock)
                .context("An older ght instance or archive operation holds this profile exclusively; close it and relaunch")?;
        }
        Ok(Self {
            root,
            _lock: crate::state::LockGuard::new(lock),
            maintenance,
            observed: Default::default(),
        })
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
        self.load_document(path.clone(), |draft: &ReviewDraft| {
            ensure!(
                draft.version == 1,
                "unsupported draft version {}; preserved at {}",
                draft.version,
                path.display()
            );
            Ok(())
        })
    }
    pub(crate) fn load_document<T: serde::de::DeserializeOwned>(
        &self,
        path: PathBuf,
        validate: impl FnOnce(&T) -> Result<()>,
    ) -> Result<Option<T>> {
        // A failed load is not an observation permitting a later overwrite.
        self.observed
            .borrow_mut()
            .insert(path.clone(), Observation::Invalid);
        let bytes = match crate::state::bytes(&path)? {
            Some(bytes) => bytes,
            None => {
                self.observed
                    .borrow_mut()
                    .insert(path, Observation::Valid(None));
                return Ok(None);
            }
        };
        let draft: T = serde_json::from_slice(&bytes)
            .with_context(|| format!("draft is unreadable; preserved at {}", path.display()))?;
        validate(&draft)?;
        self.observed
            .borrow_mut()
            .insert(path, Observation::Valid(Some(bytes)));
        Ok(Some(draft))
    }
    pub fn save(&self, repo: &Repo, number: u64, draft: &ReviewDraft) -> Result<()> {
        self.save_document(self.path(repo, number), draft)
    }
    pub(crate) fn save_document(&self, path: PathBuf, draft: &impl Serialize) -> Result<()> {
        let _guard = crate::state::write_lock(&self.root)?;
        let current = crate::state::bytes(&path)?;
        let matches = match self.observed.borrow().get(&path) {
            Some(Observation::Valid(expected)) => expected == &current,
            Some(Observation::Invalid) => false,
            None => current.is_none(), // create-only without a prior load
        };
        ensure!(
            matches,
            "Draft changed in another instance (or could not be read). Text retained; x exports recovery. Reload only after preserving your changes."
        );
        let mut bytes = serde_json::to_vec_pretty(draft)?;
        bytes.push(b'\n');
        crate::state::replace(&self.root, &path, &bytes)?;
        self.observed
            .borrow_mut()
            .insert(path, Observation::Valid(Some(bytes)));
        Ok(())
    }
    /// Explicit recovery command: preserve all original bytes, including journals.
    pub fn archive(&self, repo: &Repo, number: u64) -> Result<PathBuf> {
        self.archive_document(self.path(repo, number))
    }
    pub fn archive_conversation(&self, repo: &Repo, number: u64) -> Result<PathBuf> {
        self.archive_document(crate::conversation::Book::path(self, repo, number))
    }
    pub(crate) fn archive_document(&self, path: PathBuf) -> Result<PathBuf> {
        ensure!(
            self.maintenance,
            "Archive requires exclusive maintenance mode; close running ght instances"
        );
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let mut copy = tempfile::Builder::new()
            .prefix(&format!(
                "{}-archived-",
                path.file_stem().unwrap().to_string_lossy()
            ))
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
