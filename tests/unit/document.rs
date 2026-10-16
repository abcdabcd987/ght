use super::*;
fn build(
    pr: &PullRequest,
    selected: usize,
    prefs: &Preferences,
    width: usize,
    theme: &Theme,
) -> Vec<DocRow> {
    super::build(pr, selected, prefs, width, theme, &mut Syntax::default())
}
fn palette() -> Theme {
    crate::theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-dark-default")
        .unwrap()
}
#[test]
fn split_pairs_edits_but_never_invents_a_source_anchor_for_empty_cells() {
    let pr = crate::demo::pull_request();
    let p = Preferences {
        layout: DiffLayout::Split,
        ..Default::default()
    };
    let rows = build(&pr, 0, &p, 90, &palette());
    let replacement = rows
        .iter()
        .find(|r| r.left.as_ref().is_some_and(|c| c.kind == LineKind::Removed))
        .unwrap();
    assert_eq!(
        replacement
            .selected_anchor(p.layout, Side::Left)
            .unwrap()
            .line(),
        19
    );
    assert_eq!(
        replacement
            .selected_anchor(p.layout, Side::Right)
            .unwrap()
            .line(),
        19
    );
    let addition = rows
        .iter()
        .find(|r| r.left.is_none() && r.right.is_some())
        .unwrap();
    assert!(addition.selected_anchor(p.layout, Side::Left).is_none());
    let context = rows.iter().find(|r| r.kind == LineKind::Context).unwrap();
    let left = context.selected_anchor(p.layout, Side::Left).unwrap();
    ReviewRequest::checked(
        &pr,
        &pr.summary.head_sha,
        &pr.base_sha,
        "".into(),
        ReviewDecision::Comment,
        vec![(left.clone(), "context".into())],
    )
    .unwrap();
}
#[test]
fn rendered_markdown_has_tables_and_raw_preserves_delimiters() {
    let mut pr = crate::demo::pull_request();
    pr.summary.body =
        "# Heading\n\n**bold** and `code`\n\n| Case | Result |\n| --- | --- |\n| 世界 | passes |\n"
            .into();
    let p = Preferences::default();
    let rows = build(&pr, 0, &p, 48, &palette());
    assert!(
        rows.iter()
            .any(|r| r.text.contains('│') && r.text.contains("世界"))
    );
    assert!(!rows.iter().any(|r| r.text.contains("**bold**")));
    assert!(
        rows.iter()
            .filter_map(|r| r.rich.as_ref())
            .flat_map(|r| &r.spans)
            .any(|s| s.style.add_modifier.contains(Modifier::BOLD))
    );
    let raw = build(
        &pr,
        0,
        &Preferences {
            markdown: false,
            ..p
        },
        48,
        &palette(),
    );
    assert!(raw.iter().any(|r| r.text.contains("**bold**")));
}
#[test]
fn continuous_scope_contains_each_file_and_separate_source_coordinates() {
    let pr = crate::demo::pull_request();
    let rows = build(
        &pr,
        0,
        &Preferences {
            all_files: true,
            layout: DiffLayout::Split,
            ..Default::default()
        },
        90,
        &palette(),
    );
    for file in &pr.files {
        assert!(rows.iter().any(|r| {
            r.right
                .as_ref()
                .is_some_and(|c| c.anchor.path() == file.path)
        }));
    }
}
