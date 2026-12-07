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

#[test]
fn contextual_warmup_fixes_python_docstring_c_block_comment_and_markdown_fence() {
    let palette = palette();
    let theme = reading_theme(&palette);
    let hl = Highlighter::new(&theme);
    let comment_rgb = hl
        .style_for_stack(&[Scope::new("comment.block").unwrap()])
        .foreground;
    let docstring_rgb = hl
        .style_for_stack(&[Scope::new("string.quoted.docstring").unwrap()])
        .foreground;
    let keyword_rgb = hl
        .style_for_stack(&[Scope::new("keyword.control").unwrap()])
        .foreground;

    // 1. Python hunk inside a multiline triple-quoted docstring opened earlier in the file.
    let mut py_src = String::from("def compute(x):\n    \"\"\"\n");
    for i in 0..10 {
        py_src.push_str(&format!("    Doc line {i}.\n"));
    }
    py_src.push_str("    return if else old\n    \"\"\"\n    return x\n");
    let py_patch =
        "@@ -12,2 +12,2 @@\n     Doc line 9.\n-    return if else old\n+    return if else new\n";
    let py_file = fixture("mod.py", py_patch);
    let py_ctx = context::build_file_context(
        "mod.py",
        &py_file.lines,
        Some(&py_src),
        Some(&py_src.replace("old", "new")),
        &ContextBudget::single_file(),
    );

    // Without context, `return` is mis-highlighted as a keyword!
    let mut cold = Syntax::default();
    let cold_line = ready(&mut cold, &py_file, &palette)[2]
        .left
        .clone()
        .unwrap();
    assert!(
        cold_line.spans.iter().any(|s| s.content.contains("return")
            && s.style.fg == Some(rgb([keyword_rgb.r, keyword_rgb.g, keyword_rgb.b]))),
        "expected cold diff without context to mis-highlight return as keyword: {:?}",
        cold_line.spans
    );

    // With warmup context, the whole line is properly colored as docstring!
    let mut warm = Syntax::default();
    warm.set_contexts(HashMap::from([("mod.py".into(), py_ctx)]));
    let warm_line = ready(&mut warm, &py_file, &palette)[2]
        .left
        .clone()
        .unwrap();
    assert_eq!(warm_line.to_string(), "    return if else old");
    assert!(
        warm_line
            .spans
            .iter()
            .filter(|s| !s.content.trim().is_empty())
            .all(|s| s.style.fg == Some(rgb([docstring_rgb.r, docstring_rgb.g, docstring_rgb.b]))),
        "expected warm diff inside docstring to stay docstring-colored: {:?}",
        warm_line.spans
    );

    // 2. C hunk inside a multiline /* ... */ comment.
    let mut c_src = String::from("/*\n");
    for i in 0..10 {
        c_src.push_str(&format!(" * note {i}\n"));
    }
    c_src.push_str(" * if (x) return 1;\n */\nint f(void) { return 0; }\n");
    let c_patch = "@@ -11,2 +11,2 @@\n  * note 9\n- * if (x) return 1;\n+ * if (x) return 2;\n";
    let c_file = fixture("core.c", c_patch);
    let c_ctx = context::build_file_context(
        "core.c",
        &c_file.lines,
        Some(&c_src),
        Some(&c_src.replace("return 1", "return 2")),
        &ContextBudget::single_file(),
    );
    warm.clear();
    warm.set_contexts(HashMap::from([("core.c".into(), c_ctx)]));
    let c_line = ready(&mut warm, &c_file, &palette)[2].left.clone().unwrap();
    assert!(
        c_line
            .spans
            .iter()
            .filter(|s| !s.content.trim().is_empty())
            .all(|s| s.style.fg == Some(rgb([comment_rgb.r, comment_rgb.g, comment_rgb.b]))),
        "expected warm C hunk inside block comment to stay comment-colored: {:?}",
        c_line.spans
    );

    // 3. Markdown hunk inside a ```rust fenced code block.
    let mut md_src = String::from("# Guide\n\n```rust\n");
    for i in 0..10 {
        md_src.push_str(&format!("let v_{i} = {i};\n"));
    }
    md_src.push_str("if true { return; }\n```\n");
    let md_patch =
        "@@ -13,2 +13,2 @@\n let v_9 = 9;\n-if true { return; }\n+if false { return; }\n";
    let md_file = fixture("guide.md", md_patch);
    let md_ctx = context::build_file_context(
        "guide.md",
        &md_file.lines,
        Some(&md_src),
        Some(&md_src.replace("true", "false")),
        &ContextBudget::single_file(),
    );
    cold.clear();
    let cold_md = ready(&mut cold, &md_file, &palette)[2]
        .left
        .clone()
        .unwrap();
    warm.clear();
    warm.set_contexts(HashMap::from([("guide.md".into(), md_ctx)]));
    let warm_md = ready(&mut warm, &md_file, &palette)[2]
        .left
        .clone()
        .unwrap();
    assert_ne!(cold_md.spans, warm_md.spans);
    assert!(
        warm_md.spans.iter().any(|s| s.content.contains("if")
            && s.style.fg == Some(rgb([keyword_rgb.r, keyword_rgb.g, keyword_rgb.b]))),
        "expected warm Markdown rust fence to highlight Rust keyword: {:?}",
        warm_md.spans
    );
}

#[test]
fn provide_contexts_upgrades_without_blanking_and_theme_change_keeps_context() {
    let palette = palette();
    let mut src = String::from("/*\n");
    for i in 0..8 {
        src.push_str(&format!(" * line {i}\n"));
    }
    src.push_str(" * let value = 1;\n */\n");
    let patch = "@@ -9,2 +9,2 @@\n  * line 7\n- * let value = 1;\n+ * let value = 2;\n";
    let file = fixture("block.rs", patch);
    let mut pr = crate::demo::pull_request();
    pr.files = vec![file.clone()];

    // Phase 1: cold patch highlighting completes first.
    let mut syntax = Syntax::default();
    let cold_line = ready(&mut syntax, &file, &palette)[2].left.clone().unwrap();

    // Phase 2: provide_contexts upgrades in background WITHOUT clearing existing colors.
    let ctx = context::build_file_context(
        "block.rs",
        &file.lines,
        Some(&src),
        Some(&src.replace("1", "2")),
        &ContextBudget::single_file(),
    );
    syntax.provide_contexts(
        HashMap::from([("block.rs".into(), ctx)]),
        &pr,
        &palette,
        &["block.rs".into()],
    );
    // Existing colors must remain immediately readable (no blanking flicker)!
    assert_eq!(
        syntax.cached("block.rs").unwrap()[2]
            .left
            .as_ref()
            .unwrap()
            .spans,
        cold_line.spans
    );
    assert!(syntax.is_pending("block.rs"));

    let start = std::time::Instant::now();
    while syntax.has_pending() {
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
        syntax.poll();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let warm_line = syntax.cached("block.rs").unwrap()[2].left.clone().unwrap();
    assert_ne!(cold_line.spans, warm_line.spans);

    // Theme switch clears colors but preserves contexts so recoloring stays context-aware!
    let light = theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-light-default")
        .unwrap();
    let light_warm = ready(&mut syntax, &file, &light)[2].left.clone().unwrap();
    let light_theme = reading_theme(&light);
    let comment_rgb = Highlighter::new(&light_theme)
        .style_for_stack(&[Scope::new("comment.block").unwrap()])
        .foreground;
    assert!(
        light_warm
            .spans
            .iter()
            .filter(|s| !s.content.trim().is_empty())
            .all(|s| s.style.fg == Some(rgb([comment_rgb.r, comment_rgb.g, comment_rgb.b]))),
        "expected theme change to preserve warmup context: {:?}",
        light_warm.spans
    );
}

#[test]
fn prioritize_moves_visible_files_ahead_in_queue() {
    let mut syntax = Syntax::default();
    let palette = palette();
    // Hold the queue lock via a manual enqueue sequence after pausing worker drain?
    // Simply inspect queue order directly by enqueueing multiple work items while testing prioritize().
    let generation = syntax.generation.load(Ordering::Relaxed);
    {
        let mut queue = syntax.queue.lock().unwrap();
        for name in ["a.rs", "b.rs", "c.rs", "d.rs"] {
            syntax.next_seq += 1;
            let seq = syntax.next_seq;
            queue.push_back(Work {
                generation,
                work_seq: seq,
                with_context: false,
                file: fixture(name, "@@ -0,0 +1 @@\n+let x = 1;\n"),
                context: None,
                palette: palette.clone(),
            });
            syntax.pending.insert(name.into(), seq);
        }
    }
    syntax.prioritize(&["d.rs".into(), "b.rs".into()]);
    let order: Vec<String> = syntax
        .queue
        .lock()
        .unwrap()
        .iter()
        .map(|w| w.file.path.clone())
        .collect();
    assert_eq!(order, vec!["d.rs", "b.rs", "a.rs", "c.rs"]);
}

#[test]
fn single_overlong_line_falls_back_without_disabling_subsequent_lines() {
    let huge = format!("let huge = \"{}\";", "a".repeat(20_000));
    let patch = format!("@@ -0,0 +1,2 @@\n+{huge}\n+let normal = \"ok\";\n");
    let file = fixture("mixed.rs", &patch);
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &palette());
    // Line 1 (>16 KiB) stays single plain span.
    assert_eq!(lines[1].right.as_ref().unwrap().spans.len(), 1);
    // Line 2 (normal) is still syntax-highlighted with multiple spans!
    let normal = lines[2].right.as_ref().unwrap();
    assert_eq!(normal.to_string(), "let normal = \"ok\";");
    assert!(
        normal.spans.len() >= 3,
        "expected line after overlong line to stay highlighted: {:?}",
        normal.spans
    );
}

#[test]
fn stale_cold_result_cannot_overwrite_contextual_result() {
    let palette = palette();
    let file = fixture("race.rs", "@@ -10,1 +10,1 @@\n-let x = 1;\n+let x = 2;\n");
    let mut syntax = Syntax::default();
    syntax.file(&file, &palette);
    let cold_result = syntax
        .receive
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert!(!cold_result.with_context);

    // Apply a newer contextual result first.
    let generation = syntax.generation.load(Ordering::Relaxed);
    let mut warm_lines = vec![HighlightedLine::default(); file.lines.len()];
    warm_lines[1].left = Some(Arc::new(Line::from(Span::styled(
        "let x = 1;".to_string(),
        Style::default().fg(Color::Rgb(1, 2, 3)),
    ))));
    assert!(syntax.apply(ColoredFile {
        generation,
        work_seq: 99,
        with_context: true,
        path: "race.rs".into(),
        lines: warm_lines,
    }));

    // Late cold result must be rejected!
    assert!(!syntax.apply(cold_result));
    assert_eq!(
        syntax.cached("race.rs").unwrap()[1]
            .left
            .as_ref()
            .unwrap()
            .spans[0]
            .style
            .fg,
        Some(Color::Rgb(1, 2, 3))
    );
}

#[test]
fn overlong_line_at_second_hunk_does_not_leak_first_hunk_comment_state() {
    let palette = palette();
    let theme = reading_theme(&palette);
    let keyword_rgb = Highlighter::new(&theme)
        .style_for_stack(&[Scope::new("keyword.declaration").unwrap()])
        .foreground;
    let huge = format!("let huge = \"{}\";", "x".repeat(20_000));
    let patch = format!(
        "@@ -1,2 +1,2 @@\n /* open comment\n-still comment\n+still comment 2\n@@ -50,2 +50,2 @@\n {huge}\n-let normal = 1;\n+let normal = 2;\n"
    );
    let file = fixture("leak.rs", &patch);
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &palette);
    let normal_idx = file
        .lines
        .iter()
        .position(|l| l.text == "-let normal = 1;")
        .unwrap();
    let normal_line = lines[normal_idx].left.as_ref().unwrap();
    assert!(
        normal_line.spans.iter().any(|s| s.content.contains("let")
            && s.style.fg == Some(rgb([keyword_rgb.r, keyword_rgb.g, keyword_rgb.b]))),
        "expected line after overlong hunk start to highlight as code, not leaked comment: {:?}",
        normal_line.spans
    );
}

#[test]
fn provide_contexts_with_palette_change_requeues_previously_cached_files() {
    let dark = palette();
    let light = theme::catalog()
        .into_iter()
        .find(|t| t.id == "github-light-default")
        .unwrap();
    let file = fixture("switch.rs", "@@ -1,1 +1,1 @@\n-let a = 1;\n+let a = 2;\n");
    let mut pr = crate::demo::pull_request();
    pr.files = vec![file.clone()];

    let mut syntax = Syntax::default();
    let _ = ready(&mut syntax, &file, &dark);
    syntax.provide_contexts(HashMap::new(), &pr, &light, &["switch.rs".into()]);
    assert!(
        syntax.is_pending("switch.rs"),
        "expected palette mismatch during provide_contexts to requeue previously cached files"
    );
    let start = std::time::Instant::now();
    while syntax.has_pending() {
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
        syntax.poll();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let colored = syntax.cached("switch.rs").unwrap()[1]
        .left
        .as_ref()
        .unwrap();
    assert!(colored.spans.len() >= 2);
}

#[test]
fn truncated_python_mid_docstring_highlights_subsequent_code_as_keywords() {
    let palette = palette();
    let theme = reading_theme(&palette);
    let keyword_rgb = Highlighter::new(&theme)
        .style_for_stack(&[Scope::new("keyword.control").unwrap()])
        .foreground;

    let mut src = String::new();
    for i in 1..=1400 {
        src.push_str(&format!("x_{i} = {i}\n"));
    }
    src.push_str("def giant():\n    \"\"\"\n");
    for i in 0..750 {
        src.push_str(&format!("    long doc line {i}\n"));
    }
    src.push_str("    \"\"\"\n");
    for i in 0..20 {
        src.push_str(&format!("    v_{i} = {i}\n"));
    }
    let hunk_start = src.lines().count() + 1;
    src.push_str("    return 42\n");

    let patch = format!("@@ -{hunk_start},1 +{hunk_start},1 @@\n-    return 42\n+    return 43\n");
    let file = fixture("deep_doc.py", &patch);
    let ctx = context::build_file_context(
        "deep_doc.py",
        &file.lines,
        Some(&src),
        Some(&src.replace("return 42", "return 43")),
        &ContextBudget::single_file(),
    );

    let mut syntax = Syntax::default();
    syntax.set_contexts(HashMap::from([("deep_doc.py".into(), ctx)]));
    let lines = ready(&mut syntax, &file, &palette);
    let left = lines[1].left.as_ref().unwrap();
    assert!(
        left.spans.iter().any(|s| s.content.contains("return")
            && s.style.fg == Some(rgb([keyword_rgb.r, keyword_rgb.g, keyword_rgb.b]))),
        "expected code after mid-docstring closer to highlight return as keyword, not inverted docstring: {:?}",
        left.spans
    );
}

#[test]
fn context_line_without_old_line_skips_left_side_highlighting() {
    let palette = palette();
    let mut file = fixture("open_hit.rs", "@@ -1,1 +1,1 @@\n fn hello() {}\n");
    file.lines[1].old_line = None;
    let mut syntax = Syntax::default();
    let lines = ready(&mut syntax, &file, &palette);
    assert!(lines[1].left.is_none());
    let right = lines[1].right.as_ref().unwrap();
    assert!(right.spans.len() >= 2);
}

#[test]
fn install_contexts_for_pr_in_single_file_mode_queues_only_priority_files() {
    let palette = palette();
    let mut pr = crate::demo::pull_request();
    pr.files = vec![
        fixture("first.rs", "@@ -1,1 +1,1 @@\n-let a = 1;\n+let a = 2;\n"),
        fixture("second.rs", "@@ -1,1 +1,1 @@\n-let b = 1;\n+let b = 2;\n"),
    ];
    let mut syntax = Syntax::default();
    syntax.install_contexts_for_pr(HashMap::new(), &pr, &palette, &["first.rs".into()], false);
    assert!(syntax.is_pending("first.rs"));
    assert!(!syntax.is_pending("second.rs"));
}
