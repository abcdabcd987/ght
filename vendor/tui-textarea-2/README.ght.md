# ght compatibility patch

This is the maintained `tui-textarea-2` crates.io release 0.13.2, upstream
revision `dfaa7cfca9bf6d49231af8abdfe091dabeee7184`. Its original MIT license is
retained as `LICENSE`. Original crate archive SHA-256:
`fdf2865f7f32ae9e779f6185986fd920fa6b00ac878e906927ec7e78d32316ed`.

Only `src/wrap.rs`, `src/screen_map.rs`, and `src/highlight.rs` differ from the
release's implementation. Their display-width calculations use complete Unicode
graphemes, while public data cursor positions remain scalar-character offsets.
This aligns wrapping, vertical navigation and tab expansion with painted glyphs;
upstream's scalar-width mapping placed the cursor within combining sequences and
counted a joined emoji's components as separate terminal glyphs.

All text storage, edits, undo/redo, selection, input, layout and viewport machinery
remain upstream, including its caret-cell reservation. No new editor core or
text-rewriting wrap layer is introduced. Regression coverage is in ght's
`tests/unit/editor_wrap.rs`; the release's own tests and examples are retained.
Remove this patch when an upstream release passes the grapheme/caret regressions.

In `tests/cursor.rs`, the two equal-scalar-column movement fixtures retain their
simple-script coverage. Their compound-emoji case is replaced with explicit
visual-boundary mappings and an inside-cluster snap case: equal terminal columns
are not equal scalar indices when a glyph contains modifiers or joiners.
