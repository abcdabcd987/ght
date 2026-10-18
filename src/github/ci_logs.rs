//! Bounded, private CI spools. No archive paths are ever extracted.
use super::{Api, GitHub};
use crate::ci::*;
use anyhow::{Context as _, Result, ensure};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

pub const PAGE_BYTES: usize = 1024 * 1024;
const SPOOL_BYTES: usize = 480 * 1024 * 1024;
const DIRECTORY_BYTES: usize = 8 * 1024 * 1024;
const DIRECTORY_ENTRIES: usize = 10_000;
type Timestamp = chrono::DateTime<chrono::FixedOffset>;

pub struct ByteRange {
    pub bytes: Vec<u8>,
    pub start: u64,
    pub total: u64,
    pub etag: String,
}
pub fn parse_range(bytes: &[u8], start: u64, length: usize) -> Result<ByteRange> {
    let end = bytes
        .windows(4)
        .position(|v| v == b"\r\n\r\n")
        .context("Missing HTTP log headers")?;
    ensure!(end <= 64 * 1024, "Oversized HTTP log headers");
    let headers = std::str::from_utf8(&bytes[..end])?;
    let mut lines = headers.lines();
    let status = lines.next().and_then(|s| s.split_whitespace().nth(1));
    ensure!(
        status == Some("206"),
        "Log server did not honor byte range (HTTP {})",
        status.unwrap_or("unknown")
    );
    let mut range = None;
    let mut etag = None;
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("content-range") {
                ensure!(range.is_none(), "Duplicate Content-Range");
                range = Some(value.trim());
            }
            if key.eq_ignore_ascii_case("etag") {
                ensure!(etag.is_none(), "Duplicate ETag");
                etag = Some(value.trim());
            }
        }
    }
    let (span, total) = range
        .and_then(|s| s.strip_prefix("bytes "))
        .and_then(|s| s.split_once('/'))
        .context("Invalid Content-Range")?;
    let (first, last) = span.split_once('-').context("Invalid log range")?;
    let first: u64 = first.parse()?;
    let last: u64 = last.parse()?;
    let total: u64 = total.parse()?;
    let body = &bytes[end + 4..];
    ensure!(
        first == start
            && last >= first
            && last < total
            && last - first + 1 == body.len() as u64
            && body.len() <= length,
        "Unexpected log byte range"
    );
    ensure!(
        body.len() == length || last + 1 == total,
        "Short nonfinal log range"
    );
    let etag = etag
        .filter(|s| s.len() <= 1024 && s.starts_with('"') && s.ends_with('"'))
        .context("Log range has no strong object validator")?;
    Ok(ByteRange {
        bytes: body.to_vec(),
        start,
        total,
        etag: etag.into(),
    })
}

pub fn archive_job_name(name: &str) -> Option<String> {
    if name.len() > 90
        || name.trim() != name
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _-.,()".contains(c))
    {
        return None;
    }
    let mut units = 0;
    let folder = name
        .chars()
        .filter(|c| !matches!(c, '/' | ':'))
        .take_while(|c| {
            units += c.len_utf16();
            units <= 90
        })
        .collect::<String>()
        .trim()
        .to_string();
    (!matches!(folder.as_str(), "" | "." | "..")).then_some(folder)
}

/// Apply limits *before* ZipArchive builds its index. Only single-disk ZIP32,
/// stored/deflate members are accepted; the mature decoder handles contents/CRC.
pub fn bounded_archive(mut file: File) -> Result<zip::ZipArchive<File>> {
    let size = file.metadata()?.len();
    ensure!(
        size <= SPOOL_BYTES as u64 && size >= 22,
        "Archive outside disk budget"
    );
    file.seek(SeekFrom::End(-(size.min(128 * 1024) as i64)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    ensure!(
        tail.windows(4).filter(|s| *s == b"PK\x05\x06").count() == 1
            && !tail
                .windows(4)
                .any(|s| s == b"PK\x06\x06" || s == b"PK\x06\x07"),
        "Ambiguous or ZIP64 end records unsupported"
    );
    let eocd = (0..=tail.len() - 22)
        .rev()
        .find(|&p| {
            tail[p..].starts_with(b"PK\x05\x06")
                && p + 22 + u16::from_le_bytes([tail[p + 20], tail[p + 21]]) as usize == tail.len()
        })
        .context("Missing ZIP32 end record")?;
    let word = |at| u16::from_le_bytes([tail[eocd + at], tail[eocd + at + 1]]) as usize;
    let dword = |at| u32::from_le_bytes(tail[eocd + at..eocd + at + 4].try_into().unwrap()) as u64;
    let count = word(10);
    let length = dword(12);
    let offset = dword(16);
    ensure!(
        word(4) == 0
            && word(6) == 0
            && word(8) == count
            && count <= DIRECTORY_ENTRIES
            && length <= DIRECTORY_BYTES as u64,
        "Unsupported or oversized ZIP directory"
    );
    ensure!(
        offset.checked_add(length) == Some(size - tail.len() as u64 + eocd as u64),
        "ZIP64, multipart or inconsistent archive unsupported"
    );
    file.seek(SeekFrom::Start(offset))?;
    let mut directory = vec![0; length as usize];
    file.read_exact(&mut directory)?;
    let mut at = 0;
    let mut names = BTreeSet::new();
    for _ in 0..count {
        let fixed = directory
            .get(at..at + 46)
            .context("Truncated ZIP directory")?;
        ensure!(&fixed[..4] == b"PK\x01\x02", "Invalid ZIP entry");
        let w = |p| u16::from_le_bytes([fixed[p], fixed[p + 1]]) as usize;
        ensure!(
            w(8) & 1 == 0 && matches!(w(10), 0 | 8) && w(34) == 0,
            "Encrypted, multipart or unsupported ZIP member"
        );
        let end = at
            .checked_add(46 + w(28) + w(30) + w(32))
            .context("ZIP entry overflow")?;
        ensure!(end <= directory.len(), "Truncated ZIP entry");
        let mut extra = at + 46 + w(28);
        let extra_end = extra + w(30);
        while extra < extra_end {
            ensure!(extra + 4 <= extra_end, "Truncated ZIP extra");
            let id = u16::from_le_bytes([directory[extra], directory[extra + 1]]);
            let size = u16::from_le_bytes([directory[extra + 2], directory[extra + 3]]) as usize;
            ensure!(
                !matches!(id, 0x0001 | 0x7075),
                "ZIP64/alternate path metadata unsupported"
            );
            extra += 4 + size;
            ensure!(extra <= extra_end, "Truncated ZIP extra");
        }
        ensure!(
            names.insert(directory[at + 46..at + 46 + w(28)].to_vec()),
            "Ambiguous duplicate ZIP member"
        );
        at = end;
    }
    ensure!(at == directory.len(), "Unexpected ZIP directory data");
    file.rewind()?;
    Ok(zip::ZipArchive::with_config(
        zip::read::Config {
            archive_offset: zip::read::ArchiveOffset::Known(0),
        },
        file,
    )?)
}

struct LimitedFile {
    file: File,
    written: usize,
    failed: bool,
}
impl Write for LimitedFile {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.failed || bytes.len() > SPOOL_BYTES.saturating_sub(self.written) {
            self.failed = true;
            return Err(std::io::Error::other(
                "Decoded log exceeds 480 MiB disk budget",
            ));
        }
        let result = self.file.write(bytes);
        match result {
            Ok(n) => {
                self.written += n;
                Ok(n)
            }
            Err(e) => {
                self.failed = true;
                Err(e)
            }
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
fn check(cancel: &AtomicBool, started: Instant) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
    ensure!(
        started.elapsed() < Duration::from_secs(180),
        "Log decode time budget exceeded"
    );
    Ok(())
}
fn expanded(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(bytes.len());
    for b in bytes {
        if *b == b'\t' {
            output.extend_from_slice(b"    ");
        } else {
            output.push(*b);
        }
    }
    output
}
fn decode(mut read: impl Read, cancel: &AtomicBool) -> Result<NamedTempFile> {
    let file = NamedTempFile::new()?;
    let mut writer = strip_ansi_escapes::Writer::new(LimitedFile {
        file: file.reopen()?,
        written: 0,
        failed: false,
    });
    let started = Instant::now();
    let mut count = 0;
    let mut buffer = [0; 65536];
    loop {
        check(cancel, started)?;
        let n = read.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        count += n;
        ensure!(
            count <= SPOOL_BYTES,
            "Step output exceeds 480 MiB decoded budget; use whole-job paging"
        );
        writer.write_all(&expanded(&buffer[..n]))?;
    }
    writer.flush()?;
    Ok(file)
}

struct Whole {
    job: JobKey,
    file: NamedTempFile,
    writer: strip_ansi_escapes::Writer<LimitedFile>,
    raw_end: u64,
    total: u64,
    etag: String,
    origin: Option<Timestamp>,
    poisoned: bool,
}
struct CancelFile<'a> {
    file: File,
    cancel: &'a AtomicBool,
    started: Instant,
}
impl Read for CancelFile<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        check(self.cancel, self.started).map_err(std::io::Error::other)?;
        let len = bytes.len().min(65536);
        self.file.read(&mut bytes[..len])
    }
}
impl Seek for CancelFile<'_> {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        check(self.cancel, self.started).map_err(std::io::Error::other)?;
        self.file.seek(position)
    }
}
struct Member {
    job: JobKey,
    output: OutputId,
    file: NamedTempFile,
    origin: Option<Timestamp>,
    source: String,
}
#[derive(Default)]
pub struct Store {
    bound: Option<(crate::ci::Context, RunKey)>,
    archive: Option<File>,
    member: Option<Member>,
    whole: Option<Whole>,
}
impl Store {
    pub fn prepare(&mut self, context: &crate::ci::Context, run: RunKey) {
        if self.bound.as_ref() != Some(&(context.clone(), run)) {
            *self = Self::default();
            self.bound = Some((context.clone(), run));
        }
    }
}
fn page(
    file: &NamedTempFile,
    start: u64,
    origin: Option<Timestamp>,
    more: bool,
    source: String,
) -> Result<OutputPage> {
    let total = file.as_file().metadata()?.len();
    ensure!(
        start <= total,
        "Log window expired; close and reopen output"
    );
    let mut read = file.reopen()?;
    read.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    read.take(PAGE_BYTES as u64).read_to_end(&mut bytes)?;
    let at_end = start + bytes.len() as u64 == total && !more;
    if !at_end && let Some(last) = bytes.iter().rposition(|b| *b == b'\n') {
        bytes.truncate(last + 1);
    }
    // The sanitized spool is UTF-8. Never split a character at a giant-line boundary.
    if let Err(error) = std::str::from_utf8(&bytes) {
        bytes.truncate(error.valid_up_to());
    }
    // Keep every retained line pageable instead of silently dropping lines >30k.
    if let Some((i, _)) = bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(LOG_LINES - 1)
    {
        bytes.truncate(i + 1);
    }
    let end = start + bytes.len() as u64;
    let next = (end < total || more).then_some(end);
    let mut log = Log::parse_at(&bytes, origin);
    if next.is_some() && bytes.last() != Some(&b'\n') {
        log.truncated = true;
    }
    Ok(OutputPage {
        log,
        start,
        next,
        total,
        source,
    })
}
impl<A: Api> GitHub<A> {
    pub fn ci_first_window(&self, job: JobKey, head: &str) -> Result<OutputPage> {
        self.ci_output(
            OutputRequest {
                job,
                output: OutputId::Job,
                start: 0,
            },
            head,
            &mut Store::default(),
            &AtomicBool::new(false),
        )
    }
    pub fn ci_step_window(
        &self,
        job: JobKey,
        number: u64,
        position: usize,
        head: &str,
    ) -> Result<OutputPage> {
        self.ci_output(
            OutputRequest {
                job,
                output: OutputId::Step { number, position },
                start: 0,
            },
            head,
            &mut Store::default(),
            &AtomicBool::new(false),
        )
    }
    pub fn ci_output(
        &self,
        request: OutputRequest,
        head: &str,
        store: &mut Store,
        cancel: &AtomicBool,
    ) -> Result<OutputPage> {
        let key = request.job;
        let value = self.api(&self.endpoint(&format!("actions/jobs/{}", key.id)), None)?;
        ensure!(
            value["id"].as_u64() == Some(key.id)
                && value["run_id"].as_u64() == Some(key.run.id)
                && value["run_attempt"].as_u64() == Some(key.run.attempt)
                && value["head_sha"].as_str() == Some(head),
            "CI log identity changed"
        );
        ensure!(
            value["status"].as_str() == Some("completed"),
            "Live console unavailable; waiting for job completion"
        );
        let endpoint = self.endpoint(&format!("actions/jobs/{}/logs", key.id));
        if request.output == OutputId::Job {
            if store.whole.as_ref().is_none_or(|w| w.job != key) {
                ensure!(
                    request.start == 0,
                    "Whole-job cache expired; close and reopen output"
                );
                store.whole = None;
                let file = NamedTempFile::new()?;
                let writer = strip_ansi_escapes::Writer::new(LimitedFile {
                    file: file.reopen()?,
                    written: 0,
                    failed: false,
                });
                store.whole = Some(Whole {
                    job: key,
                    file,
                    writer,
                    raw_end: 0,
                    total: u64::MAX,
                    etag: String::new(),
                    origin: None,
                    poisoned: false,
                });
            }
            let whole = store.whole.as_mut().unwrap();
            ensure!(
                !whole.poisoned,
                "Whole-job spool interrupted; close CI and reopen from the first window"
            );
            if request.start + PAGE_BYTES as u64 > whole.file.as_file().metadata()?.len()
                && whole.raw_end < whole.total
            {
                let chunk = self.api.range(&endpoint, whole.raw_end, PAGE_BYTES)?;
                ensure!(
                    chunk.start == whole.raw_end
                        && chunk.bytes.len() <= PAGE_BYTES
                        && (whole.raw_end == 0
                            || (chunk.total == whole.total && chunk.etag == whole.etag)),
                    "Job log object changed; last valid page retained"
                );
                ensure!(
                    !chunk.bytes.is_empty()
                        && chunk.start + chunk.bytes.len() as u64 <= chunk.total,
                    "Invalid log range"
                );
                whole.poisoned = true;
                for bytes in chunk.bytes.chunks(65536) {
                    check(cancel, Instant::now())?;
                    whole.writer.write_all(&expanded(bytes))?;
                }
                whole.writer.flush()?;
                whole.poisoned = false;
                whole.total = chunk.total;
                whole.etag = chunk.etag;
                whole.raw_end += chunk.bytes.len() as u64;
                if whole.origin.is_none() {
                    let mut prefix = Vec::new();
                    whole
                        .file
                        .reopen()?
                        .take(PAGE_BYTES as u64)
                        .read_to_end(&mut prefix)?;
                    whole.origin = Log::first_timestamp(&prefix);
                }
            }
            return page(
                &whole.file,
                request.start,
                whole.origin,
                whole.raw_end < whole.total,
                format!(
                    "Whole job · downloaded {} / {} bytes · not attributed to a step",
                    whole.raw_end, whole.total
                ),
            );
        }
        let OutputId::Step { number, position } = request.output else {
            unreachable!()
        };
        ensure!(
            value["steps"]
                .as_array()
                .and_then(|s| s.get(position))
                .and_then(|s| s["number"].as_u64())
                == Some(number),
            "Step position/number changed"
        );
        if store
            .member
            .as_ref()
            .is_none_or(|m| m.job != key || m.output != request.output)
        {
            store.member = None; // Replacements do not double the disk budget.
            let direct = NamedTempFile::new()?;
            let endpoint_step =
                self.endpoint(&format!("actions/jobs/{}/steps/{position}/logs", key.id));
            let result = self
                .api
                .download(&endpoint_step, direct.reopen()?, SPOOL_BYTES);
            check(cancel, Instant::now())?;
            let (file, source) = if result.is_ok() {
                let file = decode(direct.reopen()?, cancel)?;
                drop(direct);
                (
                    file,
                    "Step endpoint · complete member validated".to_string(),
                )
            } else {
                drop(direct);
                let detail = self.ci_detail(key.run, head)?;
                ensure!(
                    !detail.run.status.active() && detail.run.status != Status::Unknown,
                    "Step endpoint unavailable; archive waits for attempt completion. Whole-job paging remains available for completed jobs"
                );
                ensure!(
                    detail.warnings.is_empty(),
                    "Step association unavailable with partial attempt jobs; use whole-job paging"
                );
                let job = detail
                    .jobs
                    .iter()
                    .find(|j| j.key == key)
                    .context("Step job absent from frozen attempt")?;
                let folder = job
                    .archive_name
                    .as_ref()
                    .context("Unsupported archive job name; use whole-job paging")?;
                ensure!(
                    !folder.is_empty()
                        && detail.jobs.iter().all(|j| j.archive_name.is_some())
                        && detail
                            .jobs
                            .iter()
                            .filter(|j| j.archive_name.as_ref() == Some(folder))
                            .count()
                            == 1,
                    "Ambiguous archive job name; use whole-job paging"
                );
                if store.archive.is_none() {
                    let zip = tempfile::tempfile()?;
                    self.api.download(
                        &self.endpoint(&format!(
                            "actions/runs/{}/attempts/{}/logs",
                            key.run.id, key.run.attempt
                        )),
                        zip.try_clone()?,
                        SPOOL_BYTES,
                    )?;
                    store.archive = Some(bounded_archive(zip)?.into_inner());
                }
                let guarded = CancelFile {
                    file: store.archive.as_ref().unwrap().try_clone()?,
                    cancel,
                    started: Instant::now(),
                };
                let mut archive = zip::ZipArchive::with_config(
                    zip::read::Config {
                        archive_offset: zip::read::ArchiveOffset::Known(0),
                    },
                    guarded,
                )?;
                let prefix = format!("{folder}/{number}_");
                let mut matches = Vec::new();
                for i in 0..archive.len() {
                    let item = archive.by_index_data(i)?;
                    let name = item.name()?;
                    if name.starts_with(&prefix)
                        && name.ends_with(".txt")
                        && !name[prefix.len()..].contains('/')
                    {
                        matches.push(i);
                    }
                }
                if matches.len() != 1 {
                    store.archive = None;
                }
                ensure!(
                    matches.len() == 1,
                    "Step output unavailable or ambiguous in archive; open Whole job (paged) below"
                );
                let decoded = archive
                    .by_index_with_options(
                        matches[0],
                        zip::read::ZipReadOptions::new().enforce_header_consistency(true),
                    )
                    .map_err(anyhow::Error::from)
                    .and_then(|file| decode(file, cancel));
                if decoded.is_err() {
                    store.archive = None;
                }
                let file = decoded?;
                (
                    file,
                    "Frozen-attempt archive · complete member CRC validated".to_string(),
                )
            };
            let origin = self
                .api
                .range(&endpoint, 0, PAGE_BYTES)
                .ok()
                .and_then(|r| Log::first_timestamp(&r.bytes));
            store.member = Some(Member {
                job: key,
                output: request.output,
                file,
                origin,
                source,
            });
        }
        let member = store.member.as_ref().unwrap();
        page(
            &member.file,
            request.start,
            member.origin,
            false,
            format!(
                "{}{}",
                member.source,
                if member.origin.is_none() {
                    " · timestamp origin unavailable (absolute timestamps retained)"
                } else {
                    ""
                }
            ),
        )
    }
}
#[cfg(test)]
#[path = "../../tests/unit/ci_log_spools.rs"]
mod tests;
