# Async local Git reading

Status: implemented and qualified on Linux, October 17, 2026.

## Done

- API description/diff/discussion remain usable while one owned Git worker
  prepares exact objects in a private, host/account/repository-scoped bare cache.
- Recover omitted textual API patches without changing existing API source,
  drafts, source selection or viewport. Keep unsupported content explicit.
- Open expanded context/full-file comparisons; search the PR head repository
  (including unchanged files); open results at their exact source line.
- Explicitly save a local "reviewed through this head" checkpoint and inspect the
  old-head → current-head diff. Never equate this with publishing a GitHub review.
- Persistent status-bar Git activity, progress and failures, separately from
  operational/draft errors. Cancellation and stale responses are tested.
- Real tiny Git repositories, composed renderer/app tests, a public stress PR,
  release/PTY/native visual qualification and independent review before push.

## Boundaries and decisions

- One system-Git adapter and one owned serial worker; no async framework.
  Bounded requests, cancellation on snapshot replacement/exit, no checkout,
  hooks, external diff/textconv, submodule or LFS materialization.
- Authoritative API merge-base evidence for exact base/head, never infer a
  merge base from a depth-one history. Fetch selected commits/trees with a
  blobless shallow fetch, then explicit missing-blob batches. Local reads
  disable lazy fetching. Search explicitly prepares the head's blobs.
- Cache is disposable and separate from durable drafts/checkpoints. It is not
  a clone of every listed PR. No mutation of any user's working tree.
- Limits are explicit: command timeout, output/file/row bounds, bounded search
  results and a cache disk budget. Reaching limits preserves API reading.
- API lines remain the only qualified inline-publication coordinates. Recovered
  patches and auxiliary local views are readable but cannot silently enlarge
  review eligibility. Domain request validation enforces this, not just UI.
- Expanded/context and repository-result views are read-only auxiliary views.
  Closing restores the original PR reading position. Local checkpoints retain
  their object references; a rebase comparison is a net old-head/new-head diff,
  not semantic range-diff or automatic draft reanchoring.
- Git progress occupies its own bounded footer row and full diagnostics; it
  never replaces save/send/export errors. No invented percentage.

## Qualification

### Gates and composed behavior

- **117 passing tests:** 108 library, 3 CLI, 2 coverage-composition and 4
  review-contract tests. Offline all-target Clippy with warnings denied,
  formatting, whitespace checks and the release all-target build pass.
- The real PTY smoke passes, including terminal restoration, menus, diagnostics,
  source-bound drafts, resize and the demo publication guard.
- Independent workflow and safety reviewers passed the full 115-test snapshot;
  both then passed the added selected-landmark/empty-split-half regressions and
  real queued-completion cancellation test. The final owner run includes all 117.
- Real filter-enabled Git fixtures prove a blob is genuinely absent after
  shallow preparation, then acquired explicitly despite retained commit refs.
  Explicit-object fetches use `fetch.negotiationAlgorithm=noop`; otherwise
  negotiation can treat the promisor commit as proof its missing blobs exist.
- Tests compose parser, Git, worker, app and renderer: count/source qualification,
  local-publication rejection (including `Local` without explicit authority),
  stale snapshot/query/revision/projection rejection, failed-save/editor
  preservation, exact LEFT/RIGHT context selection, neutral search-hit source,
  checkpoint persistence and base-only change disclosure.
- Real process/filesystem tests cover cancellation, hostile inherited config,
  tampered cache/common-directory redirection, short-command disk-budget checks,
  repeated-blob aggregate result budgets and non-materialized symlinks/gitlinks.
  Restarting the same snapshot discards already-queued old-epoch results as well
  as old progress writers.

Native Alacritty inspection used the captured public PR with the production Git
worker and driver, not a simulated diff: API reading during preparation,
pause/resume, automatic recovery with the selected file landmark retained,
30-line/full-file expansion, readonly action rejection, repository hits opening
at their line, Esc returning through results to the original source, and explicit
checkpoint save/comparison. Final screenshots were checked for clipping,
contrast and truthful local-view hints. No live review was published.

### Exact public stress case

[FlashInfer #6584](https://github.com/flashinfer-ai/flashinfer/pull/6584):

- Head: `449979909b17b6c3b1ca82da9ac85ba2f701bd7c`
- API base: `8dad2adc7fb11260230ac14795e179350d79a251`
- Public compare merge base: `6eb3221c969fc681f64bf5b04a34e534abd427e9`
- 518 files: 491 supplied API patches, 19 missing changed-file patches, and
  8 zero-text-change rename metadata entries.
- **All 19 missing text patches recovered**, representing +94,807 / −2,219
  lines: 97,026 changed lines previously unavailable. The 8 rename entries
  remain metadata; this result does not assert byte equality for those files.
- Final all-files split projection: **129,587 rows**. API-backed comment
  authority remains unchanged after recovery.

The checked-in `local_stress` harness uses captured API responses and seeds the
independently verified comparison identity; acquisition then uses real public
HTTPS Git, the production owned worker/event driver, and the real app/renderer.
These measurements include Git acquisition but exclude live API metadata/account
reads and the compare-endpoint request. API publication is disabled in the harness.

Release build, Git 2.53.0, Linux, Ratatui TestBackend 160×48:

| Final-build run | Recovery ready | Draw mean / max | Maximum Git-driver UI work | Cache bytes |
|---|---:|---:|---:|---:|
| Empty cache | 9.12 s | 1.123 / 2.236 ms | 79.335 ms | 4,493,019 |
| Warm cache, including prior head search | 3.76 s | 1.117 / 1.842 ms | 47.453 ms | 43,807,555 |

Both runs recovered 19/19 patches with zero unavailable changed-file patches.
An earlier synchronous-projection run stalled for 459 ms when accepting recovery.
Moving the shared document projection onto the Git worker removes that particular
large build from acceptance; installing/dropping rows still costs time. The final
47–79 ms measurements are not a hard bound or a claim of zero UI stalls.

The first whole-head search also needs blobs unrelated to the PR diff. In the
profiling run it took **48.66 s** to prepare/search for `SM107_TMEM` (zero matches,
not limited). With that head cached, the final build found **22** literal
`packaging.version` hits in **0.84 s**, not limited. Native inspection opened
`build_backend.py:778` as neutral read-only source, not an added-file diff.

### Remaining limits

- A changed presentation generation falls back to synchronous current-state
  projection. Large auxiliary views, later reflow/layout changes, and row
  disposal also remain in-memory UI work. No million-line or universal latency
  qualification is claimed.
- Search prepares regular head-file blobs and excludes binary/submodule content.
  It is not a persistent index; capped, failed or canceled work is not complete
  zero-match evidence.
- Since-checkpoint means an explicit **local** saved head → current head, not
  changes since a GitHub review event. Saving/sending/opening a review does not
  implicitly advance the checkpoint. Unsupported binary/symlink/gitlink/oversized
  content currently fails the entire since-comparison explicitly.
- The 2 GiB cache threshold is observed before/after commands and periodically,
  not a byte-exact transfer ceiling. Decoded recovery/since payloads have separate
  200,000-row/64 MiB limits. There is no automatic cache eviction.
- Local/expanded source cannot create new GitHub inline-comment authority.
  Live publication, Enterprise, macOS/Windows/SSH/tmux and arbitrary historical
  merged comparisons remain unqualified.
