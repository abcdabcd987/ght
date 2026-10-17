//! Manual local reading progress. No draft, checkpoint, or publication authority.
use crate::domain::{PullRequest, Repo};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    version: u8,
    base: String,
    head: String,
    pub reviewed: BTreeSet<String>,
    #[serde(skip)]
    observed: Option<Vec<u8>>,
}
impl Progress {
    fn empty(pr: &PullRequest) -> Self {
        Self {
            version: 1,
            base: pr.base_sha.clone(),
            head: pr.summary.head_sha.clone(),
            reviewed: BTreeSet::new(),
            observed: None,
        }
    }
    pub fn path(root: &Path, repo: &Repo, number: u64) -> PathBuf {
        root.join(repo.owner())
            .join(repo.name())
            .join(format!("{number}.progress.json"))
    }
    pub fn load(root: &Path, repo: &Repo, pr: &PullRequest) -> Result<Self> {
        let path = Self::path(root, repo, pr.summary.number);
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::empty(pr)),
            Err(e) => return Err(e.into()),
        };
        let mut value: Self = serde_json::from_slice(&bytes)
            .context("local review progress unreadable; preserved")?;
        ensure!(
            value.version == 1,
            "unknown local review progress version; preserved"
        );
        if value.base != pr.base_sha || value.head != pr.summary.head_sha {
            value = Self::empty(pr);
        }
        value.observed = Some(bytes);
        Ok(value)
    }
    pub fn set_reviewed(
        &self,
        root: &Path,
        repo: &Repo,
        number: u64,
        path: &str,
        marked: bool,
    ) -> Result<Self> {
        let _guard = crate::state::write_lock(root)?;
        let current = crate::state::bytes(&Self::path(root, repo, number))?;
        let mut next = if let Some(bytes) = &current {
            let value: Self = serde_json::from_slice(bytes)
                .context("local review progress unreadable; preserved")?;
            ensure!(
                value.version == 1,
                "unknown local review progress version; preserved"
            );
            if value.base == self.base && value.head == self.head {
                value
            } else {
                ensure!(
                    current == self.observed,
                    "Another instance changed the progress comparison; refresh before marking"
                );
                self.clone()
            }
        } else {
            ensure!(
                self.observed.is_none(),
                "Progress changed outside this instance; refresh before marking"
            );
            self.clone()
        };
        if marked {
            next.reviewed.insert(path.into());
        } else {
            next.reviewed.remove(path);
        }
        next.save(root, repo, number)?;
        next.observed = crate::state::bytes(&Self::path(root, repo, number))?;
        Ok(next)
    }
    fn save(&self, root: &Path, repo: &Repo, number: u64) -> Result<()> {
        let path = Self::path(root, repo, number);
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        file.persist(&path)?;
        #[cfg(unix)]
        for directory in [parent, parent.parent().unwrap(), root] {
            fs::File::open(directory)?.sync_all()?;
        }
        Ok(())
    }
}
