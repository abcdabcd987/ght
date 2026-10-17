use super::*;
use crate::{
    domain::{Side, parse_patch},
    theme,
};
fn fixture(path: &str, patch: &str) -> ChangedFile {
    ChangedFile {
        path: path.into(),
        previous_path: None,
        coverage: crate::domain::PatchCoverage::Complete,
        review_lines: None,
        status: "modified".into(),
        additions: 0,
        deletions: 0,
        patch: Some(patch.into()),
        lines: parse_patch(patch).unwrap(),
    }
}
fn palette() -> Theme {
    theme::catalog()
        .into_iter()
        .find(|p| p.id == "catppuccin-mocha")
        .unwrap()
}
fn ready<'a>(syntax: &'a mut Syntax, file: &ChangedFile, palette: &Theme) -> &'a [HighlightedLine] {
    syntax.file(file, palette);
    let start = std::time::Instant::now();
    while !syntax.pending.is_empty() {
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
        syntax.poll();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(syntax.error.is_none());
    syntax.file(file, palette)
}
#[test]
fn real_grammars_color_rust_python_typescript_and_preserve_unicode_text() {
    let mut syntax = Syntax::default();
    for (path, source) in [
        ("demo.rs", "let value = \"世界\"; // comment"),
        ("demo.py", "value = \"世界\" # comment"),
        (
            "demo.tsx",
            "const value = <span title=\"世界\">Hello</span>;",
        ),
    ] {
        let file = fixture(path, &format!("@@ -0,0 +1 @@\n+{source}\n"));
        let rich = ready(&mut syntax, &file, &palette())[1]
            .right
            .as_ref()
            .unwrap();
        assert_eq!(rich.to_string(), source);
        let mut colors: Vec<_> = rich
            .spans
            .iter()
            .map(|s| format!("{:?}", s.style.fg))
            .collect();
        colors.sort();
        colors.dedup();
        assert!(colors.len() >= 3, "{path}: {colors:?}");
    }
}
#[test]
fn sides_are_parsed_independently_and_hunk_gaps_reset_context() {
    let file = fixture(
        "source.rs",
        "@@ -1,2 +1,2 @@\n-/* old block\n+let value = 1;\n shared\n@@ -50 +50 @@\n let next = 2;\n",
    );
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &palette());
    assert_ne!(
        lines[3].left.as_ref().unwrap().spans,
        lines[3].right.as_ref().unwrap().spans
    );
    assert_eq!(
        lines[5].left.as_ref().unwrap().spans,
        lines[5].right.as_ref().unwrap().spans
    );
    assert!(lines[5].left.as_ref().unwrap().spans.len() > 1);
}
#[test]
fn fallback_and_cached_reprojection_do_not_change_source() {
    let mut syntax = Syntax::default();
    let file = fixture("unknown.no-such-syntax", "@@ -0,0 +1 @@\n+hello 世界\n");
    let first = ready(&mut syntax, &file, &palette())[1]
        .right
        .clone()
        .unwrap();
    assert_eq!(first.to_string(), "hello 世界");
    assert!(Arc::ptr_eq(
        &first,
        syntax.file(&file, &palette())[1].right.as_ref().unwrap()
    ));
    syntax.clear();
    let changed = fixture("unknown.no-such-syntax", "@@ -0,0 +1 @@\n+updated\n");
    assert_eq!(
        ready(&mut syntax, &changed, &palette())[1]
            .right
            .as_ref()
            .unwrap()
            .to_string(),
        "updated"
    );
    let huge = format!("let x = \"{}\";", "x".repeat(20_000));
    let long = fixture("long.rs", &format!("@@ -0,0 +1 @@\n+{huge}\n"));
    let rich = ready(&mut syntax, &long, &palette())[1]
        .right
        .as_ref()
        .unwrap();
    assert_eq!(rich.to_string(), huge);
    assert_eq!(rich.spans.len(), 1);
}
#[test]
fn token_colors_remain_readable_in_all_ui_palettes() {
    for palette in theme::catalog() {
        for color in [
            [110, 120, 130],
            [255, 100, 10],
            [0, 100, 200],
            [200, 200, 200],
        ] {
            let Color::Rgb(r, g, b) = readable_color(color, &palette) else {
                panic!()
            };
            for bg in [
                palette.bg,
                palette.added_bg,
                palette.removed_bg,
                palette.selection,
                palette.added_emphasis,
                palette.removed_emphasis,
            ] {
                assert!(
                    contrast([r, g, b], bg) >= 4.5,
                    "{} {:?} {:?}",
                    palette.id,
                    [r, g, b],
                    bg
                );
            }
        }
    }
}

#[test]
fn paired_intraline_emphasis_preserves_graphemes_and_leaves_context_unmarked() {
    let file = fixture(
        "source.py",
        "@@ -1,2 +1,2 @@\n-value = \"old 👨‍👩‍👧‍👦 é\"\n+value = \"new 👩‍👩‍👧‍👦 é\"\n context\n",
    );
    let palette = palette();
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &palette);
    for (i, side, color, source) in [
        (
            1,
            Side::Left,
            palette.removed_emphasis,
            "value = \"old 👨‍👩‍👧‍👦 é\"",
        ),
        (
            2,
            Side::Right,
            palette.added_emphasis,
            "value = \"new 👩‍👩‍👧‍👦 é\"",
        ),
    ] {
        let rich = if side == Side::Left {
            lines[i].left.as_ref().unwrap()
        } else {
            lines[i].right.as_ref().unwrap()
        };
        assert_eq!(rich.to_string(), source);
        let changed = rich
            .spans
            .iter()
            .filter(|s| s.style.bg == Some(rgb(color)))
            .map(|s| s.content.as_ref())
            .collect::<String>();
        assert!(changed.contains(if i == 1 { "old" } else { "new" }));
        assert!(changed.contains(if i == 1 {
            "👨‍👩‍👧‍👦"
        } else {
            "👩‍👩‍👧‍👦"
        }));
        assert!(!changed.contains("value"));
    }
    assert!(
        lines[3]
            .right
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .all(|s| s.style.bg.is_none())
    );
}
#[test]
fn python_roles_are_distinct_and_comments_and_docstrings_are_upright() {
    let file = fixture(
        "roles.py",
        "@@ -0,0 +1,5 @@\n+def calculate(limit=10):\n+    \"\"\"Compute the value.\"\"\"\n+    # ordinary comment\n+    return calculate(limit=20)\n+text = \"ordinary string\"\n",
    );
    let light = theme::catalog()
        .into_iter()
        .find(|p| p.id == "github-light-default")
        .unwrap();
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &light);
    for line in lines.iter().filter_map(|l| l.right.as_ref()) {
        for s in &line.spans {
            assert!(
                !s.style
                    .add_modifier
                    .intersects(Modifier::ITALIC | Modifier::BOLD)
            );
        }
    }
    let color = |i: usize, token: &str| {
        lines[i]
            .right
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .find(|s| s.content.contains(token))
            .unwrap()
            .style
            .fg
    };
    assert_ne!(color(1, "calculate"), color(1, "def"));
    assert_ne!(color(2, "Compute"), color(3, "ordinary comment"));
    assert_ne!(color(4, "limit"), color(4, "calculate"));
}
#[test]
fn intraline_budgets_fall_back_without_losing_readable_source() {
    let mut patch = format!(
        "@@ -1,151 +1,151 @@\n-{}OLD\n+{}NEW\n",
        "x".repeat(5000),
        "x".repeat(5000)
    );
    for _ in 0..150 {
        patch.push_str(&format!(
            "-{}OLD\n+{}NEW\n",
            "x".repeat(2000),
            "x".repeat(2000)
        ));
    }
    let file = fixture("plain.unknown", &patch);
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &palette());
    assert!(
        lines[1]
            .left
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .all(|s| s.style.bg.is_none())
    );
    assert!(
        lines[3]
            .left
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .any(|s| s.style.bg.is_some())
    );
    assert!(
        lines
            .last()
            .unwrap()
            .right
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .all(|s| s.style.bg.is_none())
    );
    for (raw, rich) in file.lines.iter().zip(lines).skip(1) {
        assert_eq!(
            rich.left
                .as_ref()
                .or(rich.right.as_ref())
                .unwrap()
                .to_string(),
            raw.text[1..]
        );
    }
}
#[test]
fn stale_worker_results_cannot_recolor_replacement_source_or_theme() {
    let mut syntax = Syntax::default();
    let old = fixture("same.rs", "@@ -0,0 +1 @@\n+let old = \"old\";\n");
    syntax.file(&old, &palette());
    let result = syntax
        .receive
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    syntax.clear();
    let new = fixture(
        "same.rs",
        "@@ -0,0 +1,2 @@\n+// replacement\n+let new = 2;\n",
    );
    let light = theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-light-default")
        .unwrap();
    syntax.file(&new, &light);
    assert!(!syntax.apply(result));
    let lines = ready(&mut syntax, &new, &light);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[2].right.as_ref().unwrap().to_string(), "let new = 2;");
}
#[test]
fn theme_change_alone_rejects_old_colors_for_the_same_source() {
    let mut syntax = Syntax::default();
    let file = fixture("same.rs", "@@ -0,0 +1 @@\n+let message = \"世界\";\n");
    syntax.file(&file, &palette());
    let old = syntax
        .receive
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let light = theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-light-default")
        .unwrap();
    syntax.file(&file, &light); // no explicit clear; palette owns invalidation
    assert!(!syntax.apply(old));
    let rich = ready(&mut syntax, &file, &light)[1].right.as_ref().unwrap();
    assert_eq!(rich.to_string(), "let message = \"世界\";");
    for span in &rich.spans {
        let Some(Color::Rgb(r, g, b)) = span.style.fg else {
            panic!()
        };
        assert!(contrast([r, g, b], light.bg) >= 4.5);
    }
}
