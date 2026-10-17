# Commenter-first activity cards

Baseline: `453fec2322ac5816440ad6c01d885e4a3c3fc1c2`.

Refine the existing three-row cards without adding rows or changing targets:

1. Bold, event-colored username and event type.
2. Muted local timestamp, right-aligned within the card text area.
3. Message preview.

Keep the continuous rail, grouped surface and whole-card selection. Fitting
timestamps remain pinned right while longer commenter/preview text scrolls
horizontally. At narrow widths, preserve existing overflow arrows and clamp the
timestamp offset to its own final cell so the timezone remains reachable.
Metadata has no independent hit target: every card row navigates to its activity.

No change to activity identity, physical-row ranges, document source authority,
staging, publication or persistent schemas.

## Qualification

- Independent locked/offline gates: 184 tests passed, two release-measurement
  tests intentionally ignored; formatting, all-target Clippy and diff checks pass.
- Real renderer covers light/dark cards, fitting and unavailable dates pinned
  while scrolling longer text, narrow timezone suffixes, resize and timestamp hits.
- Release build and real PTY smoke pass. Native light/dark frames inspected.
- Small demo, 120×36 TestBackend, four activity cards, 1,000 frames per theme:
  activity draw p95 0.322 ms or less. This is not network/terminal latency or
  a large-feed benchmark.
