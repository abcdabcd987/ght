//! The only remote adapter. Fixed argv, inherited gh authentication, no shell.
use crate::domain::*;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// A narrow effect boundary; the real adapter uses a fixed gh subprocess.
pub trait Api {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value>;
}
#[derive(Clone)]
pub struct GhApi {
    host: String,
    cancel: Arc<AtomicBool>,
}
impl Api for GhApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        let mut args = vec![
            "api".to_string(),
            "--hostname".into(),
            self.host.clone(),
            "-H".into(),
            "Accept: application/vnd.github+json".into(),
            "-H".into(),
            "X-GitHub-Api-Version: 2022-11-28".into(),
            endpoint.into(),
        ];
        if payload.is_some() {
            args.extend([
                "--method".into(),
                "POST".into(),
                "--input".into(),
                "-".into(),
            ]);
        }
        let input = payload.map(|p| serde_json::to_vec(&p)).transpose()?;
        let bytes = run_gh(
            &args,
            input.as_deref(),
            &self.cancel,
            Duration::from_secs(45),
        )?;
        serde_json::from_slice(&bytes).context("GitHub returned invalid JSON")
    }
}
#[derive(Clone)]
pub struct GitHub<T = GhApi> {
    repo: Repo,
    api: T,
}
#[derive(Clone)]
pub struct PrHeader {
    pub pr: PullRequest,
    pub total_files: Option<u64>,
}
pub struct DiscussionUpdate {
    pub number: u64,
    pub head_sha: String,
    pub base_sha: String,
    pub entries: Vec<DiscussionEntry>,
    pub warnings: Vec<String>,
}
impl GitHub<GhApi> {
    pub fn new(repo: Repo, host: String, cancel: Arc<AtomicBool>) -> Self {
        Self {
            repo,
            api: GhApi { host, cancel },
        }
    }
}
impl<T: Api> GitHub<T> {
    pub fn with_api(repo: Repo, api: T) -> Self {
        Self { repo, api }
    }
    fn endpoint(&self, suffix: &str) -> String {
        format!("repos/{}/{suffix}", self.repo)
    }
    fn api(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        self.api.request(endpoint, payload)
    }
    pub fn account(&self) -> Result<String> {
        let value = self.api("user", None)?;
        account_login(&value["login"])
    }
    /// Direct-PR startup combines identity and description in one read-only query.
    pub fn bootstrap(&self, number: u64) -> Result<(String, PrHeader)> {
        let value=self.api("graphql",Some(json!({
            "query":"query($owner:String!,$name:String!,$number:Int!) { viewer { login } repository(owner:$owner,name:$name) { pullRequest(number:$number) { number title author { login } headRefOid baseRefOid headRefName baseRefName state isDraft additions deletions body url changedFiles } } }",
            "variables":{"owner":self.repo.owner(),"name":self.repo.name(),"number":number}
        })))?;
        ensure!(
            value.get("errors").is_none(),
            "GitHub could not read PR: {}",
            value["errors"]
        );
        let account = account_login(&value["data"]["viewer"]["login"])?;
        let remote = &value["data"]["repository"]["pullRequest"];
        let listed: ListPr =
            serde_json::from_value(remote.clone()).context("PR unavailable or not authorized")?;
        let base_sha = remote["baseRefOid"]
            .as_str()
            .context("missing PR base")?
            .to_string();
        ensure!(
            !base_sha.is_empty() && !listed.head_ref_oid.is_empty(),
            "missing PR comparison"
        );
        let summary = PrSummary {
            number: listed.number,
            title: listed.title,
            author: listed.author.map_or_else(|| "deleted".into(), |a| a.login),
            head_sha: listed.head_ref_oid,
            body: listed.body,
            url: listed.url,
        };
        Ok((
            account,
            PrHeader {
                pr: PullRequest {
                    summary,
                    context: PrContext {
                        state: PrState::from_remote(
                            remote["state"].as_str(),
                            remote["isDraft"].as_bool().unwrap_or(false),
                            false,
                        ),
                        base_branch: remote["baseRefName"].as_str().map(str::to_string),
                        head_branch: remote["headRefName"].as_str().map(str::to_string),
                        changed_files: remote["changedFiles"].as_u64(),
                        additions: remote["additions"].as_u64(),
                        deletions: remote["deletions"].as_u64(),
                    },
                    base_sha,
                    files: Vec::new(),
                    discussion: Vec::new(),
                    warnings: Vec::new(),
                },
                total_files: remote["changedFiles"].as_u64(),
            },
        ))
    }
    pub fn read_header(&self, number: u64) -> Result<PrHeader> {
        let remote: RemotePr =
            serde_json::from_value(self.api(&self.endpoint(&format!("pulls/{number}")), None)?)?;
        let total_files = remote.changed_files;
        let base_sha = remote.base.as_ref().context("missing PR base")?.sha.clone();
        let context = PrContext {
            state: PrState::from_remote(
                remote.state.as_deref(),
                remote.draft.unwrap_or(false),
                remote.merged.unwrap_or(false),
            ),
            base_branch: remote.base.as_ref().and_then(|r| r.branch.clone()),
            head_branch: remote.head.branch.clone(),
            changed_files: remote.changed_files,
            additions: remote.additions,
            deletions: remote.deletions,
        };
        let summary = remote.summary();
        ensure!(
            !base_sha.is_empty() && !summary.head_sha.is_empty(),
            "missing PR comparison"
        );
        Ok(PrHeader {
            pr: PullRequest {
                summary,
                context,
                base_sha,
                files: Vec::new(),
                discussion: Vec::new(),
                warnings: Vec::new(),
            },
            total_files,
        })
    }
    pub fn list_pull_requests(&self) -> Result<Vec<PrSummary>> {
        // Explicit bounded first page; UI labels this limit.
        let value=self.api("graphql",Some(json!({
            "query":"query($owner:String!,$name:String!) { repository(owner:$owner,name:$name) { pullRequests(first:100,states:OPEN,orderBy:{field:UPDATED_AT,direction:DESC}) { nodes { number title author { login } headRefOid body url } } } }",
            "variables":{"owner":self.repo.owner(),"name":self.repo.name()}
        })))?;
        if value.get("errors").is_some() {
            bail!("GitHub could not list pull requests: {}", value["errors"]);
        }
        let nodes = value
            .pointer("/data/repository/pullRequests/nodes")
            .context("GitHub repository unavailable or not authorized")?;
        let prs: Vec<ListPr> = serde_json::from_value(nodes.clone())?;
        Ok(prs
            .into_iter()
            .map(|p| PrSummary {
                number: p.number,
                title: p.title,
                author: p
                    .author
                    .map(|a| a.login)
                    .unwrap_or_else(|| "deleted".into()),
                head_sha: p.head_ref_oid,
                body: p.body,
                url: p.url,
            })
            .collect())
    }
    fn pages(&self, endpoint: &str, max_pages: usize) -> Result<(Vec<Value>, bool)> {
        let mut all = Vec::new();
        for page in 1..=max_pages {
            let items: Vec<Value> = serde_json::from_value(
                self.api(&format!("{endpoint}?per_page=100&page={page}"), None)?,
            )?;
            let last = items.len() < 100;
            all.extend(items);
            if last {
                return Ok((all, true));
            }
        }
        Ok((all, false))
    }
    pub fn load_pull_request(&self, number: u64) -> Result<PullRequest> {
        let mut pr = self.load_diff(self.read_header(number)?)?;
        let discussion =
            self.load_discussion(number, pr.summary.head_sha.clone(), pr.base_sha.clone());
        pr.discussion = discussion.entries;
        pr.warnings.extend(discussion.warnings);
        Ok(pr)
    }
    pub fn load_diff(&self, header: PrHeader) -> Result<PullRequest> {
        let PrHeader {
            mut pr,
            total_files,
        } = header;
        let number = pr.summary.number;
        let endpoint = self.endpoint(&format!("pulls/{number}"));
        let mut warnings = Vec::new();
        let (values, complete) = self.pages(&format!("{endpoint}/files"), 30)?;
        if !complete || total_files.is_some_and(|n| n != values.len() as u64) {
            warnings.push(format!(
                "Partial file list: loaded {}; GitHub caps this endpoint at 3,000 files.",
                values.len()
            ));
        }
        let files = values
            .into_iter()
            .map(parse_file)
            .collect::<Result<Vec<_>>>()?;
        let (head, base) = self.revisions(number)?;
        ensure!(
            head == pr.summary.head_sha && base == pr.base_sha,
            "PR comparison changed while loading; refresh to read consistent revisions"
        );
        pr.files = files;
        pr.warnings.extend(warnings);
        Ok(pr)
    }
    pub fn load_discussion(
        &self,
        number: u64,
        head_sha: String,
        base_sha: String,
    ) -> DiscussionUpdate {
        let endpoint = self.endpoint(&format!("pulls/{number}"));
        let mut warnings = Vec::new();
        let mut discussion = Vec::new();
        // Secondary discussion failures do not erase the useful diff.
        for (route, kind) in [
            (
                self.endpoint(&format!("issues/{number}/comments")),
                "conversation",
            ),
            (format!("{endpoint}/reviews"), "review"),
            (format!("{endpoint}/comments"), "inline"),
        ] {
            match self.pages(&route, 3) {
                Ok((items, complete)) => {
                    if !complete {
                        warnings.push(format!("{kind} discussion limited to 300 entries."));
                    }
                    for item in items {
                        let body = item["body"].as_str().unwrap_or("");
                        let location = if kind == "inline" {
                            format!(
                                "{}:{} · ",
                                item["path"].as_str().unwrap_or("?"),
                                item["line"]
                                    .as_u64()
                                    .map(|v| v.to_string())
                                    .unwrap_or_else(|| "outdated".into())
                            )
                        } else {
                            String::new()
                        };
                        discussion.push(DiscussionEntry {
                            author: item["user"]["login"].as_str().unwrap_or("deleted").into(),
                            body: format!("{location}{body}"),
                            kind: format!("{kind} {}", item["state"].as_str().unwrap_or("")),
                        });
                    }
                }
                Err(e) => warnings.push(format!("{kind} discussion unavailable: {e}")),
            }
        }
        DiscussionUpdate {
            number,
            head_sha,
            base_sha,
            entries: discussion,
            warnings,
        }
    }
    pub fn revisions(&self, number: u64) -> Result<(String, String)> {
        let value = self.api(&self.endpoint(&format!("pulls/{number}")), None)?;
        Ok((
            value["head"]["sha"]
                .as_str()
                .context("missing PR head")?
                .to_string(),
            value["base"]["sha"]
                .as_str()
                .context("missing PR base")?
                .to_string(),
        ))
    }
    pub fn submit_review(
        &self,
        request: &ReviewRequest,
        expected_account: &str,
    ) -> Result<Submission> {
        ensure!(
            self.account()? == expected_account,
            "GitHub account changed; refusing to send"
        );
        let (head, base) = self.revisions(request.number())?;
        ensure!(
            head == request.head_sha() && base == request.base_sha(),
            "PR comparison changed; nothing posted"
        );
        // No automatic retry. The caller must durably journal intent first.
        let response = self.api(
            &self.endpoint(&format!("pulls/{}/reviews", request.number())),
            Some(review_payload(request)),
        )?;
        Ok(Submission {
            id: response["id"]
                .as_u64()
                .context("review response missing id; outcome uncertain")?,
            url: response["html_url"]
                .as_str()
                .context("review response missing URL; outcome uncertain")?
                .into(),
        })
    }
}
fn account_login(value: &Value) -> Result<String> {
    let login = value
        .as_str()
        .context("GitHub response has no account login")?;
    ensure!(
        !login.is_empty()
            && login
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "invalid GitHub account login"
    );
    Ok(login.to_ascii_lowercase())
}

fn review_payload(request: &ReviewRequest) -> Value {
    let event = match request.decision() {
        ReviewDecision::Comment => "COMMENT",
        ReviewDecision::Approve => "APPROVE",
        ReviewDecision::RequestChanges => "REQUEST_CHANGES",
    };
    json!({"commit_id":request.head_sha(),"body":request.body(),"event":event,"comments":request.comments()})
}

#[derive(Deserialize)]
struct User {
    login: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListPr {
    number: u64,
    title: String,
    author: Option<User>,
    head_ref_oid: String,
    body: String,
    url: String,
}
#[derive(Deserialize)]
struct Revision {
    sha: String,
    #[serde(rename = "ref")]
    branch: Option<String>,
}
#[derive(Deserialize)]
struct RemotePr {
    number: u64,
    title: String,
    user: Option<User>,
    body: Option<String>,
    html_url: String,
    head: Revision,
    base: Option<Revision>,
    changed_files: Option<u64>,
    state: Option<String>,
    draft: Option<bool>,
    merged: Option<bool>,
    additions: Option<u64>,
    deletions: Option<u64>,
}
impl RemotePr {
    fn summary(self) -> PrSummary {
        PrSummary {
            number: self.number,
            title: self.title,
            author: self
                .user
                .map(|u| u.login)
                .unwrap_or_else(|| "deleted".into()),
            head_sha: self.head.sha,
            body: self.body.unwrap_or_default(),
            url: self.html_url,
        }
    }
}

fn parse_file(value: Value) -> Result<ChangedFile> {
    let path = value["filename"]
        .as_str()
        .context("file missing filename")?
        .to_string();
    let patch = value["patch"].as_str().map(str::to_string);
    let status = value["status"].as_str().unwrap_or("unknown").to_string();
    let additions = value["additions"]
        .as_u64()
        .context("file missing valid additions count")?;
    let deletions = value["deletions"]
        .as_u64()
        .context("file missing valid deletions count")?;
    let (lines, coverage) = match &patch {
        Some(patch) => match parse_patch(patch) {
            Ok(lines) => {
                let added = lines.iter().filter(|l| l.kind == LineKind::Added).count() as u64;
                let removed = lines.iter().filter(|l| l.kind == LineKind::Removed).count() as u64;
                if additions != added || deletions != removed {
                    (
                        Vec::new(),
                        PatchCoverage::Invalid {
                            reason: "patch line counts do not match GitHub metadata".into(),
                        },
                    )
                } else {
                    (lines, PatchCoverage::Complete)
                }
            }
            Err(e) => (
                Vec::new(),
                PatchCoverage::Invalid {
                    reason: format!("incomplete/unrecognized patch ({e})"),
                },
            ),
        },
        None if status == "renamed" && additions == 0 && deletions == 0 => {
            (Vec::new(), PatchCoverage::RenameMetadata)
        }
        None => (Vec::new(), PatchCoverage::Missing),
    };
    Ok(ChangedFile {
        path,
        previous_path: value["previous_filename"].as_str().map(str::to_string),
        status,
        additions,
        deletions,
        patch,
        lines,
        coverage,
    })
}

/// Owned process with bounded output/time and explicit cancellation.
fn run_gh(
    args: &[String],
    input: Option<&[u8]>,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<Vec<u8>> {
    let mut command = Command::new("gh");
    command
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_PAGER", "cat")
        .env("NO_COLOR", "1")
        .env_remove("GH_DEBUG");
    run_command(command, input, cancel, timeout)
}

fn terminate(child: &mut std::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Command injection is only a process boundary, also exercised with real local
/// child/descendant processes. Remote content never supplies an executable.
fn run_command(
    mut command: Command,
    input: Option<&[u8]>,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<Vec<u8>> {
    ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("could not start gh; install GitHub CLI and run gh auth login")?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    // Concurrent drain prevents deadlock. The cap reports failure, never partial JSON.
    let read = |stream: Box<dyn Read + Send>, cap: u64| {
        thread::spawn(move || -> std::io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            stream.take(cap + 1).read_to_end(&mut bytes)?;
            Ok(bytes)
        })
    };
    let out = read(Box::new(stdout), 64 * 1024 * 1024);
    let err = read(Box::new(stderr), 1024 * 1024);
    let input = input.map(Vec::from);
    let writer = child.stdin.take().map(|mut stdin| {
        thread::spawn(move || stdin.write_all(input.as_deref().unwrap_or_default()))
    });
    let start = Instant::now();
    let status = loop {
        if cancel.load(Ordering::Relaxed) || start.elapsed() > timeout {
            terminate(&mut child);
            let _ = out.join();
            let _ = err.join();
            if let Some(w) = writer {
                let _ = w.join();
            }
            bail!("GitHub command cancelled or timed out; a write may have succeeded");
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                terminate(&mut child);
                let _ = out.join();
                let _ = err.join();
                if let Some(w) = writer {
                    let _ = w.join();
                }
                return Err(e.into());
            }
        }
    };
    // A wrapper can exit while its descendants still hold our pipes. Kill the
    // owned group before joining readers, including on ordinary completion.
    terminate(&mut child);
    if let Some(w) = writer {
        w.join()
            .map_err(|_| anyhow::anyhow!("input worker failed"))??;
    }
    let bytes = out
        .join()
        .map_err(|_| anyhow::anyhow!("output worker failed"))??;
    let stderr = err
        .join()
        .map_err(|_| anyhow::anyhow!("error worker failed"))??;
    ensure!(
        bytes.len() <= 64 * 1024 * 1024 && stderr.len() <= 1024 * 1024,
        "GitHub output exceeds prototype size limit"
    );
    if !status.success() {
        bail!(
            "gh: {}",
            safe_text(&String::from_utf8_lossy(&stderr)).trim()
        );
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "../tests/unit/github.rs"]
mod tests;
