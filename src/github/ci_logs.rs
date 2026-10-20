//! Bounded, private CI spools. No archive paths are ever extracted.
use super::{Api, GitHub};
use crate::ci::*;
use anyhow::{Context as _, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

pub const PAGE_BYTES: usize = 256 * 1024;
const PAGE_LINES: usize = 8_000;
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
#[derive(Debug)]
pub struct RangeUnsatisfiable;
impl std::fmt::Display for RangeUnsatisfiable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Log byte range is no longer satisfiable (HTTP 416)")
    }
}
impl std::error::Error for RangeUnsatisfiable {}
pub fn parse_range(bytes: &[u8], start: u64, length: usize) -> Result<ByteRange> {
    let end = bytes
        .windows(4)
        .position(|v| v == b"\r\n\r\n")
        .context("Missing HTTP log headers")?;
    ensure!(end <= 64 * 1024, "Oversized HTTP log headers");
    let headers = std::str::from_utf8(&bytes[..end])?;
    let mut lines = headers.lines();
    let status = lines.next().and_then(|s| s.split_whitespace().nth(1));
    if status == Some("416") {
        return Err(RangeUnsatisfiable.into());
    }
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
pub(super) fn check(cancel: &AtomicBool, started: Instant) -> Result<()> {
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
pub(super) fn decode(mut read: impl Read, cancel: &AtomicBool) -> Result<NamedTempFile> {
    let file = NamedTempFile::new()?;
    let mut writer = crate::ansi::Writer::new(LimitedFile {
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
            "Step output exceeds the 480 MiB decoded budget"
        );
        writer.write_all(&expanded(&buffer[..n]))?;
    }
    writer.flush()?;
    Ok(file)
}

struct Whole {
    job: JobKey,
    file: NamedTempFile,
    writer: crate::ansi::Writer<LimitedFile>,
    raw_end: u64,
    total: u64,
    etag: String,
    origin: Option<Timestamp>,
    poisoned: bool,
    token: [u8; 32],
    origin_fixed: bool,
}
#[derive(Debug)]
struct ChangedLog;
impl std::fmt::Display for ChangedLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Job log object changed")
    }
}
impl std::error::Error for ChangedLog {}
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
    source: OutputSource,
    token: [u8; 32],
}
#[derive(Default)]
pub struct Store {
    bound: Option<(crate::ci::Context, RunKey)>,
    archive: Option<File>,
    member: Option<Member>,
    whole: Option<Whole>,
    qualified: Option<(JobKey, String, serde_json::Value)>,
    detail: Option<Detail>,
    origin: Option<(JobKey, Option<Timestamp>)>,
    reconstructed: Option<super::ci_reconstruct::Reconstruction>,
    archive_steps: BTreeSet<(JobKey, u64)>,
}
impl Store {
    fn reconstructed_page(
        &mut self,
        request: OutputRequest,
        cancel: &AtomicBool,
    ) -> Result<OutputPage> {
        self.member = None;
        let reconstructed = self
            .reconstructed
            .as_ref()
            .context("Missing reconstruction")?;
        ensure!(
            reconstructed.job == request.job,
            "Reconstructed job identity changed"
        );
        let (file, token) = reconstructed.slice(request.output, cancel)?;
        self.member = Some(Member {
            job: request.job,
            output: request.output,
            file,
            token,
            origin: reconstructed.origin,
            source: OutputSource::Reconstructed,
        });
        let member = self.member.as_ref().unwrap();
        page(
            &member.file,
            request,
            member.origin,
            false,
            member.source.clone(),
            member.token,
        )
    }
    /// Only terminal, complete metadata can qualify a frozen archive inventory.
    /// Progressive/active metadata must be reacquired rather than frozen here.
    pub(crate) fn remember_detail(&mut self, detail: Detail) {
        self.detail = (!detail.run.status.active()
            && detail.run.status != Status::Unknown
            && detail
                .jobs
                .iter()
                .all(|job| !job.status.active() && job.status != Status::Unknown)
            && detail.warnings.is_empty())
        .then_some(detail);
    }
    pub fn prepare(&mut self, context: &crate::ci::Context, run: RunKey) {
        if self.bound.as_ref() != Some(&(context.clone(), run)) {
            *self = Self::default();
            self.bound = Some((context.clone(), run));
        }
    }
}
pub(crate) fn page(
    file: &NamedTempFile,
    request: OutputRequest,
    origin: Option<Timestamp>,
    more: bool,
    source: OutputSource,
    token: [u8; 32],
) -> Result<OutputPage> {
    let (start, end) = if request.expected.is_some_and(|old| old != token) {
        (0, None)
    } else {
        (request.start, request.end)
    };
    let total = file.as_file().metadata()?.len();
    ensure!(
        start <= total,
        "Log window expired; close and reopen output"
    );
    let mut read = file.reopen()?;
    let continuation = if start > 0 {
        read.seek(SeekFrom::Start(start - 1))?;
        let mut byte = [0];
        read.read_exact(&mut byte)?;
        byte[0] != b'\n'
    } else {
        false
    };
    let style = if continuation {
        // Canonical checkpoints bound giant-line style look-behind. Normal
        // physical lines are independently styled by the streaming sanitizer.
        let before = start.saturating_sub(8192);
        read.seek(SeekFrom::Start(before))?;
        let mut prefix = vec![0; (start - before) as usize];
        read.read_exact(&mut prefix)?;
        let at = prefix.windows(3).rposition(|w| w == b"\x1b[0").unwrap_or(0);
        crate::ansi::Text::parse(&prefix[at..], Default::default()).style
    } else {
        Default::default()
    };
    read.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    let limit = end.map_or(PAGE_BYTES as u64, |end| end.saturating_sub(start));
    ensure!(
        limit <= PAGE_BYTES as u64 && (limit > 0 || (start == total && !more)),
        "Invalid decoded log boundary"
    );
    read.take(limit).read_to_end(&mut bytes)?;
    if let Some(end) = end {
        ensure!(
            start + bytes.len() as u64 == end,
            "Previously read log boundary is unavailable"
        );
    }
    let at_end = start + bytes.len() as u64 == total && !more;
    if end.is_none()
        && !at_end
        && let Some(last) = bytes.iter().rposition(|b| *b == b'\n')
    {
        bytes.truncate(last + 1);
    }
    // The sanitized spool is UTF-8. Never split a character at a giant-line boundary.
    if let Err(error) = std::str::from_utf8(&bytes)
        && error.error_len().is_none()
    {
        bytes.truncate(error.valid_up_to());
    }
    // A giant-line page must not split a canonical SGR control.
    if let Some(escape) = bytes.iter().rposition(|b| *b == 0x1b)
        && !bytes[escape..].contains(&b'm')
    {
        bytes.truncate(escape);
    }
    // Keep every retained line pageable instead of silently dropping lines >30k.
    if let Some((i, _)) = bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(PAGE_LINES - 1)
    {
        bytes.truncate(i + 1);
    }
    let end = start + bytes.len() as u64;
    let next = (end < total || more).then_some(end);
    ensure!(
        next.is_none() || end > start,
        "No readable log text in this download; retry to continue"
    );
    let mut log = Log::parse_styled_fragment(&bytes, origin, continuation, style);
    if next.is_some() && bytes.last() != Some(&b'\n') {
        log.truncated = true;
    }
    Ok(OutputPage {
        output: request.output,
        token,
        log,
        start,
        next,
        total,
        source,
    })
}
pub(super) fn fingerprint(
    file: &NamedTempFile,
    origin: Option<Timestamp>,
    cancel: &AtomicBool,
) -> Result<[u8; 32]> {
    let mut read = file.reopen()?;
    let mut hash = Sha256::new();
    hash.update(b"ght-safe-sgr-spool-v1");
    hash.update(format!("{origin:?}").as_bytes());
    let mut bytes = [0; 65536];
    let started = Instant::now();
    loop {
        check(cancel, started)?;
        let n = read.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        hash.update(&bytes[..n]);
    }
    Ok(hash.finalize().into())
}
impl<A: Api> GitHub<A> {
    pub fn ci_first_window(&self, job: JobKey, head: &str) -> Result<OutputPage> {
        self.ci_output(
            OutputRequest {
                job,
                output: OutputId::Job,
                start: 0,
                expected: None,
                end: None,
                refresh: false,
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
                expected: None,
                end: None,
                refresh: false,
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
        if request.refresh {
            ensure!(
                request.start == 0 && request.expected.is_none() && request.end.is_none(),
                "Source refresh requires an initial read without retained boundaries"
            );
            check(cancel, Instant::now())?;
            // Only explicit retry discards a frozen missing-member inventory.
            // Keep the binding; all authority is reacquired before reading bytes.
            let bound = store.bound.take();
            *store = Store {
                bound,
                ..Default::default()
            };
        }
        let key = request.job;
        if store
            .qualified
            .as_ref()
            .is_none_or(|(job, h, _)| *job != key || h != head)
        {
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
            store.qualified = Some((key, head.into(), value));
        }
        let value = &store.qualified.as_ref().unwrap().2;
        // These checks are outside the fallback boundary: unrelated jobs/steps
        // can never acquire authority merely because an alternative exists.
        if let OutputId::Step { number, position } = request.output {
            ensure!(
                value["steps"]
                    .as_array()
                    .and_then(|s| s.get(position))
                    .and_then(|s| s["number"].as_u64())
                    == Some(number),
                "Step position/number changed"
            );
        }
        check(cancel, Instant::now())?;
        // Alternative transports must preserve the requested output identity.
        // A combined job stream cannot substitute for an unavailable step.
        let result = self.ci_output_exact(request, head, store, cancel);
        let page = match result {
            Ok(page) => page,
            Err(error) if error.is::<ChangedLog>() => {
                check(cancel, Instant::now())?;
                store.whole = None;
                // Exactly one fresh acquisition. A second change is a visible
                // read failure, not an unbounded restart loop.
                self.ci_output_exact(
                    OutputRequest {
                        start: 0,
                        end: None,
                        ..request
                    },
                    head,
                    store,
                    cancel,
                )?
            }
            Err(error) => return Err(error),
        };
        if request.expected.is_some_and(|old| old != page.token) && page.start != 0 {
            return self.ci_output_exact(
                OutputRequest {
                    output: page.output,
                    start: 0,
                    end: None,
                    expected: None,
                    ..request
                },
                head,
                store,
                cancel,
            );
        }
        Ok(page)
    }
    fn ci_output_exact(
        &self,
        request: OutputRequest,
        head: &str,
        store: &mut Store,
        cancel: &AtomicBool,
    ) -> Result<OutputPage> {
        let key = request.job;
        let value = &store.qualified.as_ref().unwrap().2;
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
            // The retained internal whole-job primitive does not need both
            // reconstructed and selected-step spools at the same time.
            store.reconstructed = None;
            if store
                .member
                .as_ref()
                .is_some_and(|m| m.output != OutputId::Job)
            {
                store.member = None;
            }
            if let Some(member) = &store.member
                && member.job == key
                && member.output == OutputId::Job
            {
                return page(
                    &member.file,
                    request,
                    member.origin,
                    false,
                    member.source.clone(),
                    member.token,
                );
            }
            if store
                .whole
                .as_ref()
                .is_none_or(|w| w.job != key || w.poisoned)
            {
                store.whole = None;
                let file = NamedTempFile::new()?;
                let writer = crate::ansi::Writer::new(LimitedFile {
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
                    token: [0; 32],
                    origin_fixed: false,
                });
            }
            let whole = store.whole.as_mut().unwrap();
            let started = Instant::now();
            let mut chunks = 0;
            let mut reached_cursor = false;
            let mut start = request.start;
            while (request
                .end
                .filter(|_| start == request.start)
                .unwrap_or_else(|| start.saturating_add(PAGE_BYTES as u64))
                > whole.file.as_file().metadata()?.len()
                // A known empty terminal segment must re-prove raw EOF after
                // spool eviction; its decoded cursor alone proves no such end.
                || request.end==Some(start))
                && whole.raw_end < whole.total
            {
                check(cancel, started)?;
                if !reached_cursor && whole.file.as_file().metadata()?.len() >= start {
                    chunks = 0;
                    reached_cursor = true;
                }
                if whole.raw_end >= SPOOL_BYTES as u64 {
                    if whole.file.as_file().metadata()?.len() > start {
                        break;
                    }
                    anyhow::bail!(
                        "Job log download limit reached (480 MiB); retained output is not the end of the log"
                    );
                }
                if chunks >= 8 && whole.file.as_file().metadata()?.len() > start {
                    break;
                }
                ensure!(
                    chunks < 8 || start > whole.file.as_file().metadata()?.len(),
                    "No readable text within the download budget; retry to continue"
                );
                // Replaying to a retained decoded cursor may take many chunks;
                // raw bytes, wall time and cancellation still bound that work.
                let length = PAGE_BYTES.min(SPOOL_BYTES - whole.raw_end as usize);
                let chunk = match self.api.range(&endpoint, whole.raw_end, length) {
                    Ok(chunk) => chunk,
                    Err(error) if whole.raw_end == 0 => {
                        check(cancel, started)?;
                        let raw = NamedTempFile::new()?;
                        self.api
                            .download(&endpoint, raw.reopen()?, SPOOL_BYTES)
                            .map_err(|_| error)?;
                        let file = decode(raw.reopen()?, cancel)?;
                        let mut prefix = Vec::new();
                        file.reopen()?
                            .take(PAGE_BYTES as u64)
                            .read_to_end(&mut prefix)?;
                        let origin = Log::first_timestamp(&prefix);
                        let token = fingerprint(&file, origin, cancel)?;
                        let result =
                            page(&file, request, origin, false, "Job endpoint".into(), token)?;
                        store.member = Some(Member {
                            job: key,
                            output: OutputId::Job,
                            file,
                            origin,
                            source: "Job endpoint".into(),
                            token,
                        });
                        store.whole = None;
                        return Ok(result);
                    }
                    // 416 can mean an object became shorter than our old raw
                    // cursor. The caller permits one fresh origin acquisition,
                    // which must establish a new token before App replaces data.
                    Err(error) if error.is::<RangeUnsatisfiable>() => return Err(ChangedLog.into()),
                    Err(error) => return Err(error),
                };
                ensure!(
                    chunk.start == whole.raw_end && chunk.bytes.len() <= length,
                    "Invalid log range"
                );
                if whole.raw_end != 0 && (chunk.total != whole.total || chunk.etag != whole.etag) {
                    return Err(ChangedLog.into());
                }
                ensure!(
                    !chunk.bytes.is_empty()
                        && chunk.start + chunk.bytes.len() as u64 <= chunk.total
                        && (chunk.bytes.len() == length
                            || chunk.start + chunk.bytes.len() as u64 == chunk.total),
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
                chunks += 1;
                if !whole.origin_fixed && whole.origin.is_none() {
                    let mut prefix = Vec::new();
                    whole
                        .file
                        .reopen()?
                        .take(PAGE_BYTES as u64)
                        .read_to_end(&mut prefix)?;
                    whole.origin = Log::first_timestamp(&prefix);
                }
                let mut hash = Sha256::new();
                hash.update(b"ght-safe-sgr-spool-v1");
                hash.update(whole.etag.as_bytes());
                hash.update(whole.total.to_le_bytes());
                hash.update(format!("{:?}", whole.origin).as_bytes());
                whole.token = hash.finalize().into();
                if request.expected.is_some_and(|old| old != whole.token) {
                    start = 0;
                }
            }
            let result = page(
                &whole.file,
                request,
                whole.origin,
                whole.raw_end < whole.total,
                format!(
                    "Whole job · downloaded {} / {} bytes · not attributed to a step",
                    whole.raw_end, whole.total
                )
                .into(),
                whole.token,
            );
            if result.is_ok() {
                whole.origin_fixed = true;
            }
            return result;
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
            && let Some(reconstructed) = store.reconstructed.as_ref().filter(|r| {
                r.job == key
                    && r.contains(request.output)
                    && !store.archive_steps.contains(&(key, number))
            })
        {
            let _ = reconstructed;
            return store.reconstructed_page(request, cancel);
        }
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
                self.api.log_phase(crate::transfer::Phase::Decoding);
                let file = decode(direct.reopen()?, cancel)?;
                drop(direct);
                (
                    file,
                    "Step endpoint · complete member validated".to_string(),
                )
            } else {
                drop(direct);
                self.api.log_phase(crate::transfer::Phase::Locating);
                if store
                    .detail
                    .as_ref()
                    .is_none_or(|detail| detail.run.key != key.run || detail.run.head != head)
                {
                    store.remember_detail(self.ci_detail(key.run, head)?);
                }
                let detail = store.detail.as_ref().context(
                    "Step endpoint unavailable; no complete frozen-attempt inventory is available",
                )?;
                ensure!(
                    !detail.run.status.active() && detail.run.status != Status::Unknown,
                    "Step endpoint unavailable; archive waits for attempt completion"
                );
                ensure!(
                    detail.warnings.is_empty(),
                    "Step association unavailable with partial attempt jobs"
                );
                let job = detail
                    .jobs
                    .iter()
                    .find(|j| j.key == key)
                    .context("Step job absent from frozen attempt")?;
                let folder = job
                    .archive_name
                    .as_ref()
                    .context("Unsupported archive job name; step association unavailable")?;
                ensure!(
                    !folder.is_empty()
                        && detail.jobs.iter().all(|j| j.archive_name.is_some())
                        && detail
                            .jobs
                            .iter()
                            .filter(|j| j.archive_name.as_ref() == Some(folder))
                            .count()
                            == 1,
                    "Ambiguous archive job name; step association unavailable"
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
                    self.api.log_phase(crate::transfer::Phase::Decoding);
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
                    if let Some(tail) = name.strip_prefix(&format!("{folder}/"))
                        && !tail.contains('/')
                        && tail.ends_with(".txt")
                        && let Some((number, _)) = tail.split_once('_')
                        && let Ok(number) = number.parse::<u64>()
                    {
                        store.archive_steps.insert((key, number));
                    }
                    if name.starts_with(&prefix)
                        && name.ends_with(".txt")
                        && !name[prefix.len()..].contains('/')
                    {
                        matches.push(i);
                    }
                }
                // A missing member does not invalidate a qualified archive.
                // Keep its inventory for other steps instead of redownloading.
                ensure!(
                    matches.len() <= 1,
                    "Ambiguous step members in the log archive"
                );
                if matches.is_empty() {
                    if store.reconstructed.as_ref().is_some_and(|r| r.job == key) {
                        // Exact sources had their chance. An already indexed
                        // missing span is not a reason to recurse/rebuild.
                        drop(archive);
                        return store.reconstructed_page(request, cancel);
                    }
                    // Unique job association was checked above. The numbered root
                    // member is combined job content, not already step-attributed.
                    let mut roots = Vec::new();
                    for i in 0..archive.len() {
                        let item = archive.by_index_data(i)?;
                        let name = item.name()?;
                        if let Some((ordinal, rest)) = name.split_once('_')
                            && !ordinal.is_empty()
                            && ordinal.bytes().all(|b| b.is_ascii_digit())
                            && rest == format!("{folder}.txt")
                        {
                            roots.push(i);
                        }
                    }
                    ensure!(
                        roots.len() == 1,
                        "No unique output for this step; no qualified combined log to reconstruct"
                    );
                    self.api.log_phase(crate::transfer::Phase::Decoding);
                    let decoded = archive
                        .by_index_with_options(
                            roots[0],
                            zip::read::ZipReadOptions::new().enforce_header_consistency(true),
                        )
                        .map_err(anyhow::Error::from)
                        .and_then(|file| decode(file, cancel));
                    drop(archive);
                    if decoded.is_err() {
                        store.archive = None;
                    }
                    let file = decoded?;
                    let steps = self
                        .ci_job(&store.qualified.as_ref().unwrap().2, key.run, head)?
                        .steps;
                    self.api.log_phase(crate::transfer::Phase::Indexing);
                    store.whole = None;
                    store.reconstructed = Some(super::ci_reconstruct::Reconstruction::build(
                        key, file, &steps, cancel,
                    )?);
                    return store.reconstructed_page(request, cancel);
                }
                self.api.log_phase(crate::transfer::Phase::Decoding);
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
            let origin = if let Some((job, origin)) = store.origin
                && job == key
            {
                origin
            } else {
                let probe = self.api.range(&endpoint, 0, PAGE_BYTES);
                check(cancel, Instant::now())?;
                match probe {
                    Ok(range) => {
                        let origin = Log::first_timestamp(&range.bytes);
                        store.origin = Some((key, origin));
                        origin
                    }
                    Err(_) => None, // A transient failure is not cached absence.
                }
            };
            let token = fingerprint(&file, origin, cancel)?;
            store.member = Some(Member {
                job: key,
                output: request.output,
                file,
                origin,
                source: source.into(),
                token,
            });
        }
        let member = store.member.as_ref().unwrap();
        page(
            &member.file,
            request,
            member.origin,
            false,
            member.source.clone(),
            member.token,
        )
    }
}
#[cfg(test)]
#[path = "../../tests/unit/ci_log_spools.rs"]
mod tests;
