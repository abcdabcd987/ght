# Review reading experience

Authorized October 16, 2026: implement the full screenshot-comparison polish and
independent cursor/viewport behavior. Keegan implements, subagents review, direct
default-branch push without PRs. Tests stay outside implementation files.

## Work items and completion contracts

1. **Navigation (comparison 19):** own viewport offsets separately from selected
   source. Keys move selection and reveal only at edges; clicking a visible row
   never recenters; wheel scrolls the view without selecting another source.
   Explicit jumps may reveal/center once. Late coloring/reflow retains source and
   diff-band viewport identity. Prose-only positions remain row-based on rewrap.
   Offscreen selections cannot silently become new comments.
2. **Orientation (1–5):** compact File/View/Navigate/Review/Help menus backed by
   existing actions, persistent PR state/number/title/branch comparison and totals,
   compact view modes/contextual keys, permanent saved/unsaved/staged feedback.
   Diagnostics owns the full local path; errors remain visible, not hidden by
   quieter normal chrome. No F-keys or unrelated Agent/Extensions features.
3. **Sidebar (6–9):** wider initial width without overwriting saved preferences,
   status letters and aligned per-file counts in flat and tree modes, quiet
   selection with a focus-colored marker, explicit overflow and existing resizing.
4. **Diff geometry (10–14):** identity-left/statistics-right file headers, full-width
   hunk bands with accurate omitted-context counts, shaded missing-side cells,
   compact fixed gutters, quiet framing with clear focus/source-side cues.
5. **Code presentation (15–18):** within-line changed fragments in paired edits,
   stronger syntax-role separation, upright readable comments/docstrings, neutral
   cursor background while preserving explicit selected side and source line.
   Character/style ranges never define source anchors. Heavy diff/token work stays
   on the owned worker, with explicit fallbacks rather than blocking input.

Use small typed components and one action path for keyboard/menu/mouse. No draft
schema or publication-policy changes. Real renderer/store/worker/PTY tests must
cover fixed-pointer repeated clicks, edge following, independent wheel scrolling,
late syntax, same-path snapshots, menus/geometry, Unicode intraline ranges and
non-commentable gaps. Gate with fmt, Clippy, all-target tests, release, PTY,
benchmarks, independent review, native visual inspection and remote push check.

## Implementation notes

- `viewport::Scroll` owns offsets independently of source selection. Menu items
  dispatch existing key actions, including all publication/draft guards.
- Metadata is added to the existing bootstrap/header reads, not another round trip.
- Hunk-gap identity includes following old/new range starts, not its repeated
  display label; source coordinates still originate only in the parsed patch.
- `similar` supplies Unicode-grapheme replacement differences on the owned syntax
  worker (8 KiB pair, 512 KiB/file, approximate 2 ms/pair deadline). Unknown or
  excessive source remains fully readable with ordinary row colors.
- The palette importer now projects Hunk's neutral panel and content-emphasis
  roles, plus a readable blue focus cue. All 65 named palettes remain available.
- Review findings fixed before qualification: status priority over preference
  warnings, J/K sidebar reveal, non-source/duplicate-gap viewport identity, blank
  draft-tail hit rejection, band padding extents, and small-window diagnostics.

## Qualification — October 16, 2026

- 88 passing tests: 81 library, 3 CLI, 4 integration. Both independent reviewers
  reproduced the pass and found no remaining blocker. Formatting, all-target
  Clippy with warnings denied, whitespace checks and release build passed.
- Release PTY passed menu/diagnostic input, view preferences, direct navigation,
  source-bound staged drafts, multiline Unicode, demo publication refusal,
  restart recovery, and raw/cursor/alternate-screen restoration.
- Native Alacritty inspection at 1920×950 covered light/dark split views, tree,
  continuous files, Markdown tables, menu opening and visible-line clicking.
  Clicking right source line 21 changed selection without moving the document.
- Release 120×36 TestBackend demo, 1,000 move/draw frames: unified p95 352.1 µs;
  split p95 333.5 µs. These are renderer fixtures, not terminal/network promises.

| Rust added-line fixture | Receive | First draw, including width reprojection | Active move/draw mean | Completion projection |
|---|---:|---:|---:|---:|
| 5,000 lines / 359 KB | 8.93 ms | 14.49 ms | 459 µs | 9.60 ms |
| 10,000 lines / 719 KB | 18.11 ms | 29.32 ms | 426 µs | 19.13 ms |

Colors settled off-thread after 1.11 / 1.51 seconds respectively. Independent
paired-replacement measurements at the same 120×36 split geometry:
500 pairs / 67.8 KB received in 1.93 ms, active move/draw 423 µs; 5,000 pairs /
687.8 KB received in 16.97 ms, active move/draw 426 µs. Both preserved all source
cells; oversized-file emphasis was deliberately partial.

No live reviews were posted. Live API loading latency, whole-repository scale,
hard regex deadlines, and exact Shiki token-style parity remain unqualified.

Final screenshot follow-up: a one-column physical right inset prevents edge
clipping in headers, file counts and the footer. Its regression covers
55/90/120/213 columns, including minimum-size diagnostics. The final suite is
89 tests (82 library, 3 CLI, 4 integration), independently re-reviewed; fmt,
Clippy, release, PTY and whitespace gates pass. Updated demo render p95:
unified 313.0 µs, split 327.1 µs. Both native screenshots were recaptured.
