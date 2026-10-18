# Continuous CI reading

Status: implemented; release qualification is recorded below. This completes the
generic CI reading slice left open after 031, not the separate Air comparison.

## Acceptance

Air access is not a dependency for fixing generic behavior. Use owned-repository
reads, retained captures, functional delayed readers and real renderer/PTY tests.
An Air-specific screenshot comparison remains a separate qualification.

- Opening a step automatically tries appropriate sources. If only job-wide
  output is available, open that single shared job log automatically and label
  its broader scope. Never manufacture a step boundary from action markers.
- Down/PageDown/wheel reads continuously in both directions. Prefetch one adjacent
  segment, retain a bounded reading neighborhood, and show loading, error/retry,
  limits and confirmed end at the relevant boundary. No page-management keys.
- Stream identity includes actual scope and a content validator. Do not append
  incompatible sources, reuse decoded offsets as raw HTTP offsets, or reuse fold
  identities after source replacement. Raw acquisition and decoded retention are
  both bounded; no empty-output prefetch loops.
- Render matched `start-action`/`end-action` markers as nested display groups.
  Keep their IDs separate from REST step identity and handle segment boundaries.
- Keep runs, attempts and jobs in one typed sidebar projection; remove the picker.
  Keyboard/mouse and independent sidebar scrolling share that projection.
- Reuse exact-identity metadata and in-flight work; prefetch the likely run, not
  every run. Publish qualified metadata progressively with explicit completeness.
  Leaving/reopening CI restores surviving reading state without waiting on reads.
  Cancelling a worker must not join it on the event/draw path.
- Fetch canonical selected-job check output by verified check ID and render
  Markdown with the existing renderer. Treat runtime `GITHUB_STEP_SUMMARY` as a
  distinct source; generic summary work does not require Air access.

## Work order

1. Typed stream acquisition/fallback, marker parsing and continuous bounded
   reading, with delayed/failing real-renderer regressions.
2. Run tree, progressive/cached metadata and nonblocking worker ownership.
3. Generic summary rendering/acquisition supported by source evidence.
4. Independent reviews, offline gates, release/PTY/native qualification, measured
   cold/warm CI entry, direct master push and hosted checks.

The parent implements. Review agents inspect workflow/identity and transport
safety; they do not edit code or run competing gates. Preserve drafts and all
publication guards. No live publication is part of qualification.

## Implemented boundaries

- `OutputRequest` carries exact job/output identity, an expected source token and
  known decoded segment boundaries. A returned page carries its actual scope.
  Step-read fallback activates one shared, labeled job stream, retaining the
  requested step's title; a later source cannot silently replace that stream.
- `OutputBuffer` retains at most 768 KiB / 24,000 parsed lines plus one adjacent
  prefetched segment. Segments are bounded at 256 KiB / 8,000 lines. Ordinary
  scrolling promotes them only for current reading interest; idle draws do not
  drain a folded log. Visible body rows remain pinned. Real group markers and
  bounded ancestor checkpoints preserve folded headers across physical eviction;
  expanding an elided group reacquires its exact historical segment.
- Whole-log cursors are sanitized offsets, never raw HTTP ranges. Missing or
  poisoned spools replay from raw zero under the original qualified validator.
  A changed source atomically clears incompatible parsed state and reports a
  restart. Tests include shorter replacement objects, control-only EOF suffixes,
  aligned multi-megabyte replay, bounded prior segments and ambiguous groups.
- Loading, ready-next, retained-content errors/retry, limits and confirmed EOF
  have local boundary rows. Typed raw-line and boundary landmarks survive append,
  notices and reflow; explicit End includes the visible boundary and cancels an
  older historical seek. Wheel interest follows visible output, not selection.
- One typed tree drives paint, hit testing, reveal and keyboard movement. It
  contains current-head runs across workflows, scoped attempts and jobs, with
  nonselectable status rows. Stable run IDs prevent duplicate parents when a
  newer attempt arrives. Missing selected/top children fall back to their own
  ancestor, not an adjacent numeric row. `[`/`]` still resize the sidebar.
- Progressive metadata has nonterminal replies, separate from completion.
  Partial refreshes retain old qualified components until their replacement is
  authoritative. Explicit foreground reads can preempt remaining Summary work.
  Parsed view caches retain reading state across reentry, while request serials
  and context validation reject obsolete callbacks. Worker cancellation never
  joins a network read on the UI path, and canceled queued reads cannot launch.
- The selected job's **Check report** is loaded by verified job/check/head/suite
  identity and rendered through the shared safe Markdown projection. It is not
  runtime `GITHUB_STEP_SUMMARY`. Completed-job progress invalidates an earlier
  active report once, retaining its content during refresh; errors do not cause
  an automatic retry loop. Every outcome shares the bounded report admission.

Caches retain up to four reading views, eight run details, four output
neighborhoods per view and sixteen check reports. Ancestor context has a 16 MiB
budget; acquisition keeps the existing 480 MiB raw ceiling and cancellation/time
bounds. Limits are visible, not represented as successful EOF or complete data.

## Release qualification — 2026-10-17 PDT

- Independent frozen-source gates: **310 passed, 0 failed, 2 ignored** (300
  library, 4 CLI, 2 coverage, 4 contract tests). The ignored tests are explicit
  release-only measurements. Formatting, locked/offline all-target Clippy with
  `-D warnings`, and diff checking passed. The 90-file source/test/example
  manifest was unchanged throughout the run:
  `f7f78250c6ea54603b83d776c169c46b5462ebccbdbd2d0e9d0dd81df94996e3`.
- Release binary and benchmark example built successfully. All four real PTY
  smoke groups passed, including exact reply targets, persistence conflicts,
  restart and terminal restoration. Complete contextual titles are checked after
  an actual resize/repaint, not inferred by stripping incremental cursor output.
- Native Alacritty checks covered the run/attempt/job tree, selected-job Markdown
  table, folded/expanded output, End/FOLLOW, wheel pause and visible EOF. At
  **55 × 12** (`stty` verified), the followed output's EOF boundary remained
  visible. Light/dark UI captures and contextual composition checks are retained
  with the Project evidence.

Release measurements, real TestBackend at 120 × 36, offline synthetic fixtures:

| Measurement | Plain (8,000 lines) | Grouped (7,998 lines) |
|---|---:|---:|
| First projection + draw | 16.59 ms | 4.56 ms |
| Cached scroll + draw p50 / p95 / p99, 1,000 frames | 221.8 / 231.4 / 247.6 µs | 238.9 / 248.7 / 271.1 µs |
| Warm cached CI reopen + frame p50 / p95, 100 samples | 221.2 / 231.3 µs | 236.0 / 244.0 µs |
| CI entry from cached PR Summary, demo metadata + first frame | 1.84 ms | 0.93 ms |

The last row is not remote GitHub latency or a cold-network measurement, and the
two different fixtures are not a before/after performance comparison. Evidence:
Project `evidence/032-033-FINAL-acceptance-gates.log`, matching before/after
manifests, `032-033-release.log`, `032-033-pty.log`, and `032-bench-*.log`.

## Qualification limits

These are bounded snapshot reads with explicit refresh/follow intent, not a
guarantee of live streaming from every Actions backend. Malformed or unsupported
group structure may stop forward retention conservatively rather than invent
ancestry. An unavailable or null Checks report says nothing about whether that
job produced a runtime step summary. No runtime-summary web adapter, Air-specific
comparison, million-line latency qualification, or live write was added here.
