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
fn clearing_generation_discards_queued_source_and_new_work_still_colors() {
    let mut syntax = Syntax::default();
    for i in 0..40 {
        syntax.file(
            &fixture(&format!("{i}.rs"), "@@ -0,0 +1 @@\n+let old = 1;\n"),
            &palette(),
        );
        syntax.clear();
        assert!(syntax.queue.lock().unwrap().is_empty());
    }
    let current = fixture("current.rs", "@@ -0,0 +1 @@\n+let current = 2;\n");
    assert_eq!(
        ready(&mut syntax, &current, &palette())[1]
            .right
            .as_ref()
            .unwrap()
            .to_string(),
        "let current = 2;"
    );
}
#[test]
fn every_named_syntax_palette_parses_without_a_generic_family_fallback() {
    for palette in theme::catalog() {
        let theme = reading_theme(&palette);
        assert!(theme.scopes.len() > 5, "{}", palette.id);
        assert!(theme.settings.foreground.is_some());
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
        assert!(theme::contrast([r, g, b], light.bg) >= 3.0);
    }
}

#[test]
fn github_light_preserves_its_named_palette_not_the_default_variant_or_gray_fallback() {
    let palette = theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-light")
        .unwrap();
    let theme = reading_theme(&palette);
    let highlighter = Highlighter::new(&theme);
    for (scope, expected) in [
        ("source", [36, 41, 46]),
        ("keyword.control", [215, 58, 73]),
        ("variable.parameter", [227, 98, 9]),
        ("constant.numeric", [0, 92, 197]),
        ("string.quoted", [3, 47, 98]),
        ("entity.name.function", [111, 66, 193]),
    ] {
        let color = highlighter
            .style_for_stack(&[Scope::new(scope).unwrap()])
            .foreground;
        assert_eq!([color.r, color.g, color.b], expected, "{scope}");
    }
}

#[test]
fn imported_translucent_tokens_are_composited_not_silently_made_opaque() {
    let palette = theme::catalog()
        .into_iter()
        .find(|t| t.id == "horizon")
        .unwrap();
    let theme = reading_theme(&palette);
    let color = Highlighter::new(&theme)
        .style_for_stack(&[Scope::new("comment").unwrap()])
        .foreground;
    // Pinned Horizon's #BBBBBB4D over ordinary #1C1E26, rounded to terminal RGB.
    assert_eq!([color.r, color.g, color.b], [76, 77, 83]);
}
