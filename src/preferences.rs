//! View preferences have their own file and never share the review journal.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
pub enum DiffLayout {
    #[default]
    Unified,
    Split,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub version: u8,
    pub layout: DiffLayout,
    pub all_files: bool,
    pub markdown: bool,
    pub show_comments: bool,
    pub tree: bool,
    pub sidebar_width: u16,
    pub theme: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            layout: DiffLayout::Unified,
            all_files: false,
            markdown: true,
            show_comments: true,
            tree: false,
            sidebar_width: 38,
            theme: "github-dark-default".into(),
        }
    }
}
impl Preferences {
    pub fn load(root: &Path) -> Result<Self> {
        match fs::read(root.join("view.json")) {
            Ok(bytes) => {
                let mut value: Self =
                    serde_json::from_slice(&bytes).context("view.json is unreadable; preserved")?;
                ensure!(value.version == 1, "unknown view.json version; preserved");
                value.sidebar_width = value.sidebar_width.clamp(16, 200);
                Ok(value)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        let _guard = crate::state::write_lock(root)?;
        // Atomic last explicit preference change wins, but never replace an
        // unreadable/future configuration installed by another running version.
        Self::load(root)?;
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        file.persist(root.join("view.json"))?;
        #[cfg(unix)]
        fs::File::open(root)?.sync_all()?;
        Ok(())
    }
}
#[cfg(test)]
#[path = "../tests/unit/preferences.rs"]
mod tests;
