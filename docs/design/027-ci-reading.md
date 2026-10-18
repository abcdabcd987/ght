# CI status and run reading

Status: implemented and qualified, October 17, 2026.

## Requested experience

CI follows the PR description and precedes Changes. Its sidebar tree defaults
to failures; expanding it shows all checks with status color and text/glyphs.
Opening CI presents a GitHub-like Summary and job/step/log view, with switching
between runs and attempts and a visibly pausable follow mode.

This is read-only: no rerun, cancellation, workflow execution, artifact execution,
publication, or new persistence. Review/reply drafts remain independent.

## Evidence and honest limits

The supported Actions APIs return runs, attempt-specific jobs, steps, and
downloadable job logs. They do not promise live console streaming. This slice
polls live status/steps and reads logs when available, labeled accordingly.
It never animates old log data as a live stream.

Failed checks/jobs are not failed test cases. Counts are explicitly **failed
checks**, and unknown test totals are not zero. Generic log regexes and annotation
counts cannot supply test totals. GitHub's uploaded `GITHUB_STEP_SUMMARY` is not
exposed by the inspected Actions read APIs; the Summary is assembled from run,
job, step, and separately labeled check output metadata.

The managed GitHub transport's historical jobs-endpoint 404 did not reproduce
in fresh read-only probes. Completed job logs were available. gh 2.99 requires
explicit escape-sequence permission for raw logs captured into a child pipe;
the application must strip terminal controls before any rendering.

Sources:
- https://docs.github.com/en/rest/actions/workflow-runs
- https://docs.github.com/en/rest/actions/workflow-jobs
- https://docs.github.com/en/rest/checks/runs
- https://docs.github.com/en/rest/commits/statuses
- https://cli.github.com/manual/gh_api

## Ownership and boundaries

- `ci`: typed status/check/run/attempt/job/step values, bounded sanitized logs,
  ephemeral read-view state and semantic input. No terminal geometry or network.
- `github/ci`: fixed read-only API paths, pagination, exact revision/attempt
  validation, external checks/legacy statuses and Actions correlation.
- `ci_worker`: one independent cancellable read lane, keyed by PR/head/base and
  request identity. No use of the review publication `busy` flag.
- `App`: installs only matching CI replies, preserves typed source/sidebar
  landmarks, opens/closes the read view without changing drafts or source side.
- `ui/ci`: status tree, Summary/job panels, bounded line-numbered log windows,
  explicit follow/paused/unavailable states. CI owns input while open.

PR status includes latest checks for the exact loaded head; this does not prove
required-check policy, mergeability, or which ref a workflow executed. Empty
legacy contexts do not inherit the combined endpoint's default `pending`.
External checks remain distinct; Actions job and check representations are not
double-counted. Unknown outcomes never become green.

The run switcher initially lists runs associated with the current head and their
attempts, labeled as that scope rather than complete repository history.
An attempt is frozen before paginating its jobs. Responses must match the
selected run/attempt/job; changing selection invalidates old callbacks.

Metadata reads and logs have page/item/byte/line budgets with explicit partial
or truncation notices. Metadata is sanitized. Logs are plain text after
ANSI/OSC/control removal, never terminal programs. Signed URLs are not persisted
or used as arbitrary authenticated endpoints. Downloading/extracting ZIP
artifacts and interpreting test-report formats are outside this slice.

Polling is owned, cancellable and bounded, with slower retry after errors.
Closing CI stops detail polling; leaving the PR cancels its reads. Scrolling
away from the log tail pauses follow; End resumes. Refresh preserves selection
by stable identity rather than row number, including failure-first reordering.

## Acceptance

Functional API + real App/Ratatui tests cover pagination/duplicates/caps,
reruns during reads, wrong head/run/attempt, unknown status, external checks,
empty legacy status, partial/unavailable reads, and stale responses.
Log fixtures cover controls, Unicode, large lines, truncation, follow/pause and
resets. Composed tests cover default-failed/all tree, stable selection, run/job
switching, narrow rendering, mouse ownership, unchanged drafts, and refusal of
source/reply/publication actions. Final gates include locked/offline tests,
formatting, Clippy, release/PTY, and native visual inspection.

## Qualified scope and deliberate exclusions

- Final independent offline gates: 244 tests passed (235 library, 3 CLI,
  2 coverage, 4 review-contract), 0 failed; 2 release-only measurements ignored.
  Formatting, locked/offline all-target Clippy with warnings denied, and diff
  checks passed. The source fingerprint remained unchanged throughout the gate.
- Release build, full Linux PTY lifecycle/regression script, and native
  light/dark inspection passed. CI status text is contrast-corrected against its
  actual background while names retain normal foreground; real-renderer tests
  cover selected/unselected surfaces and horizontal clipping.
- Synthetic release measurement: 30,000 log lines at 120×36, first projection
  plus draw 10.67 ms; 1,000 cached scroll/draw frames p50 363.4 µs,
  p95 372.7 µs, p99 616.0 µs. This measures the Ratatui test backend, not remote
  log delivery, physical terminal paint, or million-line workloads.
- Main executable read-only probe on the repository's completed run
  `39086443270`, attempt 1, head `3a7dda3ebeaea6cc46163440dca40f2aaee28e6f`:
  one check, one job, eleven steps, 1,323 sanitized log lines, no truncation or
  remaining control characters. This is not live-running/rerun/matrix coverage.
- Functional API tests exercise page budgets, duplicate IDs, final frozen-route
  identity-drift refusal, canonical resource mapping, unknown/malformed statuses
  and workflow/check health disagreements. A changed response on a frozen
  attempt route is an adversarial fixture, not a claim about GitHub rerun timing.
- Composed App/store/Ratatui tests cover late responses, job-tree reorder,
  independent viewports, canonical CI plus background Git recovery, modal input,
  tiny-terminal safety, pinned partial/truncated indicators and no-op boundary
  navigation. A real owned cancellable thread and channel qualify stop/join and
  late delivery; existing native-process tests cover subprocess cleanup.
- Completed logs are cached per selection, not repeatedly fetched by status
  polling. Skipped/neutral jobs request no log; unknown states wait for qualified
  metadata. Summary does not advertise log follow mode.
- No live console stream, uploaded job-summary reader, job dependency graph,
  step-log grouping/search, annotations viewer, artifact/test-report parser,
  workflow rerun/cancel, or required-check policy. These are explicit future
  capabilities, not implied by the GitHub-like Summary/job layout.
