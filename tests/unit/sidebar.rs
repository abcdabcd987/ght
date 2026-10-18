use super::*;
#[test]
fn collapsed_tree_keeps_original_file_identity_and_flat_view_restores_all() {
    let pr = crate::demo::pull_request();
    let all = entries(&pr, true, &BTreeSet::new());
    assert_eq!(
        all.iter().filter_map(|e| e.file()).collect::<Vec<_>>(),
        vec![0, 1]
    );
    let collapsed = ["src".into()].into_iter().collect();
    let visible = entries(&pr, true, &collapsed);
    assert!(!visible.iter().any(|e| e.file() == Some(0)));
    assert!(visible.iter().any(|e| e.file() == Some(1)));
    assert_eq!(
        entries(&pr, false, &collapsed).len(),
        7 + pr.discussion.len()
    );
}
