# CI log groups, elapsed time and direct URLs

Status: implemented and qualified, October 17, 2026.

## Contract

- Parse bounded, sanitized job logs into lines, optional elapsed microseconds,
  and explicit nested GitHub group ranges. The first valid timestamp is zero;
  timestamp-free/malformed lines remain readable and clock regressions remain
  signed rather than being silently clamped.
- Completed-job groups initially collapse; active-job groups initially expand.
  Explicit per-group choices survive repaint/metadata polling. Follow is a
  viewport choice, not a command to undo manual folding. The existing transport
  still exposes completed snapshots, not guaranteed live console bytes.
- Group headers toggle with mouse or keyboard; expand/collapse-all is explicit.
  Hidden rows retain their original log line identity. Timestamp badges have
  their own background and use `[seconds.microseconds]`.
- Canonical GitHub Actions run/job URLs open a read-only CI entry independently
  of a PR. No synthetic PR, draft load, publication or Git acquisition. Run/job
  membership and attempt are resolved from fixed API paths, not supplied URLs.
  A `?pr=` query is context, not authority to substitute a PR's current head.
- Standalone and PR-associated views reuse the same CI values, worker, rendering,
  polling and modal input. Direct entry exits rather than exposing a fake PR.

## Qualification

Real parser/App/store/Ratatui fixtures cover nested, incomplete and empty groups,
timestamp precision/offsets/regressions, ANSI/control sanitization, fold
selection/scroll behavior and stale log callbacks. CLI/API fixtures cover both
requested URLs, malformed IDs/authorities, wrong job membership, old attempts,
no PR association and transport qualification. Final gates include independent
source review, offline tests, release, PTY, native screenshots and authorized
read-only smoke checks of the supplied URLs.

### Recorded results

- Main and independent offline gates: **251 passed**, zero failed, two
  release-only measurements ignored; formatting, all-target Clippy with warnings
  denied, diff check and release binary/examples build passed.
- Full demo PTY passed. A separate live PTY opened the supplied owned job URL,
  verified initially folded output, `[0.000000]`, inert review/paste input,
  both Esc and q exit, terminal restoration and no PR-state creation.
- The owned job URL `--check` resolved attempt 1, 11 steps, **1,365 log lines
  and 30 groups**, with no truncation or state-directory creation.
- Native light/dark screenshots verify keyboard and mouse folding, distinct
  timestamp backgrounds, original line numbers and readable contextual controls.
  Renderer regressions also exercise 55×12, resize/theme persistence, typed
  selection, exact-job isolation and error-prefix viewport restoration.
- Isolated release benchmark, 120×36 TestBackend, 30,000 raw lines:
  ungrouped first projection/draw **22.24 ms**, cached scroll/draw p95
  **357.7 µs**; 10,000 explicit groups expanded, first **16.28 ms**, cached
  p95 **284.3 µs** across 1,000 frames. The grouped fixture hides end markers,
  so these different visible workloads are not a causal performance comparison.

### Scope and limitations

The exact FlashInfer run metadata and independently matching PR 6706 were
readable without authentication, but the public job log request returned HTTP
403. No credential retry was made. Its URL shape is covered by the real CLI
parser, not an assertion that every GitHub account can read every job log.

The outer Job output fold contains all retained plaintext; nested explicit
markers are not treated as step boundaries. Elapsed zero is the first valid
timestamp before projection; sub-microsecond differences truncate toward zero.
Completed snapshots remain the acquisition contract—active-job expansion does
not claim a newly implemented live console streaming endpoint.
