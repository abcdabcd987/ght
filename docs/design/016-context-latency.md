# Context expansion latency

User report: every `o` press has a noticeable delay. Baseline
`0d5d1d5e83a86b5f075c2a01396877db252f12ea`.

## Measured path and bounded changes

An already acquired ordinary modified file performed eight Git commands per
expansion: two presence checks, two size reads, two content reads, an unnecessary
empty-blob write and the diff. Each command used a ten-millisecond wait cadence;
the main event loop sampled completion at fifty milliseconds. Auxiliary views
also owned a newly constructed syntax worker, joined when switching/closing.

- Batch both exact source objects through existing verified blob readers; only
  create an empty object for a genuinely absent tree side. Four warm commands.
  Preserve file mode, OID/type/size, UTF-8/NUL, row and output/resource checks.
- Keep at most two recent source-only context results per owned Git worker,
  capped at 50,000 aggregate rows and 16 MiB decoded text. Cache keys bind the
  full comparison, PR, current/previous path and context size; the worker itself
  is repo/host/profile scoped. Oversized results bypass retention. Errors and
  cancellation are not cached. Preparation clears the cache, including restart
  at the same snapshot. Cursor, colors and publication authority are not cached.
- Poll short commands at one millisecond for their first ten milliseconds, then
  retain the previous ten-millisecond cadence. Keep pre/post disk checks,
  cancellation, process-group termination and reader/writer joining.
- Sample pending interactive results at eight milliseconds for at most 250 ms;
  idle and long-running waits retain fifty milliseconds. No busy spin, detached
  worker or new event framework.
- Own one auxiliary syntax worker in LocalState rather than in each document.
  Every new projection and close invalidates its generation and clears queued
  obsolete work. A coalesced wake token bounds notifications. Final shutdown
  still cancels and joins; source remains immediately readable before coloring.

## Acceptance

Use actual temporary Git origins, exact object acquisition, App key handling,
worker delivery, parser, filesystem and Ratatui renderer. Verify repeated opens
and expanded/full/close cycles, fresh source side/line, exact comparison and
rename misses, bounded retention, pause/restart, late syntax, unchanged canonical
viewport/drafts, and local-only publication rejection.

Measure the same 100-line and 10,000-line fixtures before/after in release mode,
separating first result, repeated result, source acquisition, projection and
close. Keep baseline and current build targets separate. The sandbox Git CLI
has telemetry-wrapper overhead; do not treat these timings as the user's
machine, network latency or universal bounds. Full projection remains
synchronous and large files may still take measurable time.

Record final gates, native evidence and measured results below before landing.

## Release measurements

Real temporary filtered Git origin and owned bare cache, one modified Rust file,
120×36 Ratatui TestBackend, default unified layout. Preparation and source fetch
completed before timing. The same App key → worker → delivery → draw loop was
used on both revisions, with each revision's native polling policy. Twenty warm
cycles after the first expanded/full cycle. Baseline was built in a separate
archived tree and target directory; no reviewer/compile jobs overlapped timing.
These are key-to-TestBackend-frame times, not measured terminal paint or network
latency. Background syntax remained enabled.

| Fixture / action | Baseline p50 / p95 | Updated p50 / p95 |
| --- | ---: | ---: |
| 100 lines, repeat expanded | 254.47 / 304.95 ms | 8.93 / 11.09 ms |
| 100 lines, repeat full | 256.00 / 326.49 ms | 9.01 / 11.44 ms |
| 10,000 lines, repeat expanded | 252.99 / 258.77 ms | 9.02 / 16.00 ms |
| 10,000 lines, repeat full | 274.41 / 286.04 ms | 26.96 / 36.43 ms |

First expanded/full reads were 257.09/261.47 ms → 116.97/117.66 ms for 100 lines,
and 255.68/279.54 ms → 116.39/139.01 ms for 10,000 lines. Closing the 100-line
view had median 2.41 → 0.05 ms; the 10,000-line view 6.03 → 4.37 ms.

Uncached-by-the-context-LRU source work was measured separately over 20 warm
Git-object reads per case: median roughly 222–237 ms → 108–116 ms. Direct full
10,000-line projection remained roughly 21–24 ms median. The improvement is
primarily avoiding repeated native commands and polling delays, not making
whole-file projection constant-time. Large-view dropping/reprojection and
syntax-cache cleanup are still synchronous; cold network work is unchanged.

Reproduce with `cargo test --release --offline --lib local::tests::measure --
--ignored --nocapture --test-threads=1`. The optional `GHT_CONTEXT_NATIVE=1`
mode of `measure_context_key_to_frame` opens the same temporary, read-only
10,000-line fixture for native interaction; it does not contact GitHub.

## Qualification

- Independent full offline gates: **154 tests passed** (145 library, 3 CLI,
  2 coverage, 4 review-contract); two measurement tests intentionally ignored in
  ordinary runs. Both measurement tests were separately executed in release.
- Formatting, warning-free all-target Clippy and diff checks passed.
- Release binaries/examples built; real PTY smoke passed, including draft
  recovery, source binding, explicit staging and terminal restoration.
- Native Alacritty checks used the actual local Git worker and 10,000-line
  temporary fixture: expanded → full → return, rapid cached cycles, retained
  source position, split rendering, background color completion and normal exit.
  Native screenshots are visual evidence, not timed terminal-paint benchmarks.
- Independent workflow and safety review found no landing blockers. No GitHub
  reviews were posted, no reviewed repository was checked out, and no reviewed
  source was executed.
