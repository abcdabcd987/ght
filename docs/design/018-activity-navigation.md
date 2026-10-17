# Compact activity and sidebar navigation

Baseline: `8e4e354484b476a7626d2679ae788b453aa8c657`.

Put author, date, event ID and available inline/reply metadata on one horizontal
activity header. Keep raw bodies untouched and long metadata reachable with the
existing horizontal viewport.

Dates use the machine-local timezone through Chrono's native clock support,
including a numeric UTC offset. Parsing and chronological sorting retain UTC
instants. Child-process TZ tests cover UTC, fractional offsets, winter/summer,
date rollover and repeated DST wall times without mutating shared process state.

The sidebar has typed section, file, directory, activity and nonselectable divider
targets. Activity entries jump to their own header without becoming source or
draft targets. Known identity is feed + remote ID; missing IDs use explicitly
transient ordinals within the currently loaded feed, never across replacements.
Dividers consume visual rows but not keyboard selection or mouse activation.

Preserve known activity selection through tree/reflow/recovery and same-comparison
refresh. During a same-comparison progressive refresh, retain previous activity
with an explicit refreshing label until replacement, avoiding deferred navigation
that can steal focus. Reset unidentified activity landmarks before replacing the
feed; a missing destination falls back to the Activity section, never a source.
Activity body landmarks restore to their owning header on reprojection; this
does not promise stable paragraph offsets across edits/reflow.

Keep the operational status row first, Git status next when enabled, and shortcuts
plus saved/uncertain draft status on the bottom row. All remain outside popup
geometry.

Acceptance: composed parser/App/renderer/input cases for exact activity targeting,
feed-ID collisions, unidentified replacements, progressive refresh and intervening
navigation, keyboard/mouse divider skipping, long metadata, source-action refusal,
footer ordering, and existing publication/draft gates. Run independent review,
offline gates, release/PTy/native smoke and scoped render measurements before
direct master landing.

## Qualification — 2026-10-17

- Offline all-target tests: **172 passed** (163 library, 3 CLI, 2 coverage,
  4 review-contract); two deliberate latency-measurement tests ignored.
  All nine new activity-navigation compositions passed. Formatting, all-target
  Clippy with warnings denied, and `git diff --check` passed independently.
- Composed App/input/renderer cases cover feed-qualified ID collisions, direct
  body selection, missing and unidentified destinations, stale response refusal,
  actual Header → Loaded → Discussion refresh, intervening deliberate navigation,
  long metadata, divider hit rejection, and read-only activity actions.
  A 40-directory/40-activity fixture verifies visible selection after tree/flat
  changes while preserving deliberately scrolled-away sidebar state.
- Timezone checks run isolated child processes for UTC, America/Los_Angeles and
  Asia/Kolkata, including winter/summer offsets, date rollover and the repeated
  01:30 DST hour. Production formatting uses the host timezone, not one of these
  fixed test zones. Adapter chronology remains UTC-based.
- `cargo build --offline --release --bins --example render_bench` and the real
  PTY smoke passed. PTY coverage includes local-time activity, sidebar activation,
  Help/modals, saved drafts, source anchors, demo publication refusal, restart
  recovery and terminal attribute/alternate-screen restoration.
- Native Alacritty demo checked in `github-light` and `github-dark-default` with
  `TZ=America/Los_Angeles`: compact metadata, colored status, divided sidebar,
  exact activity navigation, source-comment refusal, and normal exit. No live
  reviews were posted and no reviewed source was executed.
  Git-footer ordering and preserved save state were exercised with the real
  renderer at 55×12 and 160×36; the native offline demo intentionally has no Git
  worker/status row.
- Isolated optimized 120×36 Ratatui TestBackend, two-file demo/four activities,
  1,000 activity+sidebar draws per theme: light p50 **251.6 µs**, p95 **258.3 µs**,
  p99 **269.1 µs**; dark p50 **253.0 µs**, p95 **259.4 µs**, p99 **267.4 µs**.
  These measure in-memory drawing, not terminal transport, network acquisition,
  refresh projection, large feeds, or end-to-end interaction.

The workflow reviewer independently repeated all offline gates. The safety
reviewer inspected the source and test contracts without duplicating runtime
work. Linux/native is qualified here; other OS timezone integrations, a full
GitHub event timeline and persistent paragraph-level activity resume are not.
