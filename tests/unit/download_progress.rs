use super::*;
use crate::transfer::{Phase, Progress as Sample, Shared};
use std::io::{Cursor, Seek, SeekFrom};

#[test]
fn headers_never_enter_spool_and_only_complete_identity_bodies_validate() {
    for (headers, body, valid) in [
        ("Content-Length: 3\r\n", "abc", true),
        ("", "abc", true),
        ("Content-Length: 0\r\n", "", true),
        ("Content-Length: 4\r\n", "abc", false),
        ("Content-Length: 2\r\n", "abc", false),
        ("Content-Length: 3\r\nContent-Length: 3\r\n", "abc", false),
        (
            "Content-Encoding: gzip\r\nContent-Length: 3\r\n",
            "abc",
            false,
        ),
        ("Content-Length: 200\r\n", "abc", false),
    ] {
        let bytes = format!(
            "HTTP/2.0 200 OK\r\nLocation: https://private.invalid/?sig=SECRET\r\n{headers}\r\n{body}"
        );
        let mut file = tempfile::tempfile().unwrap();
        let progress = Shared::default();
        let result = copy_http(
            Cursor::new(bytes),
            file.try_clone().unwrap(),
            100,
            Some(progress.clone()),
        );
        assert_eq!(result.is_ok(), valid, "{headers}");
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut saved = String::new();
        file.read_to_string(&mut saved).unwrap();
        assert!(!saved.contains("SECRET") && !saved.contains("HTTP/"));
        if valid {
            assert_eq!(saved, body);
            let sample = *progress.lock().unwrap();
            assert_eq!(sample.received, body.len() as u64);
            assert!(!sample.label().contains("100%"));
            assert_eq!(
                sample.total,
                if headers.is_empty() {
                    None
                } else {
                    Some(body.len() as u64)
                }
            );
        }
    }
}
#[test]
fn real_pipe_reports_intermediate_body_bytes_and_cancels_owned_child() {
    for known in [false, true] {
        let progress = Shared::default();
        let observed = progress.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let control = cancel.clone();
        let file = tempfile::tempfile().unwrap();
        let mut command = Command::new("sh");
        command.args(["-c", if known {
            "printf 'HTTP/1.1 200 OK\\r\\nContent-Length: 8192\\r\\n\\r\\n'; head -c 4096 /dev/zero; sleep 5; head -c 4096 /dev/zero"
        } else {
            "printf 'HTTP/1.1 200 OK\\r\\n\\r\\n'; head -c 4096 /dev/zero; sleep 5; head -c 4096 /dev/zero"
        }]);
        let handle =
            thread::spawn(move || download_http(command, file, &cancel, 8192, Some(progress)));
        let until = Instant::now() + Duration::from_secs(2);
        while observed.lock().unwrap().received < 4096 {
            assert!(Instant::now() < until, "no intermediate progress");
            thread::sleep(Duration::from_millis(5));
        }
        let sample = *observed.lock().unwrap();
        assert_eq!(sample.received, 4096);
        assert_eq!(sample.total, known.then_some(8192));
        assert_eq!(sample.phase, Phase::Downloading);
        assert!(!handle.is_finished());
        let start = Instant::now();
        control.store(true, Ordering::Relaxed);
        assert!(handle.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
#[test]
fn header_refusal_terminates_slow_child_without_exposing_capability() {
    let mut command = Command::new("sh");
    command.args(["-c","printf 'HTTP/1.1 200 OK\\r\\nContent-Length: 999999999\\r\\nLocation: https://private/?sig=SECRET\\r\\n\\r\\n'; sleep 5"]);
    let start = Instant::now();
    let error = download_http(
        command,
        tempfile::tempfile().unwrap(),
        &AtomicBool::new(false),
        128,
        Some(Shared::default()),
    )
    .unwrap_err()
    .to_string();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(!error.contains("SECRET") && !error.contains("https:"));
    let bytes = format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "x".repeat(65536));
    assert!(copy_http(Cursor::new(bytes), tempfile::tempfile().unwrap(), 128, None).is_err());
}
#[test]
fn latest_slot_phases_reset_sizes_and_unknown_totals_never_claim_a_percentage() {
    let slot = Shared::default();
    for n in 0..10000 {
        *slot.lock().unwrap() = Sample {
            phase: Phase::Downloading,
            received: n,
            total: None,
        };
    }
    assert_eq!(slot.lock().unwrap().received, 9999);
    assert!(!slot.lock().unwrap().label().contains('%'));
    *slot.lock().unwrap() = Sample::phase(Phase::Indexing);
    assert_eq!(
        *slot.lock().unwrap(),
        Sample {
            phase: Phase::Indexing,
            received: 0,
            total: None
        }
    );
}
