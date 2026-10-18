# Request completeness: original instructions, not substitutes

Status: reviewed increments 034–035; core CI source requirements still open,
October 18, 2026. Baseline `c329f026`; first increment landed as `149d37f`.

## Acceptance contract

The user's latest correction requires genuine per-step reading, not automatically
opening an all-job log, and actual runtime job summaries, not Checks output.
Earlier broad-fallback designs do not override that correction. Passing transport
tests does not complete either requested journey.

Original human instructions in this conversation, turns 2–29, were reread in full.
Independent source audits found most PR/diff/activity/review capabilities present;
the following remaining requests and concrete gaps need explicit disposition.

| Work item | Original request | Required evidence / current disposition |
|---|---|---|
| Exact per-step logs | Turns 26, 27, 29 | 035 removes the all-job card/redirect and preserves exact step scope. The supplied job still has no usable exact-step source in the verified adapters. |
| Cold/warm step latency | Turns 27, 29 | Measure the real acquisition path; retain qualified metadata/archive inventory and avoid repeating known unavailable reads. Cached-render timing is not this measurement. |
| Runtime job summary | Turns 27, 29 | Render identity-bound `GITHUB_STEP_SUMMARY` content even when Checks output is null. No qualified reader yet; Checks is not a completion substitute. |
| Active console output | Turns 24, 25 | Read a supported active source progressively; distinguish temporary boundary from final EOF and preserve pause/follow/folds. Metadata polling alone is not streaming. |
| Failed test count | Turn 24 | Count a qualified structured test report or supported final test-result format, with unknown/partial scope. Failed checks/jobs/annotations are not test cases. |
| CI button hover/click | Turn 28 | Register enabled CI-local keycaps with the same input ownership, painted geometry and stale-hit guards as other controls. |
| Expansion at selected gap | Turns 16, 17 | `o` at a late unchanged gap retains that source neighborhood in both layouts, without creating a comment anchor. |
| PR sidebar resize limit | Turn 3 | Repeated widening cannot accumulate invisible width; the first narrowing press visibly narrows, including after terminal resize. |
| Review action wording | Turns 17, 19, 28 | `s` opens Finish review; only the explicit form action is Preview. Titles, menus and status cues agree. |
| CI read-error ownership | Loading/refresh contract | A successful read clears only its own error, and a successful Summary clears its own prior error. |

## Implemented and qualified in this increment

- CI title/footer keycaps now have actual hover and click targets. Painted CI
  identity, selection, focus and scroll positions guard stale hits. Disabled or
  clipped controls are not registered; a content toggle cannot operate on the
  sidebar tree. Help works from CI and owns its keys/mouse until dismissed.
- Both context-expansion hops preserve a selected unchanged gap's display-only
  coordinates, including expanded → full file, without granting comment authority.
- PR sidebar resizing starts from the actual visible width, so widening beyond
  the terminal cap cannot create ineffective narrowing keypresses.
- Review titles, menus and status cues consistently describe the Finish form,
  rather than promising an immediate frozen preview.
- Terminal CI success clears its own error only. Automatic initial-run,
  requested-job and check→job resolution preserve unrelated read failures.
- Terminal, warning-free attempt metadata with known terminal child jobs is
  reused by log acquisition. A missing step member no longer discards a valid
  archive needed by another step. Successful timestamp-origin probes are reused;
  failed probes remain retryable. Context changes invalidate the cache.
- Follow-up [035](035-step-selection-contract.md) removes the all-job card,
  automatic broader acquisition and selection redirection. A missing step remains
  locally unavailable with its own clickable retry. Retry refreshes an unavailable
  initial source without discarding historical segment boundaries; End cannot
  silently follow another step.

Latest qualification: 324 tests passed (314 library, 4 CLI, 2 coverage, 4 contract);
2 release-only measurements intentionally ignored. Formatting, all-target
Clippy with `-D warnings`, diff check, release build and all four PTY smoke
groups passed. Three independent source reviewers found no remaining blocker
within these bounded changes; they did not certify the open capabilities below.
The 93-file source/test manifest remained unchanged throughout the 035 final gate:
`7c4ca436407115e1256f8c7d8485d0fc9a27fee962696b470afeea7d7695c4e7`.
Native terminal inspection confirmed step-local folding/reopening, absence of an
all-job card, and CI toggle hover/click. Help ownership was qualified in 034.
The screenshot uses offline demo data, not the user's real job.

## Still open — not satisfied by this increment

This section records the 034/035 boundary. The supplied completed-job reading
limitation is subsequently addressed by the labeled reconstruction in
[036](036-reconstructed-steps-and-progress.md); the other three requirements
remain separate.

1. **Actual per-step retrieval for the supplied job:** its verified sources still
   do not provide exact step bytes. The UI now preserves the selected step and
   reports unavailable; it no longer substitutes job-wide bytes. Correcting that
   interaction is not recovery of missing step boundaries.
2. **Runtime job summaries:** no qualified runtime-summary reader has been added.
   Empty Checks output is not evidence that runtime summaries are absent.
3. **Active console streaming:** active console retrieval remains unqualified and
   unimplemented; status polling and following completed snapshots are not it.
4. **Failed-test counts:** no identity-bearing test-report reader has been added.
   Aggregate libtest summaries cannot establish unique failed-test identities or
   deduplicate retries; failed checks/jobs are not substitutes.

The user subsequently authorized read-only Comet inspection. All eleven emitted
step routes returned readable content, independently establishing the oracle for
036. No browser credentials, cookies or signed URLs were exported. Ordinary API
access also works, but both CLI and direct HTTP probes returned 404 for the
selective step route; this is not just a CLI failure.

## Live evidence collected before implementation

For `abcdabcd987/ght`, run `39100012199`, attempt 1, job `117594181688`,
head `6955dcd04a4125349dba1031f424a983dd9e3924`:

- Step 8 has zero-based position 7. The documented selective endpoint returns
  HTTP 404 with both tested API versions; that is not proof of universal API
  nonexistence.
- The 29,474-byte attempt archive contains only `0_rust.txt` (121,646 decoded
  bytes) and `rust/system.txt` (568 bytes), not individual step members.
- All three Checks output fields are null. This establishes neither presence
  nor absence of runtime summary content.
- The pinned workflow has no explicit runtime-summary writer. Third-party
  actions prevent treating that source observation as proof of runtime absence.
- The original acquisition probe took 4.640 seconds across seven serial
  requests. This measured acquisition, not the user's click-to-paint latency.
- After the cache changes, a live probe drove the real Worker, App, painted
  mouse geometry and TestBackend for that same job: step 8 click→render took
  3,537.9 ms; a subsequent step 6 click took 452.1 ms. Both still resolved to
  **job-wide** output. These are individual network observations, not percentile
  benchmarks, and do not close either latency acceptance or per-step reading.
- After 035, the same real click journey reported unavailable in 1,808.8 ms for
  step 8 and 659.0 ms for step 6. Both retained their exact selected/open step,
  admitted no Job output and painted no all-job card. These are times to a
  truthful error, not successful output-loading performance.

Do not infer exact REST-step identity from generic groups, name matches or
second-resolution timestamps alone. Do not extract browser credentials, forge
runner authorization, or change workflow permissions to bypass source limits.

## Delivery gates

Parent implements; reviewers independently inspect. Tests use real inexpensive
components, separate Rust test files, exact identity/negative cases and composed
user journeys. Finish with formatting, all targets, Clippy, release/PTY/native
checks and actual authorized-source evidence where the capability depends on it.
Unqualified or access-blocked items remain explicitly open; no blanket completion
claim and no PR. Land reviewed increments directly on `master`.
