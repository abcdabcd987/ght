//! Exact-object Git reads in an app-owned bare cache. No checkout or source execution.
use crate::{
    domain::*,
    process::{self, Progress},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const CONFIG: &str = "[core]\n\trepositoryformatversion = 1\n\tbare = true\n\tfilemode = true\n";
const MAX_FILE: usize = 16 * 1024 * 1024;
const MAX_ROWS: usize = 200_000;
const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;
fn charge(lines: &[DiffLine], remaining: &mut (usize, usize)) -> bool {
    let bytes = lines.iter().map(|l| l.text.len()).sum::<usize>();
    if lines.len() > remaining.0 || bytes > remaining.1 {
        return false;
    }
    remaining.0 -= lines.len();
    remaining.1 -= bytes;
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Oid(String);
impl TryFrom<String> for Oid {
    type Error = anyhow::Error;
    fn try_from(value: String) -> Result<Self> {
        ensure!(
            value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()),
            "expected a full Git SHA-1"
        );
        Ok(Self(value.to_ascii_lowercase()))
    }
}
impl From<Oid> for String {
    fn from(value: Oid) -> Self {
        value.0
    }
}
impl Oid {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn short(&self) -> &str {
        &self.0[..8]
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub number: u64,
    pub base: Oid,
    pub head: Oid,
}
impl Snapshot {
    pub fn from_pr(pr: &PullRequest) -> Result<Self> {
        Ok(Self {
            number: pr.summary.number,
            base: pr.base_sha.clone().try_into()?,
            head: pr.summary.head_sha.clone().try_into()?,
        })
    }
    pub fn matches(&self, pr: &PullRequest) -> bool {
        self.number == pr.summary.number
            && self.base.as_str().eq_ignore_ascii_case(&pr.base_sha)
            && self
                .head
                .as_str()
                .eq_ignore_ascii_case(&pr.summary.head_sha)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    pub snapshot: Snapshot,
    pub merge_base: Oid,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub oid: Oid,
    pub mode: String,
    pub kind: String,
}
pub type Tree = BTreeMap<String, Entry>;
#[derive(Clone)]
pub struct Ready {
    pub comparison: Comparison,
    pub old: Tree,
    pub new: Tree,
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub path: String,
    pub line: u32,
    pub text: String,
}
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub limited: bool,
    pub query: String,
}
pub struct Recovery {
    pub files: Vec<ChangedFile>,
    pub notes: Vec<String>,
    pub projection: Option<Box<crate::projection::PreparedView>>,
    pub syntax_contexts: HashMap<String, crate::syntax::FileContext>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextSize {
    Expanded,
    Full,
}
impl ContextSize {
    pub fn label(self) -> &'static str {
        match self {
            Self::Expanded => "30-line context",
            Self::Full => "full file",
        }
    }
}
#[derive(Clone)]
pub struct LocalDocument {
    pub title: String,
    pub files: Vec<ChangedFile>,
    pub line: Option<(Side, u32)>,
    pub syntax_contexts: HashMap<String, crate::syntax::FileContext>,
}

pub struct GitStore {
    root: PathBuf,
    state: PathBuf,
    remote: String,
    host: String,
    #[cfg(test)]
    file_transport: bool,
}
impl GitStore {
    fn config(&self) -> String {
        format!(
            "{CONFIG}[remote \"origin\"]\n\turl = {}\n\tpromisor = true\n\tpartialclonefilter = blob:none\n",
            self.remote
        )
    }
    pub fn new(profile: &Path, repo: &Repo, host: &str) -> Result<Self> {
        ensure!(
            !host.is_empty()
                && host.len() <= 253
                && host.split('.').all(|s| !s.is_empty()
                    && s.len() <= 63
                    && !s.starts_with('-')
                    && !s.ends_with('-')
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            "invalid Git host"
        );
        Ok(Self {
            root: profile
                .join("git-cache")
                .join(repo.owner())
                .join(format!("{}.git", repo.name())),
            state: profile
                .join("reviewed")
                .join(repo.owner())
                .join(repo.name()),
            remote: format!("https://{host}/{repo}.git"),
            host: host.into(),
            #[cfg(test)]
            file_transport: false,
        })
    }
    pub fn path(&self) -> &Path {
        &self.root
    }
    /// Worker-only, cancellable ownership of a complete cache action. The lock
    /// lives beside (not inside) the directory that init publishes atomically.
    pub fn action_lock(
        &self,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<crate::state::LockGuard> {
        use fs2::FileExt;
        private_dirs(self.root.parent().context("missing Git cache parent")?)?;
        let lock = crate::state::open_lock(&self.root.with_extension("lock"))?;
        let start = std::time::Instant::now();
        loop {
            ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
            match lock.try_lock_exclusive() {
                Ok(()) => return Ok(crate::state::LockGuard::new(lock)),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    ensure!(
                        start.elapsed() < Duration::from_secs(120),
                        "Git cache busy in another instance; retry preparation"
                    );
                    *progress.lock().unwrap() =
                        "Git: waiting for another instance's cache action…".into();
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    pub fn comparison_path(&self, snapshot: &Snapshot) -> PathBuf {
        self.root
            .parent()
            .unwrap()
            .join(format!(
                "{}.comparisons",
                self.root.file_name().unwrap().to_string_lossy()
            ))
            .join(format!(
                "{}-{}-{}.json",
                snapshot.number,
                snapshot.base.as_str(),
                snapshot.head.as_str()
            ))
    }
    fn command(&self) -> Result<Command> {
        let mut cmd = Command::new("git");
        // Ignore inherited Git configuration, tracing, helpers and object overrides.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(key);
            }
        }
        cmd.env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_HOST", &self.host)
            .env_remove("GH_DEBUG")
            .env_remove("SSH_ASKPASS")
            .env("LC_ALL", "C");
        cmd.arg("--no-lazy-fetch").arg("--no-pager");
        for value in [
            "core.hooksPath=/dev/null",
            "core.attributesFile=/dev/null",
            "credential.helper=",
            "credential.interactive=false",
            "http.followRedirects=false",
            "protocol.allow=never",
            "protocol.https.allow=always",
            "fetch.recurseSubmodules=false",
            "submodule.recurse=false",
            "gc.auto=0",
            "maintenance.auto=false",
            "fetch.writeCommitGraph=false",
            // Promisor commits do not imply their blobs are present. Advertising
            // those commits as haves can make an explicit blob fetch return none.
            "fetch.negotiationAlgorithm=noop",
        ] {
            cmd.args(["-c", value]);
        }
        cmd.args([
            "-c",
            &format!(
                "credential.https://{}.helper=!gh auth git-credential",
                self.host
            ),
        ]);
        #[cfg(test)]
        if self.file_transport {
            cmd.args(["-c", "protocol.file.allow=always"]);
        }
        if self.root.exists() {
            ensure!(
                fs::symlink_metadata(self.root.join("commondir"))
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                "external Git common directory is unsupported"
            );
            ensure!(
                fs::read(self.root.join("config"))? == self.config().as_bytes(),
                "managed Git configuration was modified; refusing it"
            );
            ensure!(
                !self.root.join("objects/info/alternates").exists(),
                "external Git object alternates are unsupported"
            );
            ensure!(
                fs::read_to_string(self.root.join("ght-owner"))? == self.remote,
                "Git cache ownership/transport mismatch"
            );
            cmd.arg("--git-dir").arg(&self.root);
        }
        Ok(cmd)
    }
    fn init(&self, cancel: &AtomicBool, progress: &Progress) -> Result<()> {
        if self.root.exists() {
            self.command()?;
            ensure!(
                process::disk_bytes(&self.root)? <= process::CACHE_LIMIT,
                "Git cache exceeds 2 GiB budget"
            );
            return Ok(());
        }
        let parent = self.root.parent().context("missing cache parent")?;
        private_dirs(parent)?;
        ensure!(
            fs2::available_space(parent)? > 512 * 1024 * 1024,
            "less than 512 MiB free; Git preparation paused"
        );
        // Initialize away from the published name; interrupted init is not ready.
        let temp = tempfile::tempdir_in(parent)?;
        let mut cmd = self.command()?;
        cmd.args(["init", "--bare", "--template="]).arg(temp.path());
        process::run(
            cmd,
            None,
            cancel,
            Duration::from_secs(30),
            Some(progress.clone()),
            None,
        )?;
        fs::write(temp.path().join("config"), self.config())?;
        fs::write(temp.path().join("ght-owner"), &self.remote)?;
        fs::rename(temp.path(), &self.root)?;
        Ok(())
    }
    fn run(
        &self,
        args: &[&str],
        input: Option<&[u8]>,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<Vec<u8>> {
        let mut cmd = self.command()?;
        cmd.args(args);
        process::run(
            cmd,
            input,
            cancel,
            Duration::from_secs(120),
            Some(progress.clone()),
            Some(&self.root),
        )
    }
    fn missing(
        &self,
        objects: &[Oid],
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<Vec<Oid>> {
        if objects.is_empty() {
            return Ok(Vec::new());
        }
        let input = objects
            .iter()
            .map(|o| format!("{}\n", o.as_str()))
            .collect::<String>();
        let out = self.run(
            &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
            Some(input.as_bytes()),
            cancel,
            progress,
        )?;
        let text = std::str::from_utf8(&out)?;
        ensure!(
            text.lines().count() == objects.len(),
            "incomplete object availability result"
        );
        Ok(text
            .lines()
            .zip(objects)
            .filter(|(line, _)| line.ends_with(" missing"))
            .map(|(_, oid)| oid.clone())
            .collect())
    }
    fn fetch(
        &self,
        objects: &[Oid],
        shallow: bool,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<()> {
        let mut objects = objects.to_vec();
        objects.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        objects.dedup();
        let missing = self.missing(&objects, cancel, progress)?;
        for (i, batch) in missing.chunks(64).enumerate() {
            ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
            *progress.lock().unwrap() = format!(
                "Git: fetching {} objects ({}/{})",
                batch.len(),
                i * 64,
                missing.len()
            );
            let mut args = vec![
                "fetch",
                "--progress",
                "--no-tags",
                "--no-write-fetch-head",
                "--no-recurse-submodules",
                "--filter=blob:none",
            ];
            if shallow {
                args.push("--depth=1");
            }
            args.push("origin");
            args.extend(batch.iter().map(Oid::as_str));
            self.run(&args, None, cancel, progress)?;
            ensure!(
                self.missing(batch, cancel, progress)?.is_empty(),
                "remote did not supply requested exact objects"
            );
        }
        Ok(())
    }
    pub fn prepare(
        &self,
        comparison: Comparison,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<Ready> {
        *progress.lock().unwrap() = "Git: preparing private object cache".into();
        self.init(cancel, progress)?;
        self.fetch(
            &[
                comparison.merge_base.clone(),
                comparison.snapshot.head.clone(),
            ],
            true,
            cancel,
            progress,
        )?;
        for oid in [&comparison.merge_base, &comparison.snapshot.head] {
            ensure!(
                self.run(&["cat-file", "-t", oid.as_str()], None, cancel, progress)? == b"commit\n",
                "requested revision is not a commit"
            );
            self.run(
                &[
                    "update-ref",
                    &format!("refs/ght/objects/{}", oid.as_str()),
                    oid.as_str(),
                ],
                None,
                cancel,
                progress,
            )?;
        }
        let old = self.tree(&comparison.merge_base, cancel, progress)?;
        let new = self.tree(&comparison.snapshot.head, cancel, progress)?;
        Ok(Ready {
            comparison,
            old,
            new,
        })
    }
    fn tree(&self, oid: &Oid, cancel: &AtomicBool, progress: &Progress) -> Result<Tree> {
        let bytes = self.run(
            &["ls-tree", "-r", "-z", "--full-tree", oid.as_str()],
            None,
            cancel,
            progress,
        )?;
        let mut tree = Tree::new();
        for record in bytes.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let tab = record
                .iter()
                .position(|&b| b == b'\t')
                .context("invalid tree record")?;
            let mut fields = std::str::from_utf8(&record[..tab])?.split(' ');
            let mode = fields.next().context("missing mode")?.to_string();
            let kind = fields.next().context("missing kind")?.to_string();
            let oid = fields
                .next()
                .context("missing object")?
                .to_string()
                .try_into()?;
            let path = std::str::from_utf8(&record[tab + 1..])
                .context("non-UTF8 Git paths unsupported")?
                .to_string();
            tree.insert(path, Entry { oid, mode, kind });
        }
        Ok(tree)
    }
    fn blob(
        &self,
        entry: Option<&Entry>,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<Vec<u8>> {
        let Some(entry) = entry else {
            return Ok(Vec::new());
        };
        ensure!(
            entry.kind == "blob" && matches!(entry.mode.as_str(), "100644" | "100755"),
            "symlink/gitlink content is not a regular text file"
        );
        self.fetch(std::slice::from_ref(&entry.oid), false, cancel, progress)?;
        let size = self.run(
            &["cat-file", "-s", entry.oid.as_str()],
            None,
            cancel,
            progress,
        )?;
        ensure!(
            std::str::from_utf8(&size)?.trim().parse::<usize>()? <= MAX_FILE,
            "file exceeds 16 MiB read limit"
        );
        let bytes = self.run(
            &["cat-file", "blob", entry.oid.as_str()],
            None,
            cancel,
            progress,
        )?;
        ensure!(!bytes.contains(&0), "binary file (no textual diff)");
        std::str::from_utf8(&bytes).context("non-UTF8 content (no textual diff)")?;
        Ok(bytes)
    }
    fn source_blobs(
        &self,
        objects: &[Oid],
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<BTreeMap<String, String>> {
        let mut result = BTreeMap::new();
        if objects.is_empty() {
            return Ok(result);
        }
        let input = objects
            .iter()
            .map(|o| format!("{}\n", o.as_str()))
            .collect::<String>();
        let output = self.run(
            &[
                "cat-file",
                "--batch-check=%(objectname) %(objecttype) %(objectsize)",
            ],
            Some(input.as_bytes()),
            cancel,
            progress,
        )?;
        let mut batch = Vec::new();
        let mut bytes = 0;
        let mut total = 0;
        let read_batch = |batch: &mut Vec<(String, usize)>,
                          result: &mut BTreeMap<String, String>|
         -> Result<()> {
            if batch.is_empty() {
                return Ok(());
            }
            let input = batch
                .iter()
                .map(|(s, _)| format!("{s}\n"))
                .collect::<String>();
            let output = self.run(
                &["cat-file", "--batch"],
                Some(input.as_bytes()),
                cancel,
                progress,
            )?;
            let mut rest = output.as_slice();
            for (expected, expected_size) in batch.drain(..) {
                let end = rest
                    .iter()
                    .position(|&b| b == b'\n')
                    .context("invalid batch header")?;
                let fields = std::str::from_utf8(&rest[..end])?
                    .split(' ')
                    .collect::<Vec<_>>();
                ensure!(
                    fields.len() == 3 && fields[0] == expected && fields[1] == "blob",
                    "batch source identity mismatch"
                );
                let size: usize = fields[2].parse()?;
                ensure!(size == expected_size, "batch source size changed");
                rest = &rest[end + 1..];
                ensure!(
                    size < rest.len() && rest[size] == b'\n',
                    "incomplete batch source"
                );
                let text = std::str::from_utf8(&rest[..size])
                    .context("non-UTF8 API source cannot be qualified")?;
                ensure!(
                    !text.contains('\0'),
                    "binary API source cannot be qualified"
                );
                result.insert(expected, text.into());
                rest = &rest[size + 1..];
            }
            ensure!(rest.is_empty(), "unexpected batch content");
            Ok(())
        };
        let records = std::str::from_utf8(&output)?.lines().collect::<Vec<_>>();
        ensure!(
            records.len() == objects.len(),
            "incomplete source size result"
        );
        for (record, expected) in records.into_iter().zip(objects) {
            let fields = record.split(' ').collect::<Vec<_>>();
            ensure!(
                fields.len() == 3 && fields[0] == expected.as_str() && fields[1] == "blob",
                "missing source blob"
            );
            let size: usize = fields[2].parse()?;
            ensure!(
                size <= MAX_FILE,
                "API source exceeds 16 MiB qualification limit"
            );
            total += size;
            ensure!(
                total <= 128 * 1024 * 1024,
                "API source verification exceeds 128 MiB budget"
            );
            if bytes + size > 32 * 1024 * 1024 {
                read_batch(&mut batch, &mut result)?;
                bytes = 0;
            }
            bytes += size;
            batch.push((fields[0].into(), size));
        }
        read_batch(&mut batch, &mut result)?;
        Ok(result)
    }
    #[allow(clippy::too_many_arguments)]
    fn file_with_context(
        &self,
        ready: &Ready,
        path: &str,
        previous: Option<&str>,
        context: usize,
        syntax_budget: Option<crate::syntax::ContextBudget>,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<(ChangedFile, Option<crate::syntax::FileContext>)> {
        let old = ready.old.get(previous.unwrap_or(path));
        let new = ready.new.get(path);
        ensure!(
            old.is_some() || new.is_some(),
            "path absent in exact comparison"
        );
        let mut objects = Vec::new();
        for entry in [old, new].into_iter().flatten() {
            ensure!(
                entry.kind == "blob" && matches!(entry.mode.as_str(), "100644" | "100755"),
                "symlink/gitlink content is not a regular text file"
            );
            if !objects.contains(&entry.oid) {
                objects.push(entry.oid.clone());
            }
        }
        self.fetch(&objects, false, cancel, progress)?;
        let sources = self.source_blobs(&objects, cancel, progress)?;
        // Absence is an actual missing tree side, never a failed object read.
        let source = |entry: Option<&Entry>| -> Result<&str> {
            entry.map_or(Ok(""), |e| {
                sources
                    .get(e.oid.as_str())
                    .map(String::as_str)
                    .context("missing source blob")
            })
        };
        let old_text = source(old)?;
        let new_text = source(new)?;
        ensure!(
            old_text.bytes().filter(|&b| b == b'\n').count()
                + new_text.bytes().filter(|&b| b == b'\n').count()
                <= MAX_ROWS,
            "file exceeds 200,000 source-row budget"
        );
        let lines = if old_text == new_text {
            if context < MAX_ROWS {
                Vec::new()
            } else {
                new_text
                    .lines()
                    .enumerate()
                    .map(|(i, text)| DiffLine {
                        kind: LineKind::Context,
                        old_line: Some(i as u32 + 1),
                        new_line: Some(i as u32 + 1),
                        text: format!(" {text}"),
                    })
                    .collect()
            }
        } else {
            // Empty-tree entries need a real empty blob; no revspec/path interpolation.
            let empty = if old.is_none() || new.is_none() {
                String::from_utf8(self.run(
                    &["hash-object", "-w", "--stdin"],
                    Some(b""),
                    cancel,
                    progress,
                )?)?
            } else {
                String::new()
            };
            let a = old.map_or(empty.trim(), |e| e.oid.as_str());
            let b = new.map_or(empty.trim(), |e| e.oid.as_str());
            let bytes = self.run(
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-color",
                    "--no-renames",
                    &format!("--unified={context}"),
                    a,
                    b,
                    "--",
                ],
                None,
                cancel,
                progress,
            )?;
            let text = std::str::from_utf8(&bytes)?;
            let patch = text
                .lines()
                .skip_while(|l| !l.starts_with("@@ "))
                .collect::<Vec<_>>()
                .join("\n");
            ensure!(!patch.is_empty(), "Git did not produce a textual patch");
            parse_patch(&patch)?
        };
        let syntax_context = if context < MAX_ROWS
            && !cancel.load(Ordering::Relaxed)
            && let Some(budget) = syntax_budget
        {
            let ctx = crate::syntax::context::build_file_context(
                path,
                &lines,
                old.map(|_| old_text),
                new.map(|_| new_text),
                &budget,
            );
            (!ctx.is_empty()).then_some(ctx)
        } else {
            None
        };
        let file = ChangedFile {
            path: path.into(),
            previous_path: previous.map(str::to_string),
            status: if old.is_none() {
                "added"
            } else if new.is_none() {
                "removed"
            } else {
                "modified"
            }
            .into(),
            additions: lines.iter().filter(|l| l.kind == LineKind::Added).count() as u64,
            deletions: lines.iter().filter(|l| l.kind == LineKind::Removed).count() as u64,
            lines,
            patch: None,
            coverage: PatchCoverage::Local,
            review_lines: Some(Vec::new()),
        };
        Ok((file, syntax_context))
    }
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn file(
        &self,
        ready: &Ready,
        path: &str,
        previous: Option<&str>,
        context: usize,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<ChangedFile> {
        Ok(self
            .file_with_context(ready, path, previous, context, None, cancel, progress)?
            .0)
    }
    /// Qualify the proposed comparison against every known path. API patches
    /// are also verified against exact old/new source before any recovery.
    pub fn recover(
        &self,
        ready: &Ready,
        files: &[ChangedFile],
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<Recovery> {
        ensure!(
            ready.comparison.merge_base != ready.comparison.snapshot.head
                || files.iter().all(|f| f.additions == 0 && f.deletions == 0),
            "comparison merge base equals head but API reports changes; historical PR comparison is not qualified"
        );
        for file in files {
            let old = ready
                .old
                .get(file.previous_path.as_deref().unwrap_or(&file.path));
            let new = ready.new.get(&file.path);
            ensure!(
                match file.status.as_str() {
                    "added" => old.is_none() && new.is_some(),
                    "removed" => old.is_some() && new.is_none(),
                    "renamed" | "modified" | "changed" => old.is_some() && new.is_some(),
                    _ => old.is_some() || new.is_some(),
                },
                "local comparison disagrees with API file identity: {}",
                safe_text(&file.path)
            );
        }
        let mut objects = Vec::new();
        for file in files {
            for entry in [
                ready
                    .old
                    .get(file.previous_path.as_deref().unwrap_or(&file.path)),
                ready.new.get(&file.path),
            ]
            .into_iter()
            .flatten()
            {
                if entry.kind == "blob" {
                    objects.push(entry.oid.clone());
                }
            }
        }
        objects.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        objects.dedup();
        self.fetch(&objects, false, cancel, progress)?;
        let mut api_objects = Vec::new();
        for file in files.iter().filter(|f| !f.lines.is_empty()) {
            for entry in [
                ready
                    .old
                    .get(file.previous_path.as_deref().unwrap_or(&file.path)),
                ready.new.get(&file.path),
            ]
            .into_iter()
            .flatten()
            {
                ensure!(
                    entry.kind == "blob",
                    "API patch on a gitlink is unsupported"
                );
                api_objects.push(entry.oid.clone());
            }
        }
        api_objects.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        api_objects.dedup();
        *progress.lock().unwrap() = "Git: validating API source against local objects".into();
        let blobs = self.source_blobs(&api_objects, cancel, progress)?;
        let total_diff_lines: usize = files
            .iter()
            .map(|f| f.lines.len().max((f.additions + f.deletions) as usize))
            .sum();
        let syntax_budget = crate::syntax::ContextBudget::for_pr(files.len(), total_diff_lines);
        let mut syntax_contexts = HashMap::new();
        let mut syntax_bytes = 0usize;
        // Whole available API source, not only +/- totals, qualifies the comparison.
        for file in files.iter().filter(|f| !f.lines.is_empty()) {
            let text = |entry: Option<&Entry>| {
                entry
                    .and_then(|e| blobs.get(e.oid.as_str()))
                    .map_or("", String::as_str)
            };
            let old_entry = ready
                .old
                .get(file.previous_path.as_deref().unwrap_or(&file.path));
            let new_entry = ready.new.get(&file.path);
            let old_source = text(old_entry);
            let new_source = text(new_entry);
            let old: Vec<_> = old_source.lines().collect();
            let new: Vec<_> = new_source.lines().collect();
            for line in &file.lines {
                let text = line.text.get(1..).unwrap_or("");
                if let Some(n) = line.old_line {
                    ensure!(
                        old.get(n as usize - 1) == Some(&text),
                        "local LEFT source disagrees with API: {}",
                        safe_text(&file.path)
                    );
                }
                if let Some(n) = line.new_line {
                    ensure!(
                        new.get(n as usize - 1) == Some(&text),
                        "local RIGHT source disagrees with API: {}",
                        safe_text(&file.path)
                    );
                }
            }
            if !cancel.load(Ordering::Relaxed)
                && syntax_bytes < crate::syntax::context::MAX_PR_CONTEXT_BYTES
            {
                let ctx = crate::syntax::context::build_file_context(
                    &file.path,
                    &file.lines,
                    old_entry.map(|_| old_source),
                    new_entry.map(|_| new_source),
                    &syntax_budget,
                );
                let size = ctx.approx_bytes();
                if !ctx.is_empty()
                    && syntax_bytes + size <= crate::syntax::context::MAX_PR_CONTEXT_BYTES
                {
                    syntax_bytes += size;
                    syntax_contexts.insert(file.path.clone(), ctx);
                }
            }
        }
        let mut recovered = Vec::new();
        let mut remaining = (MAX_ROWS, MAX_DECODED_BYTES);
        let mut notes = Vec::new();
        let missing: Vec<_> = files
            .iter()
            .filter(|f| f.coverage.is_unavailable())
            .collect();
        for (i, file) in missing.iter().enumerate() {
            *progress.lock().unwrap() =
                format!("Git: recovering patches {}/{}", i + 1, missing.len());
            let want_ctx = (syntax_bytes < crate::syntax::context::MAX_PR_CONTEXT_BYTES)
                .then_some(syntax_budget);
            match self.file_with_context(
                ready,
                &file.path,
                file.previous_path.as_deref(),
                3,
                want_ctx,
                cancel,
                progress,
            ) {
                Ok((mut local, ctx))
                    if local.additions == file.additions && local.deletions == file.deletions =>
                {
                    if !charge(&local.lines, &mut remaining) {
                        notes.push(format!(
                            "{}: recovered source exceeds 200,000-row / 64 MiB aggregate limit",
                            safe_text(&file.path)
                        ));
                        continue;
                    }
                    local.status = file.status.clone();
                    local.review_lines = Some(
                        file.review_lines
                            .clone()
                            .unwrap_or_else(|| file.lines.clone()),
                    );
                    if let Some(ctx) = ctx {
                        let size = ctx.approx_bytes();
                        if syntax_bytes + size <= crate::syntax::context::MAX_PR_CONTEXT_BYTES {
                            syntax_bytes += size;
                            syntax_contexts.insert(local.path.clone(), ctx);
                        }
                    }
                    recovered.push(local);
                }
                Ok(_) => notes.push(format!(
                    "{}: local changed-line counts differ; API comparison retained",
                    safe_text(&file.path)
                )),
                Err(e) => notes.push(format!("{}: {e:#}", safe_text(&file.path))),
            }
        }
        Ok(Recovery {
            files: recovered,
            notes,
            projection: None,
            syntax_contexts,
        })
    }
    pub fn context(
        &self,
        ready: &Ready,
        file: &ChangedFile,
        size: ContextSize,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<LocalDocument> {
        let (local, ctx) = self.file_with_context(
            ready,
            &file.path,
            file.previous_path.as_deref(),
            if size == ContextSize::Full {
                MAX_ROWS
            } else {
                30
            },
            (size == ContextSize::Expanded).then(crate::syntax::ContextBudget::single_file),
            cancel,
            progress,
        )?;
        let mut syntax_contexts = HashMap::new();
        if let Some(ctx) = ctx {
            syntax_contexts.insert(local.path.clone(), ctx);
        }
        Ok(LocalDocument {
            title: format!(
                "{} · {} · local read-only",
                safe_text(&file.path),
                size.label()
            ),
            files: vec![local],
            line: None,
            syntax_contexts,
        })
    }
    pub fn search(
        &self,
        ready: &Ready,
        query: String,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<SearchResult> {
        ensure!(
            !query.is_empty() && query.len() <= 512 && !query.contains(['\n', '\0']),
            "search needs 1–512 bytes of single-line literal text"
        );
        let objects: Vec<_> = ready
            .new
            .values()
            .filter(|e| e.kind == "blob" && matches!(e.mode.as_str(), "100644" | "100755"))
            .map(|e| e.oid.clone())
            .collect();
        *progress.lock().unwrap() =
            format!("Git: preparing repository search ({} files)", objects.len());
        self.fetch(&objects, false, cancel, progress)?;
        *progress.lock().unwrap() = "Git: searching exact PR head".into();
        let mut command = self.command()?;
        command.args([
            "grep",
            "--threads=2",
            "-I",
            "-F",
            "-n",
            "-z",
            "--no-color",
            "-e",
            &query,
            ready.comparison.snapshot.head.as_str(),
            "--",
        ]);
        let output = process::run_codes(
            command,
            None,
            cancel,
            Duration::from_secs(120),
            Some(progress.clone()),
            Some(&self.root),
            &[0, 1],
        )?;
        let mut hits = Vec::new();
        let mut limited = false;
        let mut remaining = output.as_slice();
        while !remaining.is_empty() {
            let end = remaining
                .iter()
                .position(|&b| b == 0)
                .context("invalid search path record")?;
            let path = std::str::from_utf8(&remaining[..end])?
                .strip_prefix(&format!("{}:", ready.comparison.snapshot.head.as_str()))
                .context("search snapshot mismatch")?
                .to_string();
            remaining = &remaining[end + 1..];
            let end = remaining
                .iter()
                .position(|&b| b == 0)
                .context("invalid search line record")?;
            let line = std::str::from_utf8(&remaining[..end])?.parse()?;
            remaining = &remaining[end + 1..];
            let end = remaining
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(remaining.len());
            let mut text = safe_text(
                std::str::from_utf8(&remaining[..end]).context("non-UTF8 search result")?,
            );
            if text.chars().count() > 300 {
                text = text.chars().take(300).collect();
                text.push('…');
            }
            remaining = &remaining[(end + 1).min(remaining.len())..];
            if hits.len() == 500 {
                limited = true;
                break;
            }
            hits.push(Hit { path, line, text });
        }
        Ok(SearchResult {
            hits,
            limited,
            query,
        })
    }
    pub fn open_hit(
        &self,
        ready: &Ready,
        hit: &Hit,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<LocalDocument> {
        let bytes = self.blob(
            Some(ready.new.get(&hit.path).context("search path absent")?),
            cancel,
            progress,
        )?;
        let text = std::str::from_utf8(&bytes)?;
        ensure!(
            text.lines().count() <= MAX_ROWS,
            "file exceeds 200,000 source-row budget"
        );
        let lines = text
            .lines()
            .enumerate()
            .map(|(i, text)| DiffLine {
                kind: LineKind::Context,
                old_line: None,
                new_line: Some(i as u32 + 1),
                text: format!(" {text}"),
            })
            .collect();
        Ok(LocalDocument {
            title: format!(
                "{} @ {} · read-only source",
                safe_text(&hit.path),
                ready.comparison.snapshot.head.short()
            ),
            files: vec![ChangedFile {
                path: hit.path.clone(),
                previous_path: None,
                status: "source".into(),
                additions: 0,
                deletions: 0,
                patch: None,
                lines,
                coverage: PatchCoverage::Local,
                review_lines: Some(Vec::new()),
            }],
            line: Some((Side::Right, hit.line)),
            syntax_contexts: HashMap::new(),
        })
    }
    pub fn checkpoint(
        &self,
        snapshot: &Snapshot,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<()> {
        self.run(
            &[
                "update-ref",
                &format!("refs/ght/reviewed/{}", snapshot.number),
                snapshot.head.as_str(),
            ],
            None,
            cancel,
            progress,
        )?;
        private_dirs(&self.state)?;
        atomic_json(
            &self.state.join(format!("{}.json", snapshot.number)),
            snapshot,
        )?;
        Ok(())
    }
    pub fn since(
        &self,
        ready: &Ready,
        cancel: &AtomicBool,
        progress: &Progress,
    ) -> Result<LocalDocument> {
        let bytes = fs::read(
            self.state
                .join(format!("{}.json", ready.comparison.snapshot.number)),
        )
        .context("no local review checkpoint; B marks this head reviewed")?;
        let old: Snapshot =
            serde_json::from_slice(&bytes).context("invalid checkpoint (preserved)")?;
        ensure!(
            old.number == ready.comparison.snapshot.number,
            "checkpoint PR mismatch"
        );
        self.fetch(std::slice::from_ref(&old.head), true, cancel, progress)?;
        let old_tree = self.tree(&old.head, cancel, progress)?;
        let comparison = Ready {
            comparison: ready.comparison.clone(),
            old: old_tree,
            new: ready.new.clone(),
        };
        let paths: std::collections::BTreeSet<_> = comparison
            .old
            .keys()
            .chain(comparison.new.keys())
            .cloned()
            .collect();
        let changed_paths: Vec<String> = paths
            .into_iter()
            .filter(|path| {
                comparison.old.get(path).map(|e| (&e.oid, &e.mode))
                    != comparison.new.get(path).map(|e| (&e.oid, &e.mode))
            })
            .collect();
        let file_count = changed_paths.len();
        let mut files = Vec::new();
        let mut syntax_contexts = HashMap::new();
        let mut syntax_bytes = 0usize;
        let mut accumulated_lines = 0usize;
        let mut remaining = (MAX_ROWS, MAX_DECODED_BYTES);
        for path in changed_paths {
            ensure!(
                files.len() < 1000,
                "since-review comparison exceeds 1,000-file limit"
            );
            *progress.lock().unwrap() =
                format!("Git: comparing reviewed head · {} files", files.len() + 1);
            let syntax_budget = crate::syntax::ContextBudget::for_pr(file_count, accumulated_lines);
            let want_ctx = (syntax_bytes < crate::syntax::context::MAX_PR_CONTEXT_BYTES)
                .then_some(syntax_budget);
            let (file, ctx) =
                self.file_with_context(&comparison, &path, None, 3, want_ctx, cancel, progress)?;
            accumulated_lines = accumulated_lines.saturating_add(file.lines.len());
            ensure!(
                charge(&file.lines, &mut remaining),
                "since-review comparison exceeds 200,000-row / 64 MiB aggregate limit"
            );
            if let Some(ctx) = ctx {
                let size = ctx.approx_bytes();
                if syntax_bytes + size <= crate::syntax::context::MAX_PR_CONTEXT_BYTES {
                    syntax_bytes += size;
                    syntax_contexts.insert(file.path.clone(), ctx);
                }
            }
            files.push(file);
        }
        Ok(LocalDocument {
            title: format!(
                "Since local checkpoint {} → {}{} · net head-to-head · read-only",
                old.head.short(),
                ready.comparison.snapshot.head.short(),
                if old.base != ready.comparison.snapshot.base {
                    " (base also changed)"
                } else {
                    ""
                }
            ),
            files,
            line: None,
            syntax_contexts,
        })
    }
}
fn private_dirs(path: &Path) -> Result<()> {
    let mut missing = Vec::new();
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) => ensure!(
                meta.is_dir() && !meta.file_type().is_symlink(),
                "unsafe managed directory"
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing.push(ancestor.to_path_buf())
            }
            Err(e) => return Err(e.into()),
        }
    }
    for path in missing.into_iter().rev() {
        if let Err(e) = fs::create_dir(&path) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.into());
            }
            let meta = fs::symlink_metadata(&path)?;
            ensure!(
                meta.is_dir() && !meta.file_type().is_symlink(),
                "unsafe managed directory"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}
pub fn atomic_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().context("missing state parent")?;
    private_dirs(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, value)?;
    tmp.write_all(b"\n")?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    #[cfg(unix)]
    for ancestor in parent.ancestors() {
        File::open(ancestor)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/local.rs"]
mod tests;
