# Activity, staged review, and raised overlays

Baseline: `27c064d3bd90d8631968348e22fe66d5efa32f65`.

## Scope and ownership

- Preserve actual IDs, timestamps, published review states, and inline location
  metadata from the three existing discussion feeds. Order available events by
  normalized posting time, with undated entries last and deterministic ties.
  Separate each activity with a non-source band; label inline replies rather
  than pretending this is a complete GitHub event/thread-resolution timeline.
- Keep raw bodies separate from display metadata. Published states include
  unknown/pending/dismissed, not only outgoing approve/comment/request-changes.
  Missing/invalid dates and current source locations stay explicitly unknown.
- Improve the existing `D` overview without reordering its draft targets.
  Distinguish overall message, staged/included intent, unstaged/excluded, and
  blocked/stale drafts. The main preview has no source hit targets. Editing and
  staging still use the current application/domain/store path.
- Render the exact checked `ReviewDialog.request`, with prominent decision and
  comparison identity, body and inline boundaries, and explicit exclusions.
  No new publication action, persistence schema, or uncertainty behavior.
- Use capped terminal-cell geometry, a panel surface, bold title, visible border,
  and clipped drop shadow for popups. Dim the underlying body for blocking
  dialogs, not the safety footer and not theme preview. Attached inline comments
  remain embedded; overall and detached compositions remain modal.
- Replace the dense Help wall with aligned key/action rows and focused pages.
  Help owns page/scroll input; underlying shortcuts never fire through it.

## Component boundaries

The adapter parses remote metadata; the domain holds typed values; document
projection owns non-source activity bands; application state owns Help and draft
preview navigation; the renderer owns popup geometry and styling. Continue using
the existing semantic source/band restoration, textarea, and publication path.

## Acceptance

Real parser, draft store, App input, and Ratatui compositions cover date offsets,
unknown fields, feed-ID collisions, empty review events, partial feeds, literal
bodies, source-ineligible activity, reflow/late arrival, staging and exact payload,
old revision/uncertain/failed-save states, modal key/mouse/paste ownership, long
Unicode text, and 55×12/tall/wide/resized geometry. Reviewers inspect independently.
Run format/Clippy/tests, release/PTy/native checks, and record evidence before
direct master landing. No live reviews are posted.

## Qualification — 2026-10-17

- `cargo test --offline --all-targets`: **163 passed**, comprising 154 library,
  3 CLI, 2 coverage and 4 review-contract tests. Two existing explicit measurement
  tests remain ignored in ordinary gates. All nine new activity/review
  compositions passed, including rendered Help page/end text at 55×12 and
  long literal preview tails after resize.
- `cargo fmt --all -- --check`, `cargo clippy --offline --all-targets -- -D warnings`,
  `git diff --check`, and `cargo build --offline --release` passed.
  The workflow reviewer independently repeated the full offline gates; the safety
  reviewer independently inspected adapter/domain/publication boundaries.
- `python3 tests/pty_smoke.py target/release/ght` passed: dated activity, Help
  page/scroll/close decoding, overview and exact preview, Unicode composition,
  stage/save, demo publication refusal, restart recovery and terminal restoration.
- Native Alacritty demo inspection in `github-light` and `github-dark-default`:
  separated dated cards, bold colored decisions, compact Help, raised overall
  composer, staged/unstaged overview, request-changes and approval previews.
  Text, borders, body dimming and shadow were inspected; save/staging footer
  remained visible. Native restart retained the same saved drafts. No live
  reviews were posted or reviewed source executed.
- The new timestamp parser uses pinned `chrono` 0.4.45 with only `std` and `serde`
  features. Invalid optional metadata retains the otherwise available body.

### Bounded rendering measurements

`cargo run --offline --release --example render_bench`, Linux cloud sandbox,
120×36 Ratatui TestBackend, demo-only two files/22 source rows, 1,000 frames per
surface/theme. Each named surface is asserted open before timing. The new
surface measurements are draw-only: no persistence, network or terminal I/O.

| Surface | Light p50 / p95 | Dark-default p50 / p95 |
| --- | ---: | ---: |
| Help | 0.430 / 0.438 ms | 0.431 / 0.438 ms |
| Overall composer | 0.390 / 0.397 ms | 0.393 / 0.401 ms |
| Draft overview | 0.163 / 0.168 ms | 0.167 / 0.172 ms |
| Exact review preview | 0.255 / 0.261 ms | 0.262 / 0.267 ms |

Continuous source move+draw p95 was 0.330–0.358 ms across light/dark and
unified/split; inline textarea-cursor+draw p95 was 0.303–0.331 ms. Demo construction
and initial plain projection measured 10.49 ms in this run. These are small-fixture
observations, not a baseline speedup, first-network-read result, native input
latency, or universal scale bound.

## Deliberate limits

- Activity comprises the existing issue-comment, review and inline-comment
  feeds, each bounded at 300 entries. It is not a complete events timeline,
  resolved-thread model or aggregate current approval status. Replies show their
  parent ID; missing dates sort last. Known IDs stabilize header landmarks,
  while body prose still uses the existing projection/viewport model.
- `D` keeps existing draft order and stable inline targets rather than introducing
  a new grouped-selection protocol. Overall text is always included; staging
  remains only an intent until the checked preview succeeds. The overview is not
  a new draft-text search surface.
- Help caps at 78×23, overall/detached composition at 88×22, and preview at 94×27
  terminal cells, with narrower/shorter screens scrollable or clipped through
  the existing minimum-size policy. Attached inline geometry remains separate.
- Long preview/overview wrapping is synchronous; this change does not claim
  bounded latency for arbitrarily large bodies or qualify other platforms.
