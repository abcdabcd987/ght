use super::*;

#[test]
fn range_contract_rejects_wrong_offsets_total_validators_and_ignored_ranges() {
    let good =
        b"HTTP/2.0 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nETag: \"fixed\"\r\n\r\nabc";
    assert_eq!(parse_range(good, 3, 8).unwrap().bytes, b"abc");
    assert!(parse_range(good, 0, 8).is_err());
    assert!(parse_range(b"HTTP/2.0 200 OK\r\n\r\nabc", 3, 8).is_err());
    assert!(
        parse_range(
            b"HTTP/2.0 206 OK\r\nContent-Range: bytes 0-2/9\r\nETag: \"fixed\"\r\n\r\nabc",
            0,
            8
        )
        .is_err()
    );
    assert!(
        parse_range(
            b"HTTP/2.0 206 OK\r\nContent-Range: bytes 0-2/3\r\nETag: W/\"weak\"\r\n\r\nabc",
            0,
            8
        )
        .is_err()
    );
    for name in ["a?b", "a:b", "a/b", "a\\b", " a", "a ", ".."] {
        assert!(archive_job_name(name).is_none());
    }
}
#[test]
fn zip_preflight_rejects_directory_budgets_before_library_allocation() {
    let mut file = tempfile::tempfile().unwrap();
    let mut writer = zip::ZipWriter::new(file.try_clone().unwrap());
    writer
        .start_file("job/1_step.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"safe").unwrap();
    writer.finish().unwrap();
    assert!(bounded_archive(file.try_clone().unwrap()).is_ok());
    file.seek(SeekFrom::End(-12)).unwrap();
    file.write_all(&u32::MAX.to_le_bytes()).unwrap();
    assert!(bounded_archive(file).is_err());
}
#[test]
fn sanitizer_and_page_boundaries_preserve_unicode_tabs_controls_and_elapsed_origin() {
    let mut bytes = b"2026-10-18T00:00:00Z first\n".to_vec();
    bytes.extend_from_slice(b"\x1b]52;c;");
    bytes.extend(vec![b'x'; PAGE_BYTES + 20]);
    bytes.extend_from_slice(b"\x07");
    bytes.extend_from_slice("2026-10-18T00:00:01.000002Z ü\tlast\n".as_bytes());
    let file = decode(&bytes[..], &AtomicBool::new(false)).unwrap();
    let mut plain = String::new();
    file.reopen().unwrap().read_to_string(&mut plain).unwrap();
    assert!(!plain.contains("xxx") && plain.contains("ü    last"));
    let origin = Log::first_timestamp(plain.as_bytes());
    let first = page(
        &file,
        OutputRequest {
            job: JobKey {
                run: RunKey { id: 1, attempt: 1 },
                id: 1,
            },
            output: OutputId::Job,
            start: 0,
            expected: None,
            end: None,
            refresh: false,
        },
        origin,
        false,
        "test".into(),
        [1; 32],
    )
    .unwrap();
    assert_eq!(first.log.elapsed, vec![Some(0), Some(1_000_002)]);
    let cancel = AtomicBool::new(true);
    assert!(decode(&bytes[..], &cancel).is_err());
    let mut read = CancelFile {
        file: file.reopen().unwrap(),
        cancel: &cancel,
        started: Instant::now(),
    };
    assert!(read.read(&mut [0; 1]).is_err());
}

#[test]
fn sgr_survives_spool_page_boundaries_giant_lines_timestamp_clipping_and_backscroll() {
    let raw = format!(
        "\u{feff}\x1b[1;38;2;12;34;56m2026-10-18T00:00:00Z {}\n2026-10-18T00:00:01Z colored\x1b[0m plain\n",
        "界".repeat(PAGE_BYTES)
    );
    let cancel = AtomicBool::new(false);
    let file = decode(raw.as_bytes(), &cancel).unwrap();
    let token = fingerprint(&file, None, &cancel).unwrap();
    let mut request = OutputRequest {
        job: JobKey {
            run: RunKey { id: 1, attempt: 1 },
            id: 1,
        },
        output: OutputId::Step {
            number: 5,
            position: 4,
        },
        start: 0,
        expected: None,
        end: None,
        refresh: false,
    };
    let origin = Log::first_timestamp(raw.as_bytes());
    let first = page(&file, request, origin, false, "sgr".into(), token).unwrap();
    assert!(first.log.lines[0].starts_with("界"));
    assert_eq!(first.log.styles[0][0].start, 0);
    assert_eq!(
        first.log.styles[0][0].style.fg,
        Some(crate::ansi::Color::Rgb(12, 34, 56))
    );
    request.expected = Some(token);
    request.start = first.next.unwrap();
    let second = page(&file, request, origin, false, "sgr".into(), token).unwrap();
    assert_eq!(second.log.styles[0][0].style, first.log.styles[0][0].style);
    assert!(second.log.lines[0].starts_with("界"));
    let mut last = second;
    while let Some(next) = last.next {
        request.start = next;
        last = page(&file, request, origin, false, "sgr".into(), token).unwrap();
    }
    let tail = last
        .log
        .lines
        .iter()
        .position(|l| l == "colored plain")
        .unwrap();
    assert_eq!(last.log.styles[tail][0].end, "colored".len());
    assert_eq!(last.log.elapsed[tail], Some(1_000_000));
    request.start = 0;
    request.end = first.next;
    assert_eq!(
        page(&file, request, origin, false, "sgr".into(), token).unwrap(),
        first
    );
    let changed = decode(raw.replace("12;34;56", "12;34;57").as_bytes(), &cancel).unwrap();
    assert_ne!(fingerprint(&changed, None, &cancel).unwrap(), token);
}
#[test]
fn real_download_spools_more_than_64mib_and_redacts_capability_errors() {
    let cancel = AtomicBool::new(false);
    let file = tempfile::tempfile().unwrap();
    let mut command = std::process::Command::new("sh");
    command.args(["-c", "head -c 68157440 /dev/zero"]);
    crate::process::download(
        command,
        file.try_clone().unwrap(),
        &cancel,
        70 * 1024 * 1024,
    )
    .unwrap();
    assert_eq!(file.metadata().unwrap().len(), 68_157_440);
    let mut command = std::process::Command::new("sh");
    command.args([
        "-c",
        "printf 'redirect failed https://example.invalid/log?sig=SECRET_CAPABILITY' >&2; exit 1",
    ]);
    let error = crate::process::download(command, tempfile::tempfile().unwrap(), &cancel, 1024)
        .unwrap_err()
        .to_string();
    assert!(!error.contains("SECRET_CAPABILITY") && !error.contains("https://"));
}

fn stored_zip() -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer
        .start_file(
            "job/4_tests.txt",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
    writer.write_all(b"x").unwrap();
    writer.finish().unwrap().into_inner()
}
#[test]
fn ambiguous_eocd_local_name_and_crc_corruption_are_refused() {
    let original = stored_zip();
    let central = original
        .windows(4)
        .position(|s| s == b"PK\x01\x02")
        .unwrap();
    let mut comment = original.clone();
    let end = comment.len();
    comment[end - 2..].copy_from_slice(&23u16.to_le_bytes());
    comment.extend_from_slice(b"PK\x05\x06");
    comment.extend([0; 19]);
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&comment).unwrap();
    assert!(bounded_archive(file).is_err());
    for local_name in [true, false] {
        let mut bytes = original.clone();
        if local_name {
            bytes[30] = b'X';
        } else {
            bytes[central - 1] ^= 1;
        }
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(&bytes).unwrap();
        let mut archive = bounded_archive(file).unwrap();
        let result = archive
            .by_index_with_options(
                0,
                zip::read::ZipReadOptions::new().enforce_header_consistency(true),
            )
            .map_err(anyhow::Error::from)
            .and_then(|f| decode(f, &AtomicBool::new(false)));
        assert!(result.is_err());
    }
}
#[test]
fn cancellation_interrupts_inflation_before_low_output_blocks_can_finish() {
    use std::sync::{Arc, atomic::AtomicUsize};
    struct During<'a> {
        inner: CancelFile<'a>,
        armed: Arc<AtomicBool>,
        count: Arc<AtomicUsize>,
    }
    impl Read for During<'_> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = self.inner.read(b)?;
            if self.armed.load(Ordering::Relaxed)
                && self.count.fetch_add(n, Ordering::Relaxed) + n >= 32768
            {
                self.inner.cancel.store(true, Ordering::Relaxed);
            }
            Ok(n)
        }
    }
    impl Seek for During<'_> {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(p)
        }
    }
    let original = stored_zip();
    let central = original
        .windows(4)
        .position(|s| s == b"PK\x01\x02")
        .unwrap();
    let local_end = central - 1;
    let mut compressed = [0, 0, 0, 255, 255].repeat(800_000);
    compressed.extend_from_slice(&[1, 1, 0, 254, 255, b'x']);
    let mut local = original[..local_end].to_vec();
    local[4..6].copy_from_slice(&20u16.to_le_bytes());
    local[8..10].copy_from_slice(&8u16.to_le_bytes());
    local[18..22].copy_from_slice(&(compressed.len() as u32).to_le_bytes());
    let mut tail = original[central..].to_vec();
    tail[6..8].copy_from_slice(&20u16.to_le_bytes());
    tail[10..12].copy_from_slice(&8u16.to_le_bytes());
    tail[20..24].copy_from_slice(&(compressed.len() as u32).to_le_bytes());
    let end = tail.len();
    tail[end - 6..end - 2]
        .copy_from_slice(&((local.len() + compressed.len()) as u32).to_le_bytes());
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&local).unwrap();
    file.write_all(&compressed).unwrap();
    file.write_all(&tail).unwrap();
    let mut valid = bounded_archive(file.try_clone().unwrap()).unwrap();
    let mut text = String::new();
    valid
        .by_index(0)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "x");
    let cancel = &AtomicBool::new(false);
    let armed = Arc::new(AtomicBool::new(false));
    let count = Arc::new(AtomicUsize::new(0));
    let reader = During {
        inner: CancelFile {
            file,
            cancel,
            started: Instant::now(),
        },
        armed: armed.clone(),
        count: count.clone(),
    };
    let mut archive = zip::ZipArchive::new(reader).unwrap();
    let member = archive.by_index(0).unwrap();
    armed.store(true, Ordering::Relaxed);
    assert!(decode(member, cancel).is_err());
    assert!(
        count.load(Ordering::Relaxed) <= 131072,
        "Cancellation waited for full decompression"
    );
}
