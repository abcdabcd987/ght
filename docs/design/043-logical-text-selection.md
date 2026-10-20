# Logical text selection and frozen screen copy

Status: implemented and locally qualified, October 20, 2026.

Requirement: [prototype conversation](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5).

## Interaction

- Drag reading content, then press **y** to request clipboard copy. Escape
  returns to ordinary reading. Release alone never writes the clipboard.
- Code selection stays in one diff side and excludes line numbers, diff signs,
  review rails and clipping arrows. Original tabs, spaces and hard line breaks
  are retained. Unified context can disambiguate to the removed/added side.
- Filename dragging copies its complete canonical path rather than the painted
  basename, tree decoration or clipped label.
- **Ctrl+y** (also View → Select terminal screen) explicitly enters screen mode.
  Drag then **y** copies physical terminal rows, including UI chrome. The mode
  bar replaces the last row; that hidden original row is not selectable.
- Both modes freeze displayed pixels and immutable copy text. Background work
  continues, but cannot retarget the selection. Escape resumes the current view;
  resizing visibly clears selection rather than reinterpreting coordinates.
- A stationary click outside the highlighted selection also exits either mode.
  The dismissal click is consumed, not replayed against underlying controls.
  Clicking inside the highlight preserves it; dragging elsewhere reselects.
- Editors keep their own key handling. Selection cannot publish or authorize
  cookie access. Confirmation clicks commit only on a stationary release against
  unchanged geometry; dragging over an approval button does not approve it.

## Components and ownership

`selection` owns a bounded, immutable frame snapshot, semantic hits, gesture
arbitration, copy validation and the clipboard output adapter. Its source indices
are meaningful only inside that snapshot, never reused as mutation authority.
`ui::selection` derives hits from the actual rendered document and local-source
panel. Source text comes from the accepted original `DiffLine`, not split-view
concatenation or tab-expanded cells. Pre-wrap document lines retain their text
and fragment ranges, so soft wrapping does not introduce copied newlines or lose
spacing. Wide glyph clipping follows the same cell-window rules as painting.
Controls are normalized to their visible replacement characters.

CI hits use the painted output's full `OutputId` (step number **and** position)
and the composed raw line identity. Output-page starts are **byte offsets**, not
line ordinals. `OutputBuffer::adjacent_lines` proves continuity within retained
pages or at a verified `previous.next == next.start` boundary with matching source,
token and output. Physical continuations join without an invented newline.
Known hidden group closers can be crossed; folded bodies, evicted gaps, rejected
hits and clipped physical-line boundaries cannot. ANSI escapes, elapsed-time
badges, fold controls and generated truncation suffixes are not copied as log
content. A clipped visible prefix can be selected, but is not a complete line.

Ordinary reading clicks are deferred until release, with a captured generation,
projection, CI revision, local-document and PR-list stamp checked before replay.
The existing resize zone remains available on gutters; real text at its edge
takes selection precedence. Clipboard output is handled separately, before the
generic API-effect driver: it neither cancels reads/publication nor increments
application generation.

## Transport and bounded scope

The write-only adapter uses Crossterm 0.29's `osc52` implementation, aliased
alongside the existing event dependency for textarea compatibility. It requests
clipboard `c` with standard base64 and the fixed OSC/ST envelope. No clipboard
queries, shell fallback, permission escalation or guessed multiplexer passthrough
are used. Status says **Clipboard request sent**: terminal policy can reject it.

Copies are nonempty and at most 64 KiB, with no silent truncation. Retained
semantic text and cell maps have a 1 MiB accounting budget; framebuffer symbols
are separately bounded to 1 MiB and 65,536 cells. These are component budgets,
not a claim that every struct/allocation together occupies 1 MiB.

This increment selects between visible endpoints, without drag autoscroll.
Existing source/log horizontal scrolling is unchanged; it does not add soft-wrap
layout to those views. Document soft wraps preserve provenance where `wrap_line`
owns the wrapping; third-party preformatted HTML output does not acquire missing
upstream source ranges. This is native-terminal clipboard support, not a browser
clipboard implementation or a guarantee for every terminal/SSH/multiplexer policy.

## Initial qualification

Twenty-three focused selection tests and a native permission-click regression
cover raw tabs/Unicode, source sides, wrap whitespace, clipping, full paths,
local-document ownership, immutable refresh behavior, stale clicks, physical
screen rows, confirmation keys, resized/dragged consent controls, real spool
byte-page continuation, expanded closers versus folded gaps, old-position output
caches and authored versus generated truncation markers. Older truncated caches
without per-row clipping provenance preserve visible text but do not authorize
unproven multiline joins.

Formatting, locked all-target Clippy (`-D warnings`), all-target Rust tests
(429 passed, two existing latency tests intentionally ignored), optimized build
and the general PTY suite passed. Independent release PTY acceptance passed at
55×12 and 80×24 with exact decoded OSC52 payloads for forward/reverse source
selection, canonical paths, physical screen rows and timestamp-free CI output;
it also checked no automatic write, editor ownership, resize and termios.

A separate native Alacritty check confirmed the desktop clipboard contained the
exact five selected right-side source lines (156 bytes, no gutters/opposite
pane), SHA-256 `d6d11cfbeb05028743d2487cab3ef350734ca05393bd891b8c72aed1e733381c`.
The qualified release SHA-256 is
`f60d78f91cc7ed7703888938bddda0ecfc32e9769ca3bab1e8b874c9ef338d64`.

### Click-away follow-up

The user's subsequent correction adds click-away dismissal in both modes. Four
new composed regressions cover outside text/blank/control clicks, inside-highlight
preservation, drag reselection, an empty screen-mode range, and background source
replacement. All 27 selection tests passed. Full formatting, locked all-target
Clippy, all-target tests (433 passed, two existing latency tests ignored), release
build and general PTY gates passed again.

Independent fresh-release PTY checks at 55×12 and 80×24 verified both modes,
exact retained/reselected clipboard payloads, no click-through or copy on
dismissal, a working next ordinary click, and preserved position/termios. Native
Alacritty also visibly cleared a logical highlight on a View-menu click without
opening the menu. Follow-up release SHA-256:
`dcdc252e1aad4ced7f62f124015cb3ffed7d2274298628a8fe11b754b3710ba6`.
All acceptance uses offline demo data and temporary draft state, not live
publication, credential import or CI requests.
