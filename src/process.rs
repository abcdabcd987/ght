//! Owned native command boundary shared by gh and Git; never runs remote source.
use anyhow::{Context, Result, bail, ensure};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub type Progress = Arc<Mutex<String>>;
#[cfg(test)]
#[path = "../tests/unit/download_progress.rs"]
mod download_tests;
#[cfg(test)]
#[path = "../tests/unit/process.rs"]
mod tests;
pub const CACHE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
const OUTPUT_LIMIT: usize = 64 * 1024 * 1024;

pub fn disk_bytes(path: &Path) -> Result<u64> {
    if !path.exists() {
        return Ok(0);
    }
    let mut total = 0u64;
    let mut pending = vec![path.to_path_buf()];
    while let Some(path) = pending.pop() {
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        ensure!(
            !meta.file_type().is_symlink(),
            "symlink in managed Git cache"
        );
        if meta.is_dir() {
            for entry in std::fs::read_dir(path)? {
                pending.push(entry?.path());
            }
        } else {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}
fn terminate(child: &mut std::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}
/// Output, time and cache thresholds are cancellation boundaries, not hard
/// byte-exact transfer caps. A fetch can overshoot between disk observations.
pub fn run(
    command: Command,
    input: Option<&[u8]>,
    cancel: &AtomicBool,
    timeout: Duration,
    progress: Option<Progress>,
    cache: Option<&Path>,
) -> Result<Vec<u8>> {
    run_codes(command, input, cancel, timeout, progress, cache, &[0])
}
pub fn run_codes(
    command: Command,
    input: Option<&[u8]>,
    cancel: &AtomicBool,
    timeout: Duration,
    progress: Option<Progress>,
    cache: Option<&Path>,
    accepted: &[i32],
) -> Result<Vec<u8>> {
    run_captured(
        command,
        input,
        cancel,
        timeout,
        progress,
        cache,
        Capture {
            accepted,
            file: None,
            limit: OUTPUT_LIMIT,
            http: false,
            transfer: None,
        },
    )
}
/// A scoped binary download spool, not an increase to JSON/Git stdout budgets.
pub fn download(
    command: Command,
    file: std::fs::File,
    cancel: &AtomicBool,
    limit: usize,
) -> Result<()> {
    download_inner(command, file, cancel, limit, false, None)
}
pub fn download_http(
    command: Command,
    file: std::fs::File,
    cancel: &AtomicBool,
    limit: usize,
    progress: Option<crate::transfer::Shared>,
) -> Result<()> {
    download_inner(command, file, cancel, limit, true, progress)
}
fn download_inner(
    command: Command,
    file: std::fs::File,
    cancel: &AtomicBool,
    limit: usize,
    http: bool,
    transfer: Option<crate::transfer::Shared>,
) -> Result<()> {
    let result = run_captured(
        command,
        None,
        cancel,
        Duration::from_secs(180),
        None,
        None,
        Capture {
            accepted: &[0],
            file: Some(file),
            limit,
            http,
            transfer,
        },
    );
    if let Err(error) = result {
        // Redirect errors may include signed capability URLs. Unlike ordinary
        // JSON/Git diagnostics, binary-download stderr must never reach UI.
        let message = error.to_string();
        bail!(
            "{}",
            if cancel.load(Ordering::Relaxed) {
                "Log download cancelled"
            } else if message.contains("HTTP 403") {
                "Log download denied (HTTP 403)"
            } else if message.contains("HTTP 404") {
                "Log download unavailable (HTTP 404)"
            } else if message.contains("output exceeds") {
                "Log download exceeded its byte budget"
            } else if message.contains("timed out") {
                "Log download timed out"
            } else {
                "Log download failed (transport/access/storage); no raw redirect diagnostics displayed"
            }
        );
    }
    Ok(())
}
struct Capture<'a> {
    accepted: &'a [i32],
    file: Option<std::fs::File>,
    limit: usize,
    http: bool,
    transfer: Option<crate::transfer::Shared>,
}
/// gh --include emits the final response headers followed by the decoded body.
/// Headers (including signed URLs) never enter a log spool or progress message.
fn copy_http(
    read: impl Read,
    mut file: std::fs::File,
    limit: usize,
    progress: Option<crate::transfer::Shared>,
) -> std::io::Result<u64> {
    use std::io::{BufRead, BufReader, Error};
    let mut read = BufReader::new(read);
    let mut header = Vec::new();
    loop {
        let n = read
            .by_ref()
            .take((65537 - header.len()) as u64)
            .read_until(b'\n', &mut header)?;
        if n == 0 || header.len() > 65536 {
            return Err(Error::other("Invalid or oversized HTTP log headers"));
        }
        if header.ends_with(b"\r\n\r\n") || header.ends_with(b"\n\n") {
            break;
        }
    }
    let header = std::str::from_utf8(&header).map_err(Error::other)?;
    let mut lines = header.lines();
    if lines.next().and_then(|s| s.split_whitespace().nth(1)) != Some("200") {
        return Err(Error::other("Log download did not return HTTP 200"));
    }
    let mut total = None;
    for line in lines {
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("content-encoding")
            && !value.trim().eq_ignore_ascii_case("identity")
        {
            return Err(Error::other("Encoded HTTP log size is not a decoded size"));
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            if total.is_some() {
                return Err(Error::other("Duplicate log size"));
            }
            let n: u64 = value.trim().parse().map_err(Error::other)?;
            if n > limit as u64 {
                return Err(Error::other("Log output exceeds download budget"));
            }
            total = Some(n);
        }
    }
    let mut received = 0;
    let mut buffer = [0; 65536];
    loop {
        if let Some(progress) = &progress {
            *progress.lock().unwrap() = crate::transfer::Progress {
                phase: crate::transfer::Phase::Downloading,
                received,
                total,
            };
        }
        let n = read.read(&mut buffer[..(limit as u64 + 1 - received).min(65536) as usize])?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])?;
        received += n as u64;
        if received > limit as u64 {
            return Ok(received); // Existing subprocess budget/cancellation handling.
        }
        if total.is_some_and(|total| received > total) {
            return Err(Error::other("Log body exceeds declared size"));
        }
    }
    if total.is_some_and(|total| received != total) {
        return Err(Error::other("Incomplete log download"));
    }
    Ok(received)
}
fn run_captured(
    mut command: Command,
    input: Option<&[u8]>,
    cancel: &AtomicBool,
    timeout: Duration,
    progress: Option<Progress>,
    cache: Option<&Path>,
    capture: Capture<'_>,
) -> Result<Vec<u8>> {
    ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
    if let Some(cache) = cache {
        ensure!(
            disk_bytes(cache)? <= CACHE_LIMIT,
            "Git cache exceeds 2 GiB budget"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .env_remove(crate::web_summary::ENV)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("could not start native command (git/gh must be installed)")?;
    let overflow = Arc::new(AtomicBool::new(false));
    let filter_refused = Arc::new(AtomicBool::new(false));
    let mut stdout = child.stdout.take().unwrap();
    let flag = overflow.clone();
    let reader_failed = Arc::new(AtomicBool::new(false));
    let reader_flag = reader_failed.clone();
    let limit = capture.limit;
    let output_file = capture.file;
    let out = thread::spawn(move || {
        let result = (|| -> std::io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            let count = if let Some(mut file) = output_file {
                if capture.http {
                    copy_http(stdout, file, limit, capture.transfer)?
                } else {
                    std::io::copy(&mut stdout.by_ref().take(limit as u64 + 1), &mut file)?
                }
            } else {
                stdout
                    .by_ref()
                    .take(limit as u64 + 1)
                    .read_to_end(&mut bytes)? as u64
            };
            if count > limit as u64 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(bytes)
        })();
        if result.is_err() {
            reader_flag.store(true, Ordering::Relaxed);
        }
        result
    });
    let mut stderr = child.stderr.take().unwrap();
    let filter_flag = filter_refused.clone();
    let require_filter = cache.is_some();
    let err = thread::spawn(move || -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut line = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let count = stderr.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            for &b in &buffer[..count] {
                if bytes.len() < 1024 * 1024 {
                    bytes.push(b);
                }
                if b == b'\n' || b == b'\r' {
                    if require_filter
                        && String::from_utf8_lossy(&line)
                            .contains("filtering not recognized by server")
                    {
                        filter_flag.store(true, Ordering::Relaxed);
                    }
                    if let Some(progress) = &progress {
                        let text = String::from_utf8_lossy(&line);
                        let text = text.trim().trim_start_matches("remote: ");
                        if [
                            "Receiving objects:",
                            "Resolving deltas:",
                            "Counting objects:",
                            "Compressing objects:",
                        ]
                        .iter()
                        .any(|p| text.starts_with(p))
                        {
                            *progress.lock().unwrap() =
                                format!("Git: {}", crate::domain::safe_text(text));
                        }
                    }
                    line.clear();
                } else if line.len() < 512 {
                    line.push(b);
                }
            }
        }
        Ok(bytes)
    });
    let input = input.map(|bytes| zeroize::Zeroizing::new(bytes.to_vec()));
    let writer = child.stdin.take().map(|mut stdin| {
        thread::spawn(move || stdin.write_all(input.as_ref().map_or(&[], |bytes| bytes.as_slice())))
    });
    let start = Instant::now();
    let mut last_disk = Instant::now();
    let result = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err(anyhow::anyhow!(
                "command cancelled; a remote write may have succeeded"
            ));
        }
        if start.elapsed() > timeout {
            break Err(anyhow::anyhow!(
                "command timed out; a remote write may have succeeded"
            ));
        }
        if overflow.load(Ordering::Relaxed) {
            break Err(anyhow::anyhow!(
                "command output exceeds {} MiB limit",
                limit / 1024 / 1024
            ));
        }
        if reader_failed.load(Ordering::Relaxed) {
            break Err(anyhow::anyhow!("download reader refused response"));
        }
        if filter_refused.load(Ordering::Relaxed) {
            break Err(anyhow::anyhow!(
                "Git server refused partial filtering; no automatic full-clone fallback"
            ));
        }
        if let Some(cache) = cache
            && last_disk.elapsed() >= Duration::from_millis(250)
        {
            last_disk = Instant::now();
            match disk_bytes(cache) {
                Ok(n) if n > CACHE_LIMIT => {
                    break Err(anyhow::anyhow!(
                        "Git cache exceeds 2 GiB budget; API reading remains available"
                    ));
                }
                Err(e) => break Err(e),
                _ => {}
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            // Fast local reads should not each pay a ten-millisecond floor.
            // Long commands retain the existing bounded, low-frequency wait.
            Ok(None) => thread::sleep(Duration::from_millis(
                if start.elapsed() < Duration::from_millis(10) {
                    1
                } else {
                    10
                },
            )),
            Err(e) => break Err(e.into()),
        }
    };
    // Even an exited wrapper may leave pipe-holding descendants.
    terminate(&mut child);
    let output = out
        .join()
        .map_err(|_| anyhow::anyhow!("output reader failed"))?;
    let errors = err
        .join()
        .map_err(|_| anyhow::anyhow!("stderr reader failed"))?;
    let wrote = writer.map(|w| w.join().map_err(|_| anyhow::anyhow!("input writer failed")));
    let status = result?;
    if let Some(wrote) = wrote {
        wrote??;
    }
    let bytes = output?;
    let errors = errors?;
    if let Some(cache) = cache {
        ensure!(
            disk_bytes(cache)? <= CACHE_LIMIT,
            "Git cache exceeds 2 GiB budget"
        );
    }
    ensure!(
        !filter_refused.load(Ordering::Relaxed),
        "Git server refused partial filtering; no automatic full-clone fallback"
    );
    ensure!(
        !overflow.load(Ordering::Relaxed) && bytes.len() <= limit,
        "command output exceeds {} MiB limit",
        limit / 1024 / 1024
    );
    if !status
        .code()
        .is_some_and(|code| capture.accepted.contains(&code))
    {
        bail!(
            "native command: {}",
            crate::domain::safe_text(&String::from_utf8_lossy(&errors)).trim()
        );
    }
    Ok(bytes)
}
