# Local review markers in the main diff

Status: qualified, October 17, 2026.

The main diff's file headers mirror the sidebar's manual local review state:
`○` unreviewed, `✓` reviewed, and `?` unavailable. This does not represent a
published GitHub review or the separate whole-head checkpoint.

## Boundary

The main reading-pane call supplies a typed optional `FileReview` presentation
value, resolved from the exact raw path and current App progress state. Generic
row painting and alternate local Git views do not inherit that value.

The glyph replaces the existing two-cell divider prefix and stays pinned to
the left of the header. Filename scrolling and right-aligned change counts keep
their existing width budget. Folded file headers retain the same cue.

`V` still persists through the existing progress store before updating App state.
Painting reads that state directly; no document text/landmark mutation, projection
rebuild, new storage schema, source authority, or publication action is added.
Failed saves retain the last known marker. Failed/corrupt loads show `?` rather
than falsely claiming a file is unreviewed.

## Qualification

Real-store/App/Ratatui coverage checks narrow and wide layouts, independent file
states, immediate toggles, folded and horizontally scrolled filename tails,
unchanged review drafts, failed-save retention, comparison reset, unknown-state
preservation, and alternate local-view exclusion.

Combined 024/025 gates passed: 222 tests, formatting, locked/offline all-target
Clippy with warnings denied, whitespace checks, release build, and real PTY
smoke. Native light/dark inspection confirmed pinned marks beside scrolled and
folded headers, distinct states for both files, and retained marks on restart.
See [024 qualification](024-split-inline-comments.md#qualification) for the
shared render measurement and scope limits.
