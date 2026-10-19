use super::*;

#[test]
fn snapshot_roundtrip_preserves_styles_and_reading_boundaries() {
    let output = OutputId::Step {
        number: 5,
        position: 4,
    };
    let page = OutputPage {
        output,
        token: [7; 32],
        log: Log::parse(b"\x1b[32mgreen\x1b[0m\n"),
        start: 0,
        next: None,
        total: 20,
        source: OutputSource::Reconstructed,
    };
    let mut original = OutputBuffer::new(page.clone());
    let snapshot = original.snapshot();
    let used: Arc<AtomicU64> = Arc::default();
    let file = spill(&snapshot, used.clone(), Arc::new(AtomicBool::new(false))).unwrap();
    let mut input = file.file.try_clone().unwrap();
    input.seek(SeekFrom::Start(0)).unwrap();
    let restored: Snapshot = serde_json::from_reader(BufReader::new(input)).unwrap();
    let restored = restored.restore().unwrap();
    assert_eq!(restored.first(), &page);
    assert_eq!(restored.composed, Log::compose(std::iter::once(&page)));
    assert!(used.load(Ordering::Relaxed) > 0);
    drop(file);
    assert_eq!(used.load(Ordering::Relaxed), 0);
}

#[test]
fn malformed_private_snapshots_fail_locally_instead_of_becoming_renderable_controls() {
    let output = OutputId::Step {
        number: 1,
        position: 0,
    };
    let original = || {
        OutputBuffer::new(OutputPage {
            output,
            token: [1; 32],
            start: 0,
            next: None,
            total: 9,
            source: "test".into(),
            log: Log::parse("\x1b[32mé green\n".as_bytes()),
        })
    };
    for mutation in 0..4 {
        let mut data = serde_json::to_value(original().snapshot()).unwrap();
        let log = &mut data["pages"][0]["log"];
        match mutation {
            0 => log["styles"] = serde_json::json!([]),
            1 => log["elapsed"] = serde_json::json!([]),
            2 => {
                log["styles"][0] = serde_json::json!([crate::ansi::Run {
                    start: 1,
                    end: 3,
                    style: crate::ansi::Style::default(),
                }])
            }
            _ => log["lines"][0] = serde_json::json!("\x1b[2J"),
        }
        let snapshot: Snapshot = serde_json::from_value(data).unwrap();
        assert!(snapshot.restore().is_err(), "mutation {mutation}");
    }
}

fn sample(number: u64) -> OutputBuffer {
    OutputBuffer::new(OutputPage {
        output: OutputId::Step {
            number,
            position: number as usize - 1,
        },
        token: [1; 32],
        start: 0,
        next: None,
        total: 500,
        source: "local".into(),
        log: Log::parse(format!("step {number} {}\n", "x".repeat(400)).as_bytes()),
    })
}
fn settle(state: &mut State) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(v) = &mut state.view {
            v.geometry_revision = state.revision;
        }
        state.maintain_reading_cache();
        assert!(
            state.reading_working_bytes() <= state.residency.working_limit,
            "resident + task/scratch + network reservation exceeded admission limit"
        );
        if state.residency.active.is_none() {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
}

#[test]
fn pressure_keeps_all_folds_then_restores_offline_without_idle_churn() {
    let mut state = State::default();
    let mut view = View::default();
    for n in 1..=11 {
        let buffer = sample(n);
        let o = buffer.first().output;
        view.output_pages.insert(o, buffer);
        view.groups.insert(o.group(), true);
        view.output_ranges
            .insert(o, (100 + n as usize * 10, 109 + n as usize * 10));
    }
    view.selected_group = Some(GroupId::Step(11));
    view.scroll.height = 10;
    state.residency.budget = sample(1).resident_bytes() * 3;
    state.view = Some(view);
    settle(&mut state);
    let v = state.view.as_ref().unwrap();
    assert!(v.output_pages.len() <= 3);
    assert_eq!(v.output_pages.len() + v.output_cold.len(), 11);
    assert!(v.groups.values().all(|v| *v));
    let cold = *v.output_cold.keys().next().unwrap();
    let resident = v.output_pages.keys().copied().collect::<Vec<_>>();
    for _ in 0..25 {
        state.maintain_reading_cache();
    }
    assert_eq!(
        state
            .view
            .as_ref()
            .unwrap()
            .output_pages
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        resident
    );
    let v = state.view.as_mut().unwrap();
    v.selected_group = Some(cold.group());
    v.cache_demand = Some(cold);
    v.reading_epoch += 1;
    v.groups.insert(cold.line(0), false);
    settle(&mut state);
    let v = state.view.as_ref().unwrap();
    assert_eq!(
        v.output_pages[&cold].composed,
        sample(match cold {
            OutputId::Step { number, .. } => number,
            _ => unreachable!(),
        })
        .composed
    );
    assert_eq!(v.groups.get(&cold.line(0)), Some(&false));
    assert!(v.groups.get(&cold.group()).copied().unwrap());
    assert!(v.output_errors.is_empty());
}

fn pinned_pages() -> OutputBuffer {
    let output = OutputId::Step {
        number: 1,
        position: 0,
    };
    let page = |i: u64| OutputPage {
        output,
        token: [8; 32],
        start: i * 32,
        next: (i < 4).then_some((i + 1) * 32),
        total: 160,
        source: "pinned".into(),
        log: Log::parse(format!("page {i}\n").as_bytes()),
    };
    let mut buffer = OutputBuffer::new(page(0));
    for i in 1..5 {
        assert!(buffer.receive(page(i)));
        assert!(buffer.promote(false, &BTreeSet::from([output.line(0)]), false));
    }
    assert_eq!(buffer.pages.len(), 5);
    buffer
}

#[test]
fn more_than_three_pinned_pages_roundtrip_and_survive_real_spill_failure() {
    let mut buffer = pinned_pages();
    let expected = buffer.composed.clone();
    let snapshot = buffer.snapshot();
    let file = spill(&snapshot, Arc::default(), Arc::new(AtomicBool::new(false))).unwrap();
    let mut input = file.file.try_clone().unwrap();
    input.seek(SeekFrom::Start(0)).unwrap();
    let snapshot: Snapshot = serde_json::from_reader(input).unwrap();
    let restored = snapshot.restore().unwrap();
    assert_eq!(restored.pages.len(), 5);
    assert_eq!(restored.composed, expected);

    let output = restored.first().output;
    let mut state = State {
        view: Some(View::default()),
        ..State::default()
    };
    state
        .view
        .as_mut()
        .unwrap()
        .output_pages
        .insert(output, restored);
    state
        .view
        .as_mut()
        .unwrap()
        .groups
        .insert(output.group(), true);
    state.residency.budget = 0;
    state.residency.used.store(DISK_BYTES, Ordering::Relaxed);
    settle(&mut state);
    assert!(state.residency.blocked);
    assert_eq!(
        state.view.as_ref().unwrap().output_pages[&output].composed,
        expected
    );
    assert_eq!(
        state.view.as_ref().unwrap().output_pages[&output]
            .pages
            .len(),
        5
    );
    state.residency.used.store(0, Ordering::Relaxed);
    assert!(state.retry_reading_cache());
    settle(&mut state);
    assert!(!state.residency.blocked);
    assert!(
        state.view.as_ref().unwrap().output_cold[&output]
            .file
            .is_some()
    );
    assert_eq!(
        state.view.as_ref().unwrap().groups.get(&output.group()),
        Some(&true)
    );
}

#[test]
fn failed_spill_allows_fitting_restores_but_bounds_repeated_demand_until_explicit_retry() {
    let mut state = State::default();
    let mut view = View::default();
    let cost = sample(1).resident_bytes();
    for n in 1..=11 {
        let b = sample(n);
        let o = b.first().output;
        view.output_pages.insert(o, b);
        view.groups.insert(o.group(), true);
    }
    state.view = Some(view);
    state.residency.budget = 3 * cost;
    settle(&mut state);
    state.residency.working_limit = 6 * cost + 1024;
    let cold = state
        .view
        .as_ref()
        .unwrap()
        .output_cold
        .keys()
        .copied()
        .take(3)
        .collect::<Vec<_>>();
    state.residency.blocked = true; // State produced by the real failure test above.
    for (i, output) in cold.iter().copied().enumerate() {
        let view = state.view.as_mut().unwrap();
        view.reading_input();
        view.cache_demand = Some(output);
        view.selected_group = Some(output.group());
        settle(&mut state);
        assert!(state.resident_reading_bytes() <= state.residency.working_limit);
        if i < 2 {
            assert!(
                state
                    .view
                    .as_ref()
                    .unwrap()
                    .output_pages
                    .contains_key(&output)
            );
        } else {
            assert!(
                state.view.as_ref().unwrap().output_cold[&output]
                    .file
                    .is_some()
            );
            for _ in 0..25 {
                state.maintain_reading_cache();
            }
            assert!(state.residency.active.is_none());
            assert!(state.retry_reading_cache());
            settle(&mut state);
            assert!(
                state
                    .view
                    .as_ref()
                    .unwrap()
                    .output_pages
                    .contains_key(&output)
            );
        }
    }
    assert!(
        state
            .view
            .as_ref()
            .unwrap()
            .groups
            .values()
            .all(|open| *open)
    );
}

#[test]
fn stale_queued_bookmark_is_revoked_before_new_geometry_is_available() {
    let mut state = State::default();
    let mut view = View::default();
    let b = sample(1);
    let output = b.first().output;
    view.output_pages.insert(output, b);
    view.groups.insert(output.group(), true);
    state.view = Some(view);
    state.residency.budget = 0;
    settle(&mut state);
    let view = state.view.as_mut().unwrap();
    let id = view.output_cold[&output].id;
    state.residency.interest = Some((view.job, view.reading_epoch));
    state.residency.demand = Some((id, Some((output.line(0), 0))));
    view.reading_input();
    state.revision += 1; // A fold/reflow invalidates the old viewport geometry.
    state.maintain_reading_cache();
    assert!(state.residency.demand.is_none());
    assert!(state.residency.active.is_none());
    assert!(state.view.as_ref().unwrap().restore_anchor.is_none());
}

#[test]
fn failed_local_snapshot_retry_requires_active_content_ownership() {
    let mut state = State::default();
    let mut view = View::default();
    let b = sample(1);
    let output = b.first().output;
    view.output_pages.insert(output, b);
    view.groups.insert(output.group(), true);
    state.view = Some(view);
    state.residency.budget = 0;
    settle(&mut state);
    let view = state.view.as_mut().unwrap();
    view.output_cold.get_mut(&output).unwrap().error = Some("test unreadable snapshot".into());
    view.selected_group = Some(output.group());
    view.tree_focus = true;
    assert!(!state.reading_cache_retry_available());
    assert!(!state.retry_reading_cache());
    assert!(
        state.view.as_ref().unwrap().output_cold[&output]
            .file
            .is_some()
    );
    assert!(state.view.as_ref().unwrap().output_failed.is_empty());
    state.view.as_mut().unwrap().tree_focus = false;
    assert!(state.reading_cache_retry_available());
    assert!(!state.retry_reading_cache()); // Existing exact-output retry continues.
    assert!(
        !state
            .view
            .as_ref()
            .unwrap()
            .output_cold
            .contains_key(&output)
    );
    assert_eq!(
        state.view.as_ref().unwrap().retry_output(),
        Some((output, 0))
    );
}

#[test]
fn pending_network_payload_reservation_blocks_competing_local_admission() {
    let mut state = State::default();
    let mut view = View::default();
    let cost = sample(1).resident_bytes();
    for n in 1..=5 {
        let b = sample(n);
        let o = b.first().output;
        view.groups.insert(o.group(), true);
        view.output_pages.insert(o, b);
    }
    state.view = Some(view);
    state.residency.budget = 3 * cost;
    settle(&mut state);
    let output = *state
        .view
        .as_ref()
        .unwrap()
        .output_cold
        .keys()
        .next()
        .unwrap();
    let view = state.view.as_mut().unwrap();
    view.reading_input();
    view.cache_demand = Some(output);
    view.selected_group = Some(output.group());
    state.residency.working_limit = OUTPUT_RESERVATION + cost * 3 + cost / 2;
    state.pending = Some(Request {
        context: Context {
            origin: Origin::Actions { run: 1 },
            head: "test".into(),
            generation: 1,
        },
        serial: 1,
        read: Read::Output(OutputRequest {
            job: JobKey {
                run: RunKey { id: 1, attempt: 1 },
                id: 1,
            },
            output: OutputId::Step {
                number: 99,
                position: 98,
            },
            start: 0,
            expected: None,
            end: None,
            refresh: false,
        }),
    });
    settle(&mut state);
    assert!(state.residency.active.is_none());
    assert!(
        state
            .view
            .as_ref()
            .unwrap()
            .output_cold
            .contains_key(&output)
    );
    assert!(state.residency.demand.is_some());
    state.pending = None; // Terminal network reply releases its reservation.
    settle(&mut state);
    assert!(
        state
            .view
            .as_ref()
            .unwrap()
            .output_pages
            .contains_key(&output)
    );
}
