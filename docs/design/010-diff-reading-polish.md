# Diff reading polish

User feedback, October 16, 2026. Keegan implements; subagents review; direct
`master` push, no PR. Done means all four changes work through the native input
path, with source anchors and draft safety unchanged.

| Item | Implementation | Qualification |
|---|---|---|
| Syntax | Syntect + two-face grammars; old/new parser states separate, reset at hunk gaps; cached per loaded document/theme, not per frame | Rust/Python/TypeScript, strings/comments, independent sides, unknown/long-line fallback, actual colored renderer cells |
| Dividers | Full-width, non-commentable section/file separators | Description→diff and consecutive files in unified/split, including narrow/scrolling views |
| Navigation | Tab/Shift+Tab toggle files↔diff; `D` explicitly opens drafts; `J`/`K` jump files without focus detours | Real key→App→render tests; editor/preview mode isolation |
| Horizontal reading | Independent pane offsets; `h`/`l`, Alt+arrows, horizontal/Shift+wheel; fixed source gutters; visible overflow indicators and `0` reset | Long path/code suffixes genuinely become visible in narrow unified/split views; Unicode, source-coordinate preservation, mouse routing |

Use mature parsing/Unicode/terminal components, not a custom language tokenizer.
Syntax is presentation only: it never changes source text/coordinates or loads
repository configuration. The API supplies patches, not whole files, so syntax
context before each hunk is unknown. Keep that limit explicit. Unknown syntax,
parse failures and bounded highlighting fallbacks retain readable plain source.
Hunk's 65 UI palettes remain; syntax palettes use matching bundled families where
available and an appearance-compatible fallback, not claimed Shiki equivalence.

Tests remain in separate Rust files. Run format, Clippy, all-target tests, release,
PTY, measured redraw/cold projection, independent review, and visual inspection.

Review measurement found synchronous coloring took about 1.1s on a 359KB/5,000-line
Rust fixture, even with token-color memoization. Therefore one owned syntax worker
does parsing outside the event thread. Plain source is immediately usable; the
native loop applies completed file styles, retaining selected anchors and editors.
Snapshot/theme generations cancel obsolete work between lines and reject stale
results. Shutdown cancels, closes the queue and joins the worker. Regex work within
one line is not preemptible; source-size fallbacks remain explicit. The UI owns
completed-file caches; worker/parser state owns no drafts or publication effects.

## Qualification — October 16, 2026

- **71 tests pass:** 64 library/component, 3 CLI/assembly, 4 integration.
  Formatting, warnings-denied Clippy, locked release build and whitespace checks pass.
- Real Linux PTY covers two-pane Tab, J/K, Alt-arrow/h/l/reset, D→Tab→source,
  comment source binding, persistent view controls, Unicode multiline staging,
  demo no-publication, restart and cursor/raw/alternate-screen restoration.
- Independent workflow and safety reviews found no remaining blocker. Corrections
  included UTF-8-byte vs cell-width gutters, scrolled divider suffixes, graphemes
  crossing style boundaries, collapsed-tree file-jump selection, stale coloring,
  and style-independent source widths.
- Native Alacritty screenshots inspected in dark split and light unified modes:
  readable syntax, full-width dividers/selection, visible controls, no accidental
  clipping of the demo source or overlapping text.

Reproduce offline with `cargo run --release --example render_bench` and
`cargo run --release --example syntax_bench`. Cloud Linux, 120×36 Ratatui
TestBackend; no GitHub/network time included:

| Fixture / operation | Measurement |
|---|---:|
| Demo construction + immediate plain-source projection | 0.99 ms |
| Demo unified, 1,000 move+draw frames | p50 294.9 µs / p95 303.7 µs |
| Demo split, 1,000 move+draw frames | p50 318.5 µs / p95 333.2 µs |
| 5,000 Rust lines / 358,909 patch bytes, immediate receive | 10.35 ms |
| Same fixture, active coloring / fully colored move+draw means | 407.4 / 418.7 µs |
| Same fixture, completion projection / colors ready | 11.08 ms / 1.16 s |
| 10,000 Rust lines / 718,910 patch bytes, immediate receive | 24.35 ms |
| Same fixture, active coloring / fully colored move+draw means | 345.8 / 343.6 µs |
| Same fixture, completion projection / colors ready | 20.05 ms / 1.59 s |

These are fixture results, not hard latency bounds or million-line qualification.
The worker queue holds cloned file requests and is not memory-bounded; large-PR
projection/cache memory and adversarial-regex latency remain unqualified. No live
GitHub writes or matched Hunk/network speed comparison was performed in this delta.
