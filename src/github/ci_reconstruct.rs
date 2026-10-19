//! Best-effort step attribution from runner envelopes, never a native step source.
//! Web step captures are test oracles only; offsets are discovered from this spool.
use super::ci_logs::{check, fingerprint};
use crate::ci::{JobKey, OutputId, Step};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    ops::Range,
    sync::atomic::AtomicBool,
    time::Instant,
};
use tempfile::NamedTempFile;

#[derive(Debug)]
enum Kind {
    Setup,
    Run(String),
    Post,
    Complete,
}
#[derive(Debug)]
struct Start {
    offset: u64,
    time: chrono::DateTime<chrono::FixedOffset>,
    kind: Kind,
}
pub(super) struct Reconstruction {
    pub job: JobKey,
    pub origin: Option<chrono::DateTime<chrono::FixedOffset>>,
    file: NamedTempFile,
    spans: BTreeMap<u64, Range<u64>>,
    token: [u8; 32],
}
fn action_id(s: &str) -> Option<&str> {
    s.trim_end_matches(']')
        .split(';')
        .find_map(|p| p.trim().strip_prefix("id="))
}
fn starts(file: &NamedTempFile, cancel: &AtomicBool) -> Result<Vec<Start>> {
    starts_in(BufReader::new(file.reopen()?), cancel)
}
fn starts_in(mut reader: impl BufRead, cancel: &AtomicBool) -> Result<Vec<Start>> {
    let mut offset = 0u64;
    let mut out = Vec::new();
    let mut groups = 0usize;
    let mut actions: Vec<String> = Vec::new();
    let mut bad_actions = false;
    let mut prelude: Option<(Start, bool)> = None;
    let started = Instant::now();
    loop {
        check(cancel, started)?;
        let mut bytes = Vec::new();
        let count = reader.by_ref().take(65537).read_until(b'\n', &mut bytes)?;
        if count == 0 {
            break;
        }
        let at = offset;
        offset += count as u64;
        if bytes.len() > 65536 {
            while !bytes.ends_with(b"\n") {
                check(cancel, started)?;
                bytes.clear();
                let count = reader.by_ref().take(65536).read_until(b'\n', &mut bytes)?;
                offset += count as u64;
                if count == 0 {
                    break;
                }
            }
            continue; // A fragment cannot manufacture a structural marker.
        }
        let Ok(_) = std::str::from_utf8(&bytes) else {
            continue;
        };
        // Recognition uses plain text; offsets still name canonical spool bytes.
        let plain = crate::ansi::Text::parse(&bytes, Default::default()).text;
        let line = plain
            .trim_end_matches(['\n', '\r'])
            .trim_start_matches('\u{feff}');
        let Some((stamp, text)) = line.split_once(' ') else {
            continue;
        };
        let Ok(time) = chrono::DateTime::parse_from_rfc3339(stamp) else {
            continue;
        };
        if at == 0 && text.starts_with("Current runner version:") {
            out.push(Start {
                offset: at,
                time,
                kind: Kind::Setup,
            });
        }
        if let Some(s) = text.strip_prefix("##[start-action ") {
            if let Some(id) = action_id(s).filter(|s| !s.is_empty() && s.len() <= 4096) {
                if actions.iter().any(|v| v == id) || actions.len() >= 128 {
                    bad_actions = true;
                } else {
                    actions.push(id.into());
                }
            } else {
                bad_actions = true;
            }
        } else if let Some(s) = text.strip_prefix("##[end-action ") {
            if action_id(s) == actions.last().map(String::as_str) && !actions.is_empty() {
                actions.pop();
            } else {
                bad_actions = true;
            }
        }
        if let Some(title) = text
            .strip_prefix("##[group]")
            .or_else(|| text.strip_prefix("::group::"))
        {
            if groups == 0 && actions.is_empty() && !bad_actions && title.starts_with("Run ") {
                prelude = Some((
                    Start {
                        offset: at,
                        time,
                        kind: Kind::Run(title.into()),
                    },
                    false,
                ));
            }
            groups = groups.saturating_add(1);
        } else if matches!(text, "##[endgroup]" | "::endgroup::") {
            groups = groups.saturating_sub(1);
            if groups == 0
                && let Some((start, true)) = prelude.take()
            {
                out.push(start);
            }
        } else if groups == 1
            && let Some((_, envelope)) = prelude.as_mut()
        {
            *envelope |= text.starts_with("shell: ") || text == "with:" || text == "env:";
        } else if groups == 0 && actions.is_empty() && !bad_actions {
            let kind = if text == "Post job cleanup." {
                Some(Kind::Post)
            } else if text == "Cleaning up orphan processes" {
                Some(Kind::Complete)
            } else {
                None
            };
            if let Some(kind) = kind {
                out.push(Start {
                    offset: at,
                    time,
                    kind,
                });
            }
        }
        ensure!(
            out.len() <= 10_000 && groups <= 128,
            "Step reconstruction structure budget exceeded"
        );
    }
    Ok(out)
}
fn compatible(step: &Step, start: &Start) -> bool {
    // Metadata timestamps have whole-second precision; never cut at them.
    if let Ok(begin) = chrono::DateTime::parse_from_rfc3339(&step.started)
        && start.time.timestamp() < begin.timestamp()
    {
        return false;
    }
    if let Ok(end) = chrono::DateTime::parse_from_rfc3339(&step.completed)
        && start.time.timestamp() > end.timestamp()
    {
        return false;
    }
    match &start.kind {
        Kind::Setup => step.name == "Set up job",
        Kind::Post => step.name.starts_with("Post "),
        Kind::Complete => step.name == "Complete job",
        Kind::Run(_) => true, // Display names may collide with lifecycle names.
    }
}
impl Reconstruction {
    pub fn build(
        job: JobKey,
        file: NamedTempFile,
        steps: &[Step],
        cancel: &AtomicBool,
    ) -> Result<Self> {
        ensure!(
            steps.len() <= 300
                && !steps
                    .iter()
                    .any(|s| s.status.active() || s.status == crate::ci::Status::Unknown),
            "Step inventory is not terminal"
        );
        let candidates = starts(&file, cancel)?;
        let executed: Vec<_> = steps.iter().filter(|s| s.status.may_have_log()).collect();
        let choices: Vec<Vec<usize>> =
            executed
                .iter()
                .map(|s| {
                    let fitting: Vec<_> = candidates
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| compatible(s, c))
                        .map(|(i, _)| i)
                        .collect();
                    let named: Vec<_> = fitting.iter().copied().filter(|&i|
                matches!(&candidates[i].kind, Kind::Run(title) if title == &s.name)).collect();
                    if named.is_empty() { fitting } else { named }
                })
                .collect();
        let mut accepted = vec![None; choices.len()];
        // Missing anchors split alignment runs rather than invalidating independently
        // bracketed later steps. Earliest/latest monotone solutions expose ambiguity.
        let mut begin = 0;
        while begin < choices.len() {
            if choices[begin].is_empty() {
                begin += 1;
                continue;
            }
            let end = (begin..choices.len())
                .find(|&i| choices[i].is_empty())
                .unwrap_or(choices.len());
            let mut earliest = Vec::new();
            let mut lower = 0;
            for options in &choices[begin..end] {
                let Some(i) = options.iter().copied().find(|i| *i >= lower) else {
                    break;
                };
                earliest.push(i);
                lower = i + 1;
            }
            let mut latest = Vec::new();
            let mut upper = candidates.len();
            for options in choices[begin..end].iter().rev() {
                let Some(i) = options.iter().copied().rev().find(|i| *i < upper) else {
                    break;
                };
                latest.push(i);
                upper = i;
            }
            if earliest.len() == end - begin && latest.len() == end - begin {
                for (i, (a, b)) in earliest
                    .into_iter()
                    .zip(latest.into_iter().rev())
                    .enumerate()
                {
                    if a == b {
                        accepted[begin + i] = Some(a);
                    }
                }
            }
            begin = end;
        }
        // Empty-choice gaps are not permission to reuse an earlier candidate.
        // Conflicting anchors invalidate each other, leaving independent spans.
        let aligned = accepted.clone();
        for i in 0..aligned.len() {
            for j in i + 1..aligned.len() {
                if let (Some(a), Some(b)) = (aligned[i], aligned[j])
                    && a >= b
                {
                    accepted[i] = None;
                    accepted[j] = None;
                }
            }
        }
        for i in 0..executed.len().saturating_sub(1) {
            if let (Ok(end), Ok(begin)) = (
                chrono::DateTime::parse_from_rfc3339(&executed[i].completed),
                chrono::DateTime::parse_from_rfc3339(&executed[i + 1].started),
            ) && end.timestamp() > begin.timestamp()
            {
                accepted[i] = None;
                accepted[i + 1] = None;
            }
        }
        let size = file.as_file().metadata()?.len();
        let mut spans = BTreeMap::new();
        for i in 0..executed.len() {
            let Some(a) = accepted[i] else { continue };
            let end = accepted
                .get(i + 1)
                .copied()
                .flatten()
                .map(|b| candidates[b].offset)
                .or_else(|| {
                    (i + 1 == executed.len() && matches!(candidates[a].kind, Kind::Complete))
                        .then_some(size)
                });
            if let Some(end) = end.filter(|end| {
                *end > candidates[a].offset
                    && !candidates
                        .iter()
                        .skip(a + 1)
                        .take_while(|c| c.offset < *end)
                        .any(|c| {
                            !compatible(executed[i], c)
                                || executed[i].started.is_empty()
                                || executed[i].completed.is_empty()
                                || steps
                                    .iter()
                                    .filter(|s| !s.status.may_have_log())
                                    .any(|s| compatible(s, c))
                        })
            }) {
                spans.insert(executed[i].number, candidates[a].offset..end);
            }
        }
        let mut prefix = Vec::new();
        file.reopen()?.take(4096).read_to_end(&mut prefix)?;
        let origin = crate::ci::Log::first_timestamp(&prefix);
        let mut hash = Sha256::new();
        hash.update(b"ght reconstructed step v1\0");
        hash.update(fingerprint(&file, origin, cancel)?);
        hash.update(format!("{job:?}{steps:?}{spans:?}"));
        Ok(Self {
            job,
            origin,
            file,
            spans,
            token: hash.finalize().into(),
        })
    }
    pub fn contains(&self, output: OutputId) -> bool {
        matches!(output, OutputId::Step { number, .. } if self.spans.contains_key(&number))
    }
    pub fn slice(
        &self,
        output: OutputId,
        cancel: &AtomicBool,
    ) -> Result<(NamedTempFile, [u8; 32])> {
        let OutputId::Step { number, .. } = output else {
            anyhow::bail!("Reconstruction requires a step")
        };
        let span = self.spans.get(&number).context(
            "No unique output for this step; job-log boundaries are ambiguous or unsupported",
        )?;
        let mut read = self.file.reopen()?;
        read.seek(SeekFrom::Start(span.start))?;
        let mut read = read.take(span.end - span.start);
        let mut file = NamedTempFile::new()?;
        let mut bytes = [0; 65536];
        let started = Instant::now();
        loop {
            check(cancel, started)?;
            let n = read.read(&mut bytes)?;
            if n == 0 {
                break;
            }
            file.write_all(&bytes[..n])?;
        }
        let mut hash = Sha256::new();
        hash.update(self.token);
        hash.update(format!("{output:?}{span:?}"));
        Ok((file, hash.finalize().into()))
    }
}
#[cfg(test)]
#[path = "../../tests/unit/ci_reconstruct.rs"]
mod tests;
