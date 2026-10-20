use super::*;
fn page(n: u64, text: &str, last: bool) -> OutputPage {
    OutputPage {
        output: OutputId::Job,
        token: [1; 32],
        start: n * 1000,
        next: (!last).then_some((n + 1) * 1000),
        total: 5000,
        source: "fixture".into(),
        log: Log::parse(text.as_bytes()),
    }
}
#[test]
fn bounded_neighborhood_keeps_visible_short_segments_instead_of_evicting_the_reader() {
    let mut b = OutputBuffer::new(page(0, "first\n", false));
    for n in 1..3 {
        assert!(b.receive(page(n, &format!("line{n}\n"), false)));
        assert!(b.promote(false, &BTreeSet::new(), false));
    }
    assert!(b.receive(page(3, "next\n", false)));
    assert!(b.promote(false, &BTreeSet::from([GroupId::Line(0)]), false));
    assert_eq!(b.first().start, 0);
    assert_eq!(b.pages.len(), 4);
    assert_eq!(b.composed.0.lines, ["first", "line1", "line2", "next"]);
}
#[test]
fn five_segment_action_retains_exact_ancestor_fold_and_backscroll_context() {
    let pages = [
        page(0, "##[start-action display=Outer;id=A]\nfirst\n", false),
        page(1, "middle one\n", false),
        page(2, "middle two\n", false),
        page(3, "middle three\n", false),
        page(4, "##[end-action id=A]\ntail\n", true),
    ];
    let mut b = OutputBuffer::new(pages[0].clone());
    let folds = BTreeMap::from([(GroupId::Line(0), false)]);
    for p in &pages[1..] {
        assert!(b.receive(p.clone()));
        assert!(b.promote(false, &BTreeSet::new(), false));
        let (log, ids) = &b.composed;
        let group = log
            .groups
            .iter()
            .find(|g| g.id == GroupId::Line(0))
            .unwrap();
        assert_eq!(ids[group.start], 0);
        let shown = log
            .visible(&folds, true)
            .iter()
            .map(|&i| log.display_line(i))
            .collect::<Vec<_>>();
        assert!(!shown.iter().any(|s| s.starts_with("middle")));
    }
    assert_eq!(b.first().start, 2000);
    assert!(
        !b.adjacent_lines(0, 2000),
        "carried ancestor must not bridge evicted body"
    );
    assert!(
        b.adjacent_lines(2000, 3000),
        "byte-page continuity is not raw ID + 1"
    );
    assert!(b.composed.0.groups[0].complete);
    assert!(
        !b.composed.0.visible(&folds, true).iter().any(|&i| b
            .composed
            .0
            .display_line(i)
            .contains("Unmatched"))
    );
    for p in pages[..2].iter().rev() {
        assert!(b.receive(p.clone()));
        assert!(b.promote(true, &BTreeSet::new(), false));
        assert_eq!(b.composed.0.groups[0].id, GroupId::Line(0));
        assert_eq!(b.composed.1.iter().filter(|&&id| id == 0).count(), 1);
    }
}
#[test]
fn prior_short_segment_cannot_overlap_a_growing_decoded_spool() {
    let mut b = OutputBuffer::new(page(0, "a\n", false));
    for n in 1..4 {
        assert!(b.receive(page(n, "b\n", false)));
        assert!(b.promote(false, &BTreeSet::new(), false));
    }
    assert_eq!(b.previous(), Some(0));
    assert_eq!(b.end_for(0), Some(1000));
    let mut overlap = page(0, "a\nextra\n", false);
    overlap.next = Some(1500);
    assert!(!b.receive(overlap));
    assert!(b.receive(page(0, "a\n", false)));
    assert!(b.promote(true, &BTreeSet::new(), false));
    assert_eq!(b.pages[0].next, Some(b.pages[1].start));
}
#[test]
fn ambiguous_action_ids_and_physical_line_continuations_remain_literal() {
    let text = "##[start-action display=Outer;id=A]\n##[start-action display=Duplicate;id=A]\ninner\n##[end-action id=A]\nouter\n##[end-action id=A]\n";
    let log = Log::parse(text.as_bytes());
    assert!(log.groups.is_empty() && log.group_ends.is_empty());
    assert_eq!(log.visible(&BTreeMap::new(), false).len(), 6);
    let continuation = Log::parse_fragment(
        b"##[start-action display=Not a marker;id=X]\nplain\n",
        None,
        true,
    );
    assert!(continuation.groups.is_empty());
    assert_eq!(
        continuation.display_line(0),
        "##[start-action display=Not a marker;id=X]"
    );
}
