use super::*;
use unicode_width::UnicodeWidthStr;

const OWNERSHIP: &str = include_str!("../fixtures/ownership-table.md");
fn render(input: &str, width: usize) -> Vec<DocRow> {
    let theme = crate::theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-light")
        .unwrap();
    let mut rows = vec![];
    markdown(&mut rows, input, width, &theme);
    assert!(rows.iter().all(|r| r.anchor.is_none()
        && r.file.is_none()
        && r.band.is_none()
        && r.left.is_none()
        && r.right.is_none()));
    for row in &rows {
        for span in &row.rich.as_ref().unwrap().spans {
            assert!(!span.style.add_modifier.contains(Modifier::HIDDEN));
            assert!(!span.style.sub_modifier.contains(Modifier::HIDDEN));
            assert!(!span.content.chars().any(|c| c.is_control() && c != '\t'));
        }
    }
    rows
}
fn joined(rows: &[DocRow]) -> String {
    rows.iter()
        .map(|r| r.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn ownership_table_uses_wide_intact_rows_without_starving_metadata_columns() {
    for width in [20, 55, 88] {
        let rows = render(OWNERSHIP, width);
        let header = rows
            .iter()
            .find(|r| r.text.contains("Approval policy"))
            .unwrap();
        assert!(
            header.text.contains("Team")
                && header.text.contains("Stellar result")
                && header.text.contains("Explanation")
        );
        let first = rows
            .iter()
            .find(|r| r.text.contains("team-lotus-core-infra"))
            .unwrap();
        assert!(first.text.contains("Stellar owner") && first.text.contains("Withheld"));
        assert!(first.text.width() > 88);
        let table: Vec<_> = rows
            .iter()
            .filter(|r| r.text.starts_with(['┌', '│', '├', '└']))
            .collect();
        assert!(table.iter().all(|r| r.text.width() == 128));
        assert!(
            rows.iter()
                .filter(|r| !r.text.starts_with(['┌', '│', '├', '└']))
                .all(|r| r.text.width() <= width)
        );
        assert!(joined(&rows).contains("human approval."));
    }
}

#[test]
fn html_and_mixed_tables_reserve_readable_short_columns_and_keep_prose_narrow() {
    for input in [
        format!("<details><summary>Review details</summary>\n\n{OWNERSHIP}\n\n</details>"),
        "<p>Prose before the table remains narrow even though the table has a separate width budget.</p><table><tr><th>Team</th><th>Approval policy</th><th>Stellar result</th><th>Explanation</th></tr><tr><td>team-lotus-core-infra</td><td>Stellar owner</td><td>❌ Withheld</td><td>Approval risk exceeds the configured threshold. Author familiarity is low across changed paths. Reduce the pull request or obtain human approval before proceeding with this change.</td></tr></table>".into(),
    ] {
        let rows=render(&input,55);
        let header=rows.iter().find(|r|r.text.contains("Approval policy")).unwrap();
        assert!(header.text.contains("Stellar result")&&header.text.contains("Explanation"));
        let first=rows.iter().find(|r|r.text.contains("team-lotus-core-infra")).unwrap();
        assert!(first.text.contains("Stellar owner")&&first.text.contains("Withheld"));
        assert!(first.text.width()>88);
        assert!(rows.iter().filter(|r|r.text.contains("│")).all(|r|r.text.width()==first.text.width()));
        assert!(rows.iter().find(|r|r.text.starts_with("Prose before")).is_none_or(|r|r.text.width()<=55));
    }
}

#[test]
fn tables_keep_parser_semantics_alignment_prefixes_unicode_and_literal_code() {
    let input = "> | Left | Center | Right |\n> | :--- | :---: | ---: |\n> | [ref][target] | 👩‍💻 世界 | 7 |\n> | a\\|b | `code` | 12345 |\n\n[target]: https://example.com\n\n- List item\n\n  | A | B |\n  | - | - |\n  | one | two |\n\n```text\n┌literal-border-not-a-table-and-this-must-wrap-at-the-prose-measure\n```\n";
    let rows = render(input, 20);
    let text = joined(&rows);
    assert!(text.contains("ref") && text.contains("a|b") && text.contains("👩‍💻 世界"));
    let seven = rows
        .iter()
        .find(|r| r.text.contains('7') && r.text.contains('│'))
        .unwrap();
    let number = seven.text.rsplit('│').nth(1).unwrap();
    assert!(number.ends_with("7 "));
    assert!(number.starts_with("     "));
    assert!(
        rows.iter()
            .any(|r| r.text.contains("one") && r.text.contains("two") && r.text.starts_with("  "))
    );
    assert!(
        rows.iter()
            .filter(|r| r.text.contains("literal") || r.text.contains("prose-measure"))
            .all(|r| r.text.width() <= 20)
    );
}

#[test]
fn wide_many_column_tables_and_entities_retain_visible_content_without_control_bytes() {
    let header = (0..40)
        .map(|i| format!("H{i}"))
        .collect::<Vec<_>>()
        .join("|");
    let cells = (0..40)
        .map(|i| format!("界{i}"))
        .collect::<Vec<_>>()
        .join("|");
    let input = format!(
        "|{header}|\n|{}|\n|{cells}|",
        "---|".repeat(40).trim_end_matches('|')
    );
    let rows = render(&input, 20);
    assert!(joined(&rows).contains("界"));
    assert!(rows.iter().any(|r| r.text.width() > 128));
    let rows = render(
        "| H | Body |\n| - | - |\n| &#x1b;[2J | **bold** &amp; `code` |",
        20,
    );
    assert!(joined(&rows).contains("�[2J"));
    assert!(
        rows.iter()
            .flat_map(|r| &r.rich.as_ref().unwrap().spans)
            .any(|s| s.content.contains("bold") && s.style.add_modifier.contains(Modifier::BOLD))
    );
}
