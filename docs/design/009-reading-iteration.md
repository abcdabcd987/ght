# Reading iteration: loading, layouts, Markdown, and themes

User feedback, October 16, 2026. This explicitly expands the initial milestone.
Keegan implements; independent agents review only; land directly on `master`.

| Item | Implementation and acceptance |
|---|---|
| R1 Faster first useful content | Combine direct-PR metadata/account discovery; publish description first, validated diff next, discussion last. Discussion never gates diff reading. Add phase timing and late-result/editor-preservation tests. Preserve revision and send-journal safety. |
| R2 PR URLs | Parse GitHub HTTPS PR links; ignore suffix/query/fragment after the numeric PR ID. Reject misleading hosts/credentials and conflicting `--pr`. |
| R3 Side-by-side | A source-aware projection pairs removed/added runs without crossing hunk/file boundaries. Mouse/keyboard selects the side; empty split cells cannot become comments. |
| R4 Markdown | Use a maintained Markdown renderer including tables; raw/rendered toggle. Sanitize controls before rendering, never execute HTML or load remote resources. |
| R5 Themes | Import all 65 named Hunk bundled palettes from pinned upstream source, with MIT notice and a reproducible export. True-color UI/diff styles, theme picker, persisted preference. Dynamic terminal-palette/custom-extension modes are distinct from the bundled catalog. |
| R6 Sidebar sizing | Keyboard width adjustments and divider dragging; clamp to keep content usable; preserve cursor/source selection. |
| R7 Tree/flat sidebar | Deterministic directory tree with collapse/expand and a flat toggle. File identity is not a visible row number. |
| R8 File/all-file reading | One document projection toggles selected-file vs continuous all-files; preserve source anchor across toggles and jump from sidebar to that file. |
| R9 Full-width cursor | Paint the entire content row, including trailing cells and the split divider; regression-test final column and horizontal scrolling. |

Keep review drafts unchanged by view toggles, reflow, background discussion, or
theme changes. Store view preferences independently from review text/journals.
Rust tests remain outside implementation files. Use real parser/store/renderer/
PTY components; functional API boundaries for controlled asynchronous behavior.

## Evidence and limits

Hunk source inspected at `modem-dev/hunk` commit
`3958042c691a51f26d3e52c86c3da515952f098e`:
`packages/hunk-gh/src/github.ts`, `packages/hunk/src/core/theme/catalog.ts`,
`packages/hunk/src/ui/themes.ts`, and `packages/hunk/src/ui/lib/color.ts`.
Upstream: https://github.com/modem-dev/hunk/tree/3958042c691a51f26d3e52c86c3da515952f098e

Hunk fetches a PR diff directly over HTTP; ght initially serializes account,
metadata, files, three discussion feeds, and revalidation through CLI calls.
Source inspection identifies avoidable work on the critical path; it does not
establish a matched wall-clock speedup.

The configured session GitHub authorization returned HTTP 403 for
`ppl-ai/air/pull/15442`. No live write is needed or permitted for qualification.
Report exact measured fixtures/environment and keep the user's <1s Hunk result
distinct from measurements made here.

## Delivered implementation

All R1–R9 controls are implemented. Direct PR startup performs a single read-only
GraphQL query for viewer identity and PR metadata, shows the description, then
fetches files and rechecks base/head before enabling review composition. The
three discussion categories run afterward and merge only into the matching
generation/PR/base/head. They do not reload or replace local drafts.

For one file page and one page per discussion category, the original first-useful
view waited for seven API requests; description now needs one and the validated
diff three. These are source-path counts, **not wall-clock measurements**.
`--timings` makes actual phase readiness observable. There is no direct HTTP token
integration, general cache, background clone, or removal of revision validation.

View controls are `1`/`2`, `v`, `m`, `t`, `f`, and `[`/`]` plus divider dragging.
Preferences persist in a separate `view.json`. The Markdown adapter uses
`tui-markdown 0.3.11` (including its table renderer), converting its Ratatui-core
styles to the pinned textarea-compatible Ratatui 0.29. No remote images/HTML
execution or hand-written Markdown parser is introduced.

## Qualification — October 16, 2026

- `cargo fmt --check`, warning-free all-target Clippy, all-target tests, and locked
  release build passed.
- **54 Rust tests:** 47 library component/composition tests, 3 native CLI/reader
  tests, and 4 review-publication boundary tests. Every test body is outside
  implementation files.
- A controlled blocking discussion feed exercises the actual staged reader and
  proves the validated diff is usable before that feed is released. Header-only
  composition/approval/confirmation are denied.
- Real renderer tests cover split-side clicks, unified clicks, empty cells,
  full-width selection (including final column) in light/dark layouts, sidebar
  dragging/persistence, tree row identity, and tiny-window input safety.
- Real filesystem/app tests cover preference restart, draft preservation during
  late discussion, and source-anchor roundtrips including LEFT context after
  unequal additions/deletions. Original publication/store/process-group tests
  remain green.
- Extended real Linux PTY smoke passed: split/all-files/tree/resize/raw/theme
  controls, staged inline comment, multiline Unicode, demo no-write, restart
  recovery, and cursor/raw/alternate-screen restoration.
- Desktop inspection of the release binary covered Catppuccin Mocha and GitHub
  Light Default, rendered/raw tables, split and continuous files, theme preview,
  tree view, actual divider dragging, full-width cursor, and preserved source
  position. Inactive titles were made readable; empty split cells are neutral
  instead of inheriting the other side's diff tint.
- Release small-fixture benchmark, Linux, 120×36 Ratatui TestBackend, 2 files /
  22 source rows, 1,000 move-and-draw frames per layout: unified continuous
  p50 **205.9 μs**, p95 **217.6 μs**; split continuous p50 **225.0 μs**,
  p95 **237.2 μs** on the final rendering code.
  It measures a small local viewport, not network latency, terminal IO, or
  large-repository scalability.
- Independent workflow and safety review found no remaining blockers. Review
  caught and corrected layout switching interpreting old rows under a new layout,
  unified clicks accidentally using split geometry, and URL/GH_HOST ambiguity.
  All 65 generated theme palettes and the MIT notice were independently compared
  with pinned upstream source; the final visual-only delta was also reviewed.

Live publication remains unqualified; no live review was posted. GitHub Enterprise,
dynamic terminal theme probing, custom theme extensions, syntax highlighting,
and million-line behavior remain outside this iteration.
