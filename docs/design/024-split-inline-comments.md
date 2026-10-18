# Right-pane inline comments

Status: qualified, October 17, 2026.

## Requested outcome

In split diff view, projected inline comments occupy the right column, with
matching blank rows on the left. Unified comments and the full Activity copy
retain their full-pane presentation. Hide zero-count file badges, including
`[0+]`; positive lower-bound badges and global partial-feed notices remain.

## Boundaries

- `RowPlacement::SplitRight` is display-only. Every projected comment header,
  body/table row, and trailing spacer carries it. No source cells, anchors,
  file targets, or new structural bands are introduced.
- Source jumps use the original qualified path/side/line. A LEFT-side comment
  shown on the right still jumps LEFT. Replies and publication are unchanged.
- Document projection receives the actual content width. Ordinary prose keeps
  its 88-cell reading measure; comment prose uses the actual right-column width,
  also capped at 88. Wide tables retain their existing independent layout budget
  and complete horizontally scrollable rows.
- Projection invalidation includes actual-width changes above the prose cap.
  Background recovery uses the same builder and rejects stale view generations.
- Rendering and hit testing share right-pane geometry. Matching left space
  cannot activate a comment or an underlying source row. Existing modal editor
  ownership still takes precedence over reading-pane mouse input.
- Horizontal extents distinguish column-sized windows from full-pane prose;
  that classification never grants source authority.

## Qualification

Composed real-store/App/Ratatui tests cover zero badges, odd/even and narrow
geometry, blank-left header/body/spacer hits, RIGHT-card to LEFT-source jumps,
source-action refusal, editor modality, resize and stale prepared recovery,
unified/Activity presentation, and table/header suffix scrolling.

Combined 024/025 qualification: 222 tests passed, zero failed, with two
release-only measurement tests deliberately ignored. Formatting, locked/offline
all-target tests, Clippy with warnings denied, and whitespace checks passed in
the independent review. Release build and real PTY smoke (including simultaneous
instances and recovery) passed. Native Alacritty inspection covered both themes,
split/unified layouts, folded/scrolled markers, and retained progress on restart.

Small-fixture release measurement: 120×36 TestBackend, two files / 22 source
rows, four activities / one inline projection, 1,000 move-and-draw frames per
theme/layout. Diff p95 was 0.394–0.419 ms. This is not a large-PR or terminal
end-to-end performance claim. No live GitHub mutations were performed.
