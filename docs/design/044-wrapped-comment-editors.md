# Soft-wrapped comment editors

Requirement: all comment textboxes should wrap, including inline review comments,
overall reviews and thread replies. PR conversation comments use the same editor.

## Behavior

All four owners construct their editor through `app::editor_text`, enabling
word wrapping with a glyph fallback for long URLs and unbroken tokens. Wrapping
is visual only. Saved bodies retain their original spaces, tabs and explicit
newlines, including trailing spaces and blank lines.

Up/Down navigate visual rows, while text storage and draft targets remain
logical. Resize and theme changes retain the same editor instance, preserving
its text, caret and undo history. Existing bounded editor heights remain; wrapped
content scrolls inside them. On compact terminals the overall-review composer
uses eight rows when available, leaving two text rows plus decisions/actions
without covering the footer.

Escape still saves locally. Staging, publication previews, confirmation gates,
thread targets and editor-owned shortcuts are unchanged. Mouse wheel remains
editor-owned; this change does not introduce click-to-place-caret behavior.

## Dependency boundary

The maintained `tui-textarea-2` fork supplies soft wrapping and cursor navigation.
Ratatui moves to 0.30 and Crossterm to 0.29 to share its native widget/event types,
avoiding another rendering bridge. OSC52 uses that same Crossterm dependency.

The pinned 0.13.2 release has a narrow local compatibility patch: complete Unicode
graphemes determine display widths and visual-to-logical cursor mapping instead
of summing scalar widths. The unpatched release failed the combining-character
vertical round-trip regression. The patch also aligns joined emoji and tab
painting with wrapping. Upstream layout reserves a caret cell, without synthetic
blank rows. Public logical cursor indices remain scalar-character
offsets, and all storage/edit/history/input machinery remains upstream.

Vendored release identity, original archive checksum, retained MIT license and
the three changed implementation files are documented in
`vendor/tui-textarea-2/README.ght.md`. Remove the patch when an upstream release
passes these composed regressions; this is not a claim that every possible
Unicode editing sequence has been qualified.

## Verification contract

`tests/unit/editor_wrap.rs` exercises all four real App composers at 55×12,
80×24 and 150×30: visible soft wrapping, logical-row cursor movement, exact
saved bodies, resize and restart, undo/redo and explicit hard newlines. Separate
actual-buffer checks cover words, long tokens, tabs, CJK, combining marks,
joined emoji, exact-width line ends and painted caret coordinates.

## Qualification

Formatting and locked all-target Clippy passed. All 438 application tests passed
(two existing latency tests ignored), as did 212 vendored editor tests with
default features. The optimized build and general PTY suite passed.

Independent fresh-release PTY acceptance passed for all four owners at 55×12
and 80×24. It checked visual-row navigation, exact saved text including hard
breaks and Unicode, undo/redo across resize, wheel ownership, Escape/reopen,
independent drafts, unchanged reply root, no publication and termios restoration.
Its first attempt used the wrong Home shortcut in the harness; the corrected
harness uses Home then Alt+< and passed without an application change.

Native Alacritty screenshots demonstrate wrapped inline and overall-review
paragraphs. Their persisted JSON matched the typed text exactly and submission
remained Idle. Release SHA-256:
`3364c19b3a989ef4d6fc9c1d6f46fa8666e4ec936eb42fe2ce26d4a415f64cca`.

Commands for reproduction:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
CARGO_INCREMENTAL=0 cargo test --locked --all-targets -j 2
cargo test --locked --manifest-path vendor/tui-textarea-2/Cargo.toml --lib --tests
cargo build --release --locked -j 2
python3 tests/pty_smoke.py target/release/ght
```

The first all-target link attempt exhausted the sandbox disk; deleting generated
incremental caches and limiting build concurrency resolved it. No source or draft
files were removed. This was a build-environment failure, not a test failure.
