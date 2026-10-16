use super::*;
use crate::{domain::parse_patch, theme};
fn fixture(path: &str, patch: &str) -> ChangedFile {
    ChangedFile {
        path: path.into(),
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
