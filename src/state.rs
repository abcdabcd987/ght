//! Short cross-process transactions for private profile data; never network work.
use anyhow::{Context, Result};
use fs2::FileExt;
use std::{
    fs::{self, File, OpenOptions},
    path::Path,
};

pub(crate) fn open_lock(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}
/// Explicit unlock matters when another thread forks while this descriptor is
/// open: closing our copy alone can leave the shared file description locked
/// until that child execs. The guard, not incidental descriptor copies, owns it.
pub struct LockGuard(File);
impl LockGuard {
    pub(crate) fn new(file: File) -> Self {
        Self(file)
    }
}
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}
pub(crate) fn write_lock(root: &Path) -> Result<LockGuard> {
    let lock = open_lock(&root.join("write.lock"))?;
    lock.try_lock_exclusive()
        .context("Another instance is saving; text retained. Try saving again.")?;
    Ok(LockGuard::new(lock))
}
pub(crate) fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}
pub(crate) fn replace(root: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().context("missing state parent")?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)
        .with_context(|| format!("replace {}", path.display()))?;
    #[cfg(unix)]
    for directory in parent.ancestors() {
        File::open(directory)?.sync_all()?;
        if directory == root {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/concurrent_instances.rs"]
mod tests;
