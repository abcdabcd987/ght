# Contrast and source-anchored composition

Status: implemented and qualified October 17, 2026, against baseline `5260470`.

## Scope and acceptance

The user prefers Hunk's clearer `github-light` rendering, stronger vertical
visual cues, darker context-sensitive line cursor, and source-anchored inline
comment editor. Strengthen contrast across UI elements without changing review
policy, cursor/viewport independence, or background-worker ownership.

- Import the named syntax palettes, not a generic light/dark approximation.
  Keep existing Syntect grammars and off-thread parsing. Pin and license the
  imported data; exact Shiki grammar/tokenization parity is not claimed.
- Preserve ordinary token hues. Any contrast correction must use the actual
  displayed background, not all possible diff backgrounds at once.
- Separate source/gutter/empty-half surfaces, add strong diff/focus rails, and
  use stronger neutral separators without turning every divider into an accent.
- Blend each selected row's own background 20% toward the theme foreground,
  including added/removed emphasis, rather than replacing source meaning with
  flat gray. This darkens light themes and lightens dark themes.
- Insert the active inline composer immediately after its exact source anchor.
  In split layout it occupies that source side, reserving matching vertical
  space opposite; in unified layout it uses the content width. It grows to a
  bounded height, then scrolls internally. Keep file/side/line identity visible.
- Overall review messages remain separate composers. Explicit themed surfaces
  fix terminal-default background leakage around every remaining dialog.
- Keep autosave, Esc save/back, Ctrl+s stage, Ctrl+x export, failed-save text
  retention, API-only publication authority and explicit preview confirmation.
  A recovered draft whose exact source no longer exists must remain editable
  with a clearly detached recovery composer, never attach to a nearby line.

## Ownership

Application/draft state owns the immutable editor target and source identity.
Document rows remain source rows; editor space is only a terminal projection,
not inserted source, comment authority or a new network result. The renderer
owns bounded editor placement, clipping, colors and painted hit geometry.
Background recoloring/enrichment must preserve both active input and its anchor.

## Gates

Real renderer tests for light/dark colors, cursor tint, rails, blank halves,
modal borders, split LEFT/RIGHT and unified inline composition, bottom-edge
placement, growth, minimum supported size, detached drafts, reflow/late results,
and failed saves. Existing publication and Unicode/scroll tests stay green.
Independent reviews, fmt, warning-free Clippy, all-target tests, release build,
PTY lifecycle, native light/dark screenshots and measured render cost precede
direct landing on master. Record measurements and remaining limits below.

## Delivered behavior

- All 65 named syntax palettes are imported from `@shikijs/themes` **3.23.0**,
  pinned alongside the existing Hunk UI export at
  `3958042c691a51f26d3e52c86c3da515952f098e`. Both MIT notices and reproducible
  import commands are checked in. A read-only independent comparison checked
  **6,013 exported rules with zero mismatches**, including alpha compositing.
- GitHub-light now retains its actual foreground `#24292e`, keyword `#d73a49`,
  parameter `#e36209`, function `#6f42c1`, string `#032f62` and number `#005cc5`
  colors when their painted backgrounds do not require correction.
- Token alpha is flattened onto the ordinary source background at import.
  The worker retains raw palette spans; an application-owned foreground/background
  cache applies a **3:1 colored-syntax floor** only to painted spans. This deliberately
  preserves readable named hues; it is not WCAG normal-text conformance or exact
  Shiki tokenization parity.
- Half-block gutter rails retain `+`/`−` signs. Empty split cells have separate
  gutter/content surfaces; selected source retains its diff/emphasis tints.
  Focus uses the theme's accent, with stronger neutral pane separators.
- The active inline composer follows the exact saved API anchor, below that
  source side. It grows to eight text rows, then scrolls internally; narrow panes
  use full-width inline placement. The full anchor is immutable and document
  rows are unchanged. Old/missing anchors use a labeled detached recovery editor.
- Overall review composition remains separate. Explicit themed dialog surfaces
  remove terminal-background bleed. Save, stage, export and publication semantics
  are unchanged.

## Qualification

**129 tests passed**: 120 library, 3 CLI, 2 coverage-composition and 4
review-contract tests. Both independent reviewers reran all-target offline tests,
formatting, warning-free all-target Clippy and whitespace checks.
Release build and the real Linux PTY smoke passed.

Composed tests cover light/dark, both layouts and source sides, 55×12 with Git
status enabled, bottom-edge growth, exact saved-draft reopening, detached drafts,
mouse isolation, failed saves, real syntax completion, discussion reflow and
`PreparedView → receive_local → draw` recovery inserting earlier source rows.
The latter preserves draft text, immutable anchor, selected source and painted
editor position while its projected row changes.

The PTY exercises multiline Unicode, inline staging/reopening after restart,
overall review, demo publication refusal and cursor/raw/alternate-screen
restoration. Native Alacritty checks covered GitHub-light split/unified inline
composition, GitHub-dark-default split inline composition, ordinary reading,
and the separately themed overall composer. Screenshots were inspected for
clipping, text/background contrast, source identity and border leakage.
All native/PTY edits used private demo profiles, not live reviews.

### Matched release rendering

Same checked-in `render_bench` harness on baseline `5260470` and this revision,
built in separate target directories. Three alternating baseline/current runs,
120×36 Ratatui TestBackend, two-file/22-source-row demo, settled syntax,
1,000 frames per case. Values below are the medians of the three run percentiles,
in microseconds. They exclude terminal I/O and save latency.

| Reading: move + draw | Baseline p50 | Current p50 | Current p95 |
|---|---:|---:|---:|
| GitHub-light unified | 303.0 | 310.4 | 318.4 |
| GitHub-light split | 318.5 | 333.2 | 341.9 |
| GitHub-dark-default unified | 299.4 | 307.9 | 313.4 |
| GitHub-dark-default split | 318.9 | 333.0 | 340.1 |

Ordinary reading adds about **7–15 µs/frame (2.4–4.6%)** in this fixture.
Three-line textarea cursor + draw, excluding save, compares the old popup with
the new inline geometry:

| Inline editing | Baseline p50 | Current p50 | Current p95 |
|---|---:|---:|---:|
| GitHub-light unified | 332.8 | 298.7 | 305.5 |
| GitHub-light split | 346.3 | 312.5 | 320.7 |
| GitHub-dark-default unified | 328.2 | 290.3 | 298.3 |
| GitHub-dark-default split | 347.3 | 312.8 | 319.8 |

The different composer geometry is part of the comparison; this is not an
isolated attribution of cost to the color cache.

### Large-source release spot check

`syntax_bench`, unchanged deterministic Rust source, same 120×36 TestBackend:

| Lines / patch bytes | Receive | First draw | Active move/draw mean | Colored mean | Max completion poll |
|---|---:|---:|---:|---:|---:|
| 5,000 / 358,909 | 9.43 ms | 11.27 ms | 349 µs | 385 µs | 1.27 ms |
| 10,000 / 718,910 | 21.35 ms | 27.84 ms | 387 µs | 405 µs | 3.61 ms |

Colors settled after about 1.07/1.69 seconds off-thread. The harness asserts
rendered rich source equals canonical source text. Initial projection/reflow
remains synchronous; these are fixture measurements, not universal latency bounds.

## Deliberate limits

- Only the **active composer** is inserted into source; stored comments and
  discussion continue to use their existing views.
- Editor input stays modal; outside source clicks/wheel do not navigate beneath
  inserted space. This is not simultaneous editor/source navigation.
- Existing local-only source remains read-only. Missing/old API anchors are not
  silently reattached; publication eligibility remains domain-validated.
- Grammar differences, RGB alpha normalization, the colored-syntax contrast
  policy, Linux-only native qualification and existing synchronous reprojection
  limits remain explicit. No live review was published.
