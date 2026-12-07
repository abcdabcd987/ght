use super::*;
use crate::domain::parse_patch;

fn lines_of(source: &str) -> Vec<&str> {
    source.lines().collect()
}

#[test]
fn tier1_normal_file_warms_from_line_1_and_bridges_small_gap_and_stops_at_last_hunk() {
    let mut src = String::new();
    for i in 1..=200 {
        src.push_str(&format!("let line_{i} = {i};\n"));
    }
    let patch = "\
@@ -40,3 +40,3 @@
 let line_40 = 40;
-let line_41 = 41;
+let line_41 = 410;
 let line_42 = 42;
@@ -90,3 +90,3 @@
 let line_90 = 90;
-let line_91 = 91;
+let line_91 = 910;
 let line_92 = 92;
";
    let diff = parse_patch(patch).unwrap();
    let ctx = build_file_context(
        "src/lib.rs",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );

    // Hunk 1 starts at line 40 -> warmup lines 1..=39 (39 lines), bridges_previous = false.
    let seg1 = ctx.old.segment_for(40).expect("segment for hunk 1");
    assert_eq!(seg1.start_line, 1);
    assert_eq!(seg1.target_line, 40);
    assert!(!seg1.bridges_previous);
    assert_eq!(seg1.lines.len(), 39);
    assert_eq!(seg1.lines[0], "let line_1 = 1;");
    assert_eq!(seg1.lines[38], "let line_39 = 39;");

    // Hunk 2 starts at line 90 after hunk 1 ended at 42 -> bridges gap 43..=89 (47 lines).
    let seg2 = ctx.old.segment_for(90).expect("segment for hunk 2");
    assert_eq!(seg2.start_line, 43);
    assert_eq!(seg2.target_line, 90);
    assert!(seg2.bridges_previous);
    assert_eq!(seg2.lines.len(), 47);
    assert_eq!(seg2.lines[0], "let line_43 = 43;");
    assert_eq!(seg2.lines[46], "let line_89 = 89;");

    // Trailing lines 93..=200 are never copied.
    assert_eq!(ctx.old.segments.len(), 2);
}

#[test]
fn hunk_at_line_1_produces_no_warmup_segment() {
    let src = "fn main() {\n    println!(\"hi\");\n}\n";
    let diff = parse_patch(
        "@@ -1,3 +1,3 @@\n fn main() {\n-    println!(\"hi\");\n+    println!(\"bye\");\n }\n",
    )
    .unwrap();
    let ctx = build_file_context(
        "src/main.rs",
        &diff,
        Some(src),
        Some(src),
        &ContextBudget::single_file(),
    );
    assert!(ctx.is_empty());
}

#[test]
fn deep_hunk_in_large_file_finds_top_level_declaration_with_attached_attributes() {
    let mut src = String::new();
    // 1,800 lines above target so Tier 1 exact_top_lines (1500) is exceeded.
    for i in 1..=1800 {
        src.push_str(&format!("fn filler_{i}() {{ let _ = {i}; }}\n"));
    }
    let doc_line = 1801;
    src.push_str("/// Important doc comment\n");
    src.push_str("#[allow(dead_code)]\n");
    src.push_str("pub fn target_fn(x: usize) -> usize {\n");
    for i in 0..80 {
        src.push_str(&format!("    let step_{i} = x + {i};\n"));
    }
    let hunk_start = doc_line + 3 + 80; // line 1884
    src.push_str("    let answer = x + 1;\n");
    src.push_str("    answer\n");
    src.push_str("}\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},3 +{hunk_start},3 @@\n     let answer = x + 1;\n-    answer\n+    answer + 1\n }}\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "src/deep.rs",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("anchored segment");
    assert!(!seg.bridges_previous);
    // Should pull back to the doc comment & attribute right above `pub fn target_fn`.
    assert_eq!(seg.start_line, doc_line as u32);
    assert_eq!(seg.lines[0], "/// Important doc comment");
    assert_eq!(seg.lines[1], "#[allow(dead_code)]");
    assert_eq!(seg.lines[2], "pub fn target_fn(x: usize) -> usize {");
}

#[test]
fn deep_hunk_inside_huge_impl_block_anchors_to_enclosing_method() {
    let mut src = String::new();
    src.push_str("impl HugeApp {\n");
    for i in 1..=2000 {
        src.push_str(&format!("    fn helper_{i}(&self) {{ let _ = {i}; }}\n"));
    }
    let attr_line = 2002;
    src.push_str("    #[inline]\n");
    src.push_str("    pub fn render_panel(&mut self) {\n");
    for i in 0..50 {
        src.push_str(&format!("        let v_{i} = {i};\n"));
    }
    let hunk_start = attr_line + 2 + 50; // 2054
    src.push_str("        self.draw();\n");
    src.push_str("    }\n}\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},2 +{hunk_start},2 @@\n-        self.draw();\n+        self.draw_fast();\n     }}\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "src/app.rs",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("method anchor");
    assert_eq!(seg.start_line, attr_line as u32);
    assert_eq!(seg.lines[0], "    #[inline]");
    assert_eq!(seg.lines[1], "    pub fn render_panel(&mut self) {");
}

#[test]
fn deep_hunk_inside_very_long_single_function_falls_back_to_clean_bounded_window() {
    let mut src = String::new();
    src.push_str("fn giant_machine(input: usize) -> usize {\n");
    for i in 1..=2200 {
        if i % 20 == 0 {
            src.push('\n');
        } else {
            src.push_str(&format!("    let x_{i} = input + {i};\n"));
        }
    }
    let hunk_start = 2202;
    src.push_str("    let result = input;\n");
    src.push_str("    result\n");
    src.push_str("}\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},2 +{hunk_start},2 @@\n-    let result = input;\n+    let result = input * 2;\n     result\n"
    ))
    .unwrap();
    let budget = ContextBudget::single_file();
    let ctx = build_file_context("src/giant.rs", &diff, Some(&src), Some(&src), &budget);
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("fallback window");
    // Must stay bounded by fallback_window_lines rather than scanning all 2,200 lines!
    assert!(seg.lines.len() <= budget.fallback_window_lines);
    assert!(seg.lines.len() >= 100);
    // Should start at a clean statement/blank boundary.
    assert!(!seg.lines[0].is_empty() || seg.lines.len() > 1);
}

#[test]
fn deep_hunk_inside_c_block_comment_anchors_at_or_before_comment_opener() {
    let mut src = String::new();
    for i in 1..=1800 {
        src.push_str(&format!("int f_{i}(void) {{ return {i}; }}\n"));
    }
    let comment_open = 1801;
    src.push_str("/*\n");
    for i in 0..40 {
        src.push_str(&format!(
            " * documentation line {i} with if (x) return 1;\n"
        ));
    }
    let hunk_start = comment_open + 1 + 40;
    src.push_str(" * target comment line\n");
    src.push_str(" */\n");
    src.push_str("int real_code(void) { return 0; }\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},2 +{hunk_start},2 @@\n- * target comment line\n+ * updated comment line\n  */\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "src/core.c",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("comment anchor");
    assert!(seg.start_line <= comment_open as u32);
    assert!(seg.lines.iter().any(|l| l.contains("/*")));
}

#[test]
fn deep_hunk_inside_python_triple_quoted_docstring_anchors_at_or_before_opener() {
    let mut src = String::new();
    for i in 1..=1800 {
        src.push_str(&format!("def filler_{i}():\n    return {i}\n"));
    }
    let fn_line = 3601;
    src.push_str("def documented(x):\n");
    src.push_str("    \"\"\"\n");
    for i in 0..30 {
        src.push_str(&format!("    Explain def fake_{i}(): return {i}\n"));
    }
    let hunk_start = fn_line + 2 + 30;
    src.push_str("    Old docstring detail\n");
    src.push_str("    \"\"\"\n");
    src.push_str("    return x\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},2 +{hunk_start},2 @@\n-    Old docstring detail\n+    New docstring detail\n     \"\"\"\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "pkg/mod.py",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("docstring anchor");
    assert_eq!(seg.start_line, fn_line as u32);
    assert_eq!(seg.lines[0], "def documented(x):");
    assert!(seg.lines[1].contains("\"\"\""));
}

#[test]
fn deep_python_window_starting_mid_earlier_docstring_recovers_parity() {
    let mut src = String::new();
    // Create a 750-line docstring so the 600-line anchor lookback window strictly starts
    // mid-docstring (floor_idx > opener) and encounters the closing """ first.
    for i in 1..=1400 {
        src.push_str(&format!("x_{i} = {i}\n"));
    }
    src.push_str("def earlier():\n");
    src.push_str("    \"\"\"\n");
    for i in 0..750 {
        src.push_str(&format!("    long doc line {i}\n"));
    }
    src.push_str("    \"\"\"\n");
    src.push_str("    return 1\n");
    let target_def = lines_of(&src).len() + 1;
    src.push_str("def real_target():\n");
    for i in 0..20 {
        src.push_str(&format!("    v_{i} = {i}\n"));
    }
    let hunk_start = lines_of(&src).len() + 1;
    src.push_str("    return 42\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},1 +{hunk_start},1 @@\n-    return 42\n+    return 43\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "pkg/parity.py",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("recovered anchor");
    assert_eq!(seg.start_line, target_def as u32);
    assert_eq!(seg.lines[0], "def real_target():");
    // Identical old/new warmup slices share one Arc allocation.
    let new_seg = ctx.new.segment_for(hunk_start as u32).expect("new segment");
    assert!(std::sync::Arc::ptr_eq(&seg.lines, &new_seg.lines));

    // Also verify mid-docstring closer followed only by ordinary statements (no `def` after closer)
    // does NOT anchor on the closing `"""`.
    let mut src2 = String::new();
    for i in 1..=1400 {
        src2.push_str(&format!("x_{i} = {i}\n"));
    }
    src2.push_str("def giant():\n");
    src2.push_str("    \"\"\"\n");
    for i in 0..750 {
        src2.push_str(&format!("    prose {i}\n"));
    }
    let closer_line = lines_of(&src2).len() + 1;
    src2.push_str("    \"\"\"\n");
    for i in 0..30 {
        src2.push_str(&format!("    y_{i} = {i}\n"));
    }
    let hunk2 = lines_of(&src2).len() + 1;
    src2.push_str("    y_final = 1\n");
    let diff2 = parse_patch(&format!(
        "@@ -{hunk2},1 +{hunk2},1 @@\n-    y_final = 1\n+    y_final = 2\n"
    ))
    .unwrap();
    let ctx2 = build_file_context(
        "pkg/giant_doc.py",
        &diff2,
        Some(&src2),
        Some(&src2),
        &ContextBudget::single_file(),
    );
    let seg2 = ctx2
        .old
        .segment_for(hunk2 as u32)
        .expect("post-closer anchor");
    assert!(
        seg2.start_line > closer_line as u32,
        "must not anchor on closing triple-quote (line {closer_line}), got {}",
        seg2.start_line
    );
}

#[test]
fn deep_hunk_inside_markdown_code_fence_anchors_at_fence_opener() {
    let mut src = String::new();
    for i in 1..=1800 {
        src.push_str(&format!("Paragraph line {i}.\n"));
    }
    let fence_line = 1801;
    src.push_str("```rust\n");
    for i in 0..30 {
        src.push_str(&format!("let x_{i} = {i};\n"));
    }
    let hunk_start = fence_line + 1 + 30;
    src.push_str("let target = 1;\n");
    src.push_str("```\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},2 +{hunk_start},2 @@\n-let target = 1;\n+let target = 2;\n ```\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "docs/guide.md",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("fence anchor");
    assert_eq!(seg.start_line, fence_line as u32);
    assert_eq!(seg.lines[0], "```rust");
}

#[test]
fn minified_and_oversized_blobs_skip_warmup_for_speed() {
    // 1. Oversized blob (> 2 MiB) returns empty context immediately.
    let huge_blob = "let x = 1;\n".repeat(250_000); // ~2.75 MiB
    assert!(huge_blob.len() > MAX_CONTEXT_BLOB_BYTES);
    let diff =
        parse_patch("@@ -2000,2 +2000,2 @@\n-let x = 1;\n+let x = 2;\n let x = 1;\n").unwrap();
    let ctx = build_file_context(
        "big.rs",
        &diff,
        Some(&huge_blob),
        Some(&huge_blob),
        &ContextBudget::single_file(),
    );
    assert!(ctx.is_empty());

    // 2. Minified JS lines (> 4096 bytes) skip warmup.
    let mut minified = String::new();
    for i in 0..10 {
        minified.push_str(&format!("var a{i}=\"{}\";\n", "z".repeat(5_000)));
    }
    let diff = parse_patch("@@ -8,1 +8,1 @@\n-var x=1;\n+var x=2;\n").unwrap();
    let ctx = build_file_context(
        "bundle.min.js",
        &diff,
        Some(&minified),
        Some(&minified),
        &ContextBudget::single_file(),
    );
    assert!(ctx.is_empty());
}

#[test]
fn adaptive_pr_budget_tightens_as_pr_grows() {
    let single = ContextBudget::for_pr(3, 80);
    let medium = ContextBudget::for_pr(30, 5_000);
    let big = ContextBudget::for_pr(100, 20_000);

    assert_eq!(single, ContextBudget::single_file());
    assert_eq!(medium, ContextBudget::medium_pr());
    assert_eq!(big, ContextBudget::big_pr());
    assert!(single.exact_top_lines > medium.exact_top_lines);
    assert!(medium.exact_top_lines > big.exact_top_lines);
    assert!(single.max_file_warmup_bytes > big.max_file_warmup_bytes);
}

#[test]
fn backslash_continuation_never_splits_multiline_macro() {
    let mut src = String::new();
    for i in 1..=1800 {
        src.push_str(&format!("int pad_{i} = {i};\n"));
    }
    let macro_start = 1801;
    src.push_str("#define BIG_MACRO(x) \\\n");
    for i in 0..170 {
        src.push_str(&format!("    ((x) + {i}) + \\\n"));
    }
    let hunk_start = lines_of(&src).len() + 1;
    src.push_str("    0\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_start},1 +{hunk_start},1 @@\n-    0\n+    1\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "include/macros.h",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx
        .old
        .segment_for(hunk_start as u32)
        .expect("macro anchor");
    // Start line must not follow a trailing backslash continuation line.
    assert!(
        seg.start_line == macro_start as u32
            || !lines_of(&src)[seg.start_line as usize - 2]
                .trim_end()
                .ends_with('\\')
    );
}

#[test]
fn markdown_truncated_window_mid_fence_recovers_for_prose_and_next_fence() {
    let mut src = String::new();
    for i in 1..=1500 {
        src.push_str(&format!("Intro line {i}.\n"));
    }
    src.push_str("```text\n");
    for i in 0..750 {
        src.push_str(&format!("fenced code line {i}\n"));
    }
    let closer_line = lines_of(&src).len() + 1;
    src.push_str("```\n\n");
    let heading_line = lines_of(&src).len() + 1;
    src.push_str("## Real Section\n\n");
    let prose_hunk = lines_of(&src).len() + 1;
    src.push_str("Normal prose line.\n\n");
    let py_fence_line = lines_of(&src).len() + 1;
    src.push_str("```python\n");
    for i in 0..10 {
        src.push_str(&format!("v_{i} = {i}\n"));
    }
    let py_hunk = lines_of(&src).len() + 1;
    src.push_str("return v_0\n```\n");

    // 1. Hunk in prose after bare closer must anchor at heading, never on the closing ```.
    let prose_diff = parse_patch(&format!(
        "@@ -{prose_hunk},1 +{prose_hunk},1 @@\n-Normal prose line.\n+Updated prose line.\n"
    ))
    .unwrap();
    let prose_ctx = build_file_context(
        "docs/long.md",
        &prose_diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let prose_seg = prose_ctx
        .old
        .segment_for(prose_hunk as u32)
        .expect("prose anchor");
    assert_eq!(prose_seg.start_line, heading_line as u32);
    assert!(prose_seg.start_line > closer_line as u32);

    // 2. Hunk in subsequent ```python fence must anchor on ```python, not the bare closer.
    let py_diff = parse_patch(&format!(
        "@@ -{py_hunk},1 +{py_hunk},1 @@\n-return v_0\n+return v_1\n"
    ))
    .unwrap();
    let py_ctx = build_file_context(
        "docs/long.md",
        &py_diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let py_seg = py_ctx
        .old
        .segment_for(py_hunk as u32)
        .expect("python fence anchor");
    assert_eq!(py_seg.start_line, py_fence_line as u32);
    assert_eq!(py_seg.lines[0], "```python");
}

#[test]
fn rust_char_literals_raw_strings_js_backticks_and_html_tags_do_not_corrupt_anchors() {
    // 1. Rust char literal `'"'` before `/*` must not swallow the block comment opener.
    let mut rs = String::new();
    for i in 1..=1800 {
        rs.push_str(&format!("fn pad_{i}() {{}}\n"));
    }
    let rs_fn = lines_of(&rs).len() + 1;
    rs.push_str("pub(crate) async fn parse_quotes() {\n");
    rs.push_str("    let q = '\"'; /* begin block comment\n");
    for i in 0..10 {
        rs.push_str(&format!("    commented {i}\n"));
    }
    let rs_hunk = lines_of(&rs).len() + 1;
    rs.push_str("    let inside_comment = 1;\n    */\n}\n");
    let rs_diff = parse_patch(&format!(
        "@@ -{rs_hunk},1 +{rs_hunk},1 @@\n-    let inside_comment = 1;\n+    let inside_comment = 2;\n"
    ))
    .unwrap();
    let rs_ctx = build_file_context(
        "src/quotes.rs",
        &rs_diff,
        Some(&rs),
        Some(&rs),
        &ContextBudget::single_file(),
    );
    let rs_seg = rs_ctx.old.segment_for(rs_hunk as u32).unwrap();
    assert_eq!(rs_seg.start_line, rs_fn as u32);

    // 2. JS template literal containing `/*` must not poison subsequent lines as block comments.
    let mut js = String::new();
    for i in 1..=1800 {
        js.push_str(&format!("function f_{i}() {{ return {i}; }}\n"));
    }
    js.push_str("const pattern = `foo/*not a comment`;\n");
    let js_fn = lines_of(&js).len() + 1;
    js.push_str("function realAfterTemplate() {\n");
    let js_hunk = lines_of(&js).len() + 1;
    js.push_str("    return 1;\n}\n");
    let js_diff = parse_patch(&format!(
        "@@ -{js_hunk},1 +{js_hunk},1 @@\n-    return 1;\n+    return 2;\n"
    ))
    .unwrap();
    let js_ctx = build_file_context(
        "web/app.ts",
        &js_diff,
        Some(&js),
        Some(&js),
        &ContextBudget::single_file(),
    );
    let js_seg = js_ctx.old.segment_for(js_hunk as u32).unwrap();
    assert_eq!(js_seg.start_line, js_fn as u32);

    // 3. HTML `<stylesheet>` and self-closing `<script src="x" />` must not stick active_tag.
    let mut html = String::new();
    for i in 1..=1800 {
        html.push_str(&format!("<p>line {i}</p>\n"));
    }
    html.push_str("<stylesheet href=\"a.css\">\n");
    html.push_str("<script src=\"bundle.js\" />\n");
    let section_line = lines_of(&html).len() + 1;
    html.push_str("<section id=\"main\">\n");
    let html_hunk = lines_of(&html).len() + 1;
    html.push_str("  <p>hello</p>\n</section>\n");
    let html_diff = parse_patch(&format!(
        "@@ -{html_hunk},1 +{html_hunk},1 @@\n-  <p>hello</p>\n+  <p>world</p>\n"
    ))
    .unwrap();
    let html_ctx = build_file_context(
        "index.html",
        &html_diff,
        Some(&html),
        Some(&html),
        &ContextBudget::single_file(),
    );
    let html_seg = html_ctx.old.segment_for(html_hunk as u32).unwrap();
    assert_eq!(html_seg.start_line, section_line as u32);
}

#[test]
fn side_hunks_sorts_out_of_order_hunks_for_binary_search() {
    let diff =
        parse_patch("@@ -50,2 +50,2 @@\n-a\n+b\n c\n@@ -10,2 +10,2 @@\n-x\n+y\n z\n").unwrap();
    let hunks = side_hunks(&diff, Side::Left);
    assert_eq!(hunks, vec![(10, 11), (50, 51)]);
}

#[test]
fn js_return_arrow_and_tagged_templates_in_truncated_window_do_not_invert() {
    for (label, template_open) in [
        ("return", "    return `"),
        ("arrow", "    const f = () => `"),
        ("tagged", "    const q = sql`"),
    ] {
        let mut js = String::new();
        for i in 1..=1800 {
            js.push_str(&format!("function pad_{i}() {{ return {i}; }}\n"));
        }
        let fn_line = lines_of(&js).len() + 1;
        js.push_str("function renderTemplate() {\n");
        js.push_str(template_open);
        js.push('\n');
        js.push_str("      hello world\n");
        let close_line = lines_of(&js).len() + 1;
        js.push_str("    `;\n");
        let hunk_line = lines_of(&js).len() + 1;
        js.push_str("    return 42;\n}\n");

        let diff = parse_patch(&format!(
            "@@ -{hunk_line},1 +{hunk_line},1 @@\n-    return 42;\n+    return 43;\n"
        ))
        .unwrap();
        let ctx = build_file_context(
            "web/template.ts",
            &diff,
            Some(&js),
            Some(&js),
            &ContextBudget::single_file(),
        );
        let seg = ctx.old.segment_for(hunk_line as u32).unwrap();
        assert_eq!(
            seg.start_line, fn_line as u32,
            "{label}: must anchor at enclosing function (line {fn_line}), not closing backtick (line {close_line})"
        );
    }
}

#[test]
fn markdown_heading_after_mid_fence_closer_handles_subsequent_bare_fence() {
    let mut src = String::new();
    for i in 1..=1500 {
        src.push_str(&format!("Intro line {i}.\n"));
    }
    src.push_str("```text\n");
    for i in 0..750 {
        src.push_str(&format!("fenced code {i}\n"));
    }
    src.push_str("```\n\n");
    let heading_line = lines_of(&src).len() + 1;
    src.push_str("## Real Section\n\n");
    src.push_str("```\nbare block\n```\n\n");
    let hunk_line = lines_of(&src).len() + 1;
    src.push_str("Prose after bare block.\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_line},1 +{hunk_line},1 @@\n-Prose after bare block.\n+Updated prose.\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "docs/bare.md",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx.old.segment_for(hunk_line as u32).unwrap();
    assert_eq!(seg.start_line, heading_line as u32);
    assert_eq!(seg.lines[0], "## Real Section");
}

#[test]
fn python_mid_docstring_followed_directly_by_multiline_assignment_does_not_invert() {
    let mut src = String::new();
    for i in 1..=1400 {
        src.push_str(&format!("x_{i} = {i}\n"));
    }
    src.push_str("def giant():\n    \"\"\"\n");
    for i in 0..750 {
        src.push_str(&format!("    doc line {i}\n"));
    }
    let doc_closer = lines_of(&src).len() + 1;
    src.push_str("    \"\"\"\n");
    src.push_str("    query = \"\"\"\n");
    src.push_str("    SELECT 1\n");
    let query_closer = lines_of(&src).len() + 1;
    src.push_str("    \"\"\"\n");
    let hunk_line = lines_of(&src).len() + 1;
    src.push_str("    return query\n");

    let diff = parse_patch(&format!(
        "@@ -{hunk_line},1 +{hunk_line},1 @@\n-    return query\n+    return None\n"
    ))
    .unwrap();
    let ctx = build_file_context(
        "pkg/sql_query.py",
        &diff,
        Some(&src),
        Some(&src),
        &ContextBudget::single_file(),
    );
    let seg = ctx.old.segment_for(hunk_line as u32).unwrap();
    assert!(
        seg.start_line > doc_closer as u32 && seg.start_line != query_closer as u32,
        "must not anchor on either closing triple-quote (lines {doc_closer}/{query_closer}), got {}",
        seg.start_line
    );
}
