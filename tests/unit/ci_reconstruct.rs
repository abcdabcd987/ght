use super::*;
use crate::ci::{Log, Status};
use std::io::Write;

#[derive(serde::Deserialize)]
struct Capture {
    number: u64,
    name: String,
    started: String,
    completed: String,
    body: String,
}
fn key() -> JobKey {
    JobKey {
        run: crate::ci::RunKey {
            id: 39100012199,
            attempt: 1,
        },
        id: 117594181688,
    }
}
fn fixture() -> (Vec<u8>, Vec<Capture>) {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(include_bytes!(
        "../fixtures/ci-owned-step-oracle.zip"
    )))
    .unwrap();
    let mut whole = Vec::new();
    zip.by_name("whole.txt")
        .unwrap()
        .read_to_end(&mut whole)
        .unwrap();
    let captures = serde_json::from_reader(zip.by_name("steps.json").unwrap()).unwrap();
    (whole, captures)
}
fn text(bytes: &[u8]) -> Vec<String> {
    let file = super::super::ci_logs::decode(bytes, &AtomicBool::new(false)).unwrap();
    let mut text = String::new();
    file.reopen().unwrap().read_to_string(&mut text).unwrap();
    let text = crate::ansi::Text::parse(text.as_bytes(), Default::default()).text;
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|line| {
            // Strip only an independently validated timestamp prefix. Other text,
            // blank lines, and precision in the displayed source remain untouched.
            line.split_once(' ')
                .filter(|(prefix, _)| chrono::DateTime::parse_from_rfc3339(prefix).is_ok())
                .map_or(line, |(_, text)| text)
                .into()
        })
        .collect()
}
#[test]
fn all_eleven_owned_steps_match_independent_web_outputs_without_web_offsets() {
    let (whole, captures) = fixture();
    let steps: Vec<_> = captures
        .iter()
        .map(|c| Step {
            number: c.number,
            name: c.name.clone(),
            status: Status::Passed,
            started: c.started.clone(),
            completed: c.completed.clone(),
        })
        .collect();
    let cancel = AtomicBool::new(false);
    let file = super::super::ci_logs::decode(&whole[..], &cancel).unwrap();
    let reconstructed = Reconstruction::build(key(), file, &steps, &cancel).unwrap();
    assert_eq!(reconstructed.spans.len(), 11);
    let mut total = 0;
    for (position, capture) in captures.iter().enumerate() {
        let (file, _) = reconstructed
            .slice(
                OutputId::Step {
                    number: capture.number,
                    position,
                },
                &cancel,
            )
            .unwrap();
        let mut bytes = Vec::new();
        file.reopen().unwrap().read_to_end(&mut bytes).unwrap();
        let actual = text(&bytes);
        let expected = text(capture.body.as_bytes());
        assert_eq!(actual, expected, "step {}", capture.number);
        total += actual.len();
        if capture.number == 3 {
            assert_eq!(
                actual
                    .iter()
                    .filter(|l| l.starts_with("##[start-action "))
                    .count(),
                12
            );
        }
        if capture.number == 8 {
            assert_eq!(actual.len(), 12);
            assert_eq!(actual.iter().filter(|l| l.contains("PTY PASS:")).count(), 4);
            assert!(!actual.iter().any(|l| l.contains("grep")));
        }
    }
    assert_eq!(total, 1425);
}
fn step(number: u64, name: &str, second: u32) -> Step {
    Step {
        number,
        name: name.into(),
        status: Status::Passed,
        started: format!("2026-10-18T00:00:{second:02}Z"),
        completed: format!("2026-10-18T00:00:{second:02}Z"),
    }
}
fn envelope(second: u32, name: &str, output: &str) -> String {
    [
        "##[group]".to_string() + name,
        "shell: bash".into(),
        "##[endgroup]".into(),
        output.into(),
    ]
    .iter()
    .map(|s| format!("2026-10-18T00:00:{second:02}.100Z {s}\n"))
    .collect()
}
fn build(log: &str, steps: &[Step]) -> Reconstruction {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(log.as_bytes()).unwrap();
    Reconstruction::build(key(), file, steps, &AtomicBool::new(false)).unwrap()
}
#[test]
fn ambiguous_and_missing_headers_leave_later_independently_bracketed_steps_readable() {
    let mut log = envelope(0, "Run a", "a");
    log += &envelope(0, "Run a", "authored duplicate");
    log += &envelope(1, "Run b", "after prelude B");
    log += &envelope(2, "Run c", "C");
    log += "2026-10-18T00:00:03Z Cleaning up orphan processes\n";
    let steps = vec![
        step(1, "Run a", 0),
        step(4, "Run b", 1),
        step(8, "Run c", 2),
        step(19, "Complete job", 3),
    ];
    let index = build(&log, &steps);
    assert!(!index.spans.contains_key(&1));
    assert!(index.spans.contains_key(&4) && index.spans.contains_key(&8));
    let (file, _) = index
        .slice(
            OutputId::Step {
                number: 4,
                position: 1,
            },
            &AtomicBool::new(false),
        )
        .unwrap();
    let mut out = String::new();
    file.reopen().unwrap().read_to_string(&mut out).unwrap();
    assert!(out.contains("after prelude B") && !out.contains("Run c"));
    let missing = build(
        &log.replace(&envelope(0, "Run a", "a"), "")
            .replace(&envelope(0, "Run a", "authored duplicate"), ""),
        &steps,
    );
    assert!(!missing.spans.contains_key(&1));
    assert!(missing.spans.contains_key(&4));
}
#[test]
fn same_second_custom_skipped_and_post_steps_keep_actual_numbers_and_distinct_tokens() {
    let mut log = envelope(0, "Run first", "one");
    log += &envelope(0, "Run second", "two");
    log += "2026-10-18T00:00:01Z Post job cleanup.\n2026-10-18T00:00:01.1Z cleanup1\n";
    log += "2026-10-18T00:00:01.2Z Post job cleanup.\n2026-10-18T00:00:01.3Z cleanup2\n";
    log += "2026-10-18T00:00:02Z Cleaning up orphan processes\n";
    let mut steps = vec![
        step(1, "custom first", 0),
        step(2, "skipped", 0),
        step(4, "custom second", 0),
        step(18, "Post first", 1),
        step(19, "Post second", 1),
        step(20, "Complete job", 2),
    ];
    steps[1].status = Status::Skipped;
    let index = build(&log, &steps);
    assert_eq!(
        index.spans.keys().copied().collect::<Vec<_>>(),
        [1, 4, 18, 19, 20]
    );
    let output = OutputId::Step {
        number: 4,
        position: 2,
    };
    let (_, token) = index.slice(output, &AtomicBool::new(false)).unwrap();
    steps[2].name = "different explicit metadata".into();
    let (_, changed) = build(&log, &steps)
        .slice(output, &AtomicBool::new(false))
        .unwrap();
    assert_ne!(token, changed);
    assert!(index.slice(output, &AtomicBool::new(true)).is_err());
    assert!(!Log::parse(log.as_bytes()).lines.is_empty());
}
#[test]
fn fragments_unclosed_nested_actions_and_incomplete_tail_do_not_invent_boundaries() {
    let mut log = envelope(0, "Run first", "one");
    log += &format!("{}##[group]Run forged\n", "x".repeat(70000));
    log += &envelope(1, "Run second", "two");
    let steps = vec![
        step(1, "Run first", 0),
        step(4, "Run second", 1),
        step(19, "Complete job", 2),
    ];
    let index = build(&log, &steps);
    assert_eq!(index.spans.len(), 1);
    assert!(index.spans.contains_key(&1) && !index.spans.contains_key(&4));
    log.insert_str(0, "2026-10-18T00:00:00Z ##[start-action id=unclosed]\n");
    assert!(build(&log, &steps).spans.is_empty());
}
#[test]
fn missing_metadata_anchor_cannot_reset_order_and_reuse_another_steps_start() {
    let mut log = envelope(0, "Run x", "belongs to one step only");
    log += &envelope(2, "Run y", "later independent");
    log += "2026-10-18T00:00:03Z Cleaning up orphan processes\n";
    let mut steps = vec![
        step(1, "Run x", 0),
        step(2, "unmatched", 1),
        step(4, "Run x", 0),
        step(8, "Run y", 2),
        step(19, "Complete job", 3),
    ];
    // Do not let the separate overlapping-time guard satisfy this regression.
    steps[2].started.clear();
    let index = build(&log, &steps);
    assert!(!index.spans.contains_key(&1) && !index.spans.contains_key(&4));
    assert!(index.spans.contains_key(&8));
}
#[test]
fn custom_named_skipped_step_makes_intervening_execution_ambiguous() {
    let mut log = envelope(0, "Run a", "first");
    log += &envelope(1, "Run hidden", "must not be donated to first");
    log += &envelope(2, "Run c", "independent");
    log += "2026-10-18T00:00:03Z Cleaning up orphan processes\n";
    let mut steps = vec![
        step(1, "Run a", 0),
        step(2, "Optional verification", 1),
        step(4, "Run c", 2),
        step(19, "Complete job", 3),
    ];
    steps[0].completed = steps[1].completed.clone();
    steps[1].status = Status::Skipped;
    let index = build(&log, &steps);
    assert!(!index.spans.contains_key(&1));
    assert!(index.spans.contains_key(&4));
}
#[test]
fn alternate_groups_custom_phase_names_and_contradictory_extra_envelopes_are_qualified() {
    let mut log = envelope(0, "Run command", "normal stdout");
    log += "2026-10-18T00:00:00Z ::group::authored\n";
    log += &envelope(0, "Run fake nested command", "nested stdout");
    log += "2026-10-18T00:00:00Z ::endgroup::\n";
    log += &envelope(1, "Run last", "last stdout");
    log += "2026-10-18T00:00:02Z Cleaning up orphan processes\n";
    let steps = vec![
        step(1, "Post deployment checks", 0),
        step(4, "Run last", 1),
        step(19, "Complete job", 2),
    ];
    let index = build(&log, &steps);
    assert_eq!(index.spans.len(), 3);
    let start = log
        .find("2026-10-18T00:00:01Z")
        .unwrap_or_else(|| log.find("2026-10-18T00:00:01.100Z").unwrap());
    let mut conflicting = log.clone();
    conflicting.insert_str(start, &envelope(1, "Run unexpected", "unassigned output"));
    let index = build(&conflicting, &steps);
    assert!(!index.spans.contains_key(&1));
    assert!(index.spans.contains_key(&4));
}
#[test]
fn cancellation_is_checked_while_discarding_a_giant_physical_line() {
    struct CancelAt<'a> {
        data: std::io::Cursor<Vec<u8>>,
        seen: std::rc::Rc<std::cell::Cell<usize>>,
        cancel: &'a AtomicBool,
    }
    impl Read for CancelAt<'_> {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            let n = self.data.read(bytes)?;
            self.seen.set(self.seen.get() + n);
            if self.seen.get() >= 128 * 1024 {
                self.cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(n)
        }
    }
    let cancel = AtomicBool::new(false);
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let read = CancelAt {
        data: std::io::Cursor::new(vec![b'x'; 2 * 1024 * 1024]),
        seen: seen.clone(),
        cancel: &cancel,
    };
    assert!(starts_in(BufReader::new(read), &cancel).is_err());
    assert!(seen.get() < 256 * 1024);
}
