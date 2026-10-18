# CI logs and opening latency: diagnosis

Investigated October 18, 2026 UTC (October 17 PDT).
Runtime source: `57a9399b020ecc7b86f7f29d3a8e87b82858d358`; the UX-contract
commit `8978d2f03e94debc78c8e281fab2e164de2b7f30` changes documentation only.
The prior source manifest still verifies. This document records findings,
**not implemented fixes or a claim that the current UX is acceptable**.

## Verdict

- Per-step output failure is reproduced through the production reader. Its
  documented endpoint returns 404 in the observed transport, and the currently
  downloaded fallback archive has no numbered step members. The app stops instead
  of automatically continuing with readable, correctly labeled job output.
- `start-action` / `end-action` are real structured markers in the captured log,
  but the parser does not handle them. They are not equivalent to REST job steps.
- CI loading is asynchronous, but not progressively delivered. Reopening CI
  discards usable detail and repeats a serial request chain. The measured
  data-readiness delay is consistent with the reported 1–2 seconds; the composed
  first-paint probe did not reproduce a seconds-long UI-thread stall.
- Summary is prefetched while reading a PR. Selected-run detail, job output,
  and the next log segment are not.

## 1. Per-step failure

The owned fixture is run `39088594125`, attempt `1`, job `117560274889`,
head `cda52d2b9e5bd6235e65f445303a7519b5c7a8b1`.

The production `GitHub::ci_step_window(job, 1, 0, head)` failed after **3.144 s**
with the same “Step output unavailable or ambiguous in archive” message.
The path is:

1. Validate the exact job/run/attempt/head through the job metadata endpoint.
2. Try `/actions/jobs/{job}/steps/{position}/logs`: observed 404.
3. Re-read attempt metadata, jobs, and attempt metadata again.
4. Download the frozen-attempt archive.
5. Require exactly one `<job>/<actual-step-number>_*.txt` member.
6. Return an error when that member is absent; no automatic job-log fallback.

This failing case incurs six serial API operations, including redirecting
downloads. It is not an access-denial diagnosis: 404 alone does not establish
the reason for unavailability.

The endpoint path and zero-based position match the
[official step-log contract](https://docs.github.com/en/rest/actions/workflow-jobs?apiVersion=2026-03-10).
That does **not** establish that the endpoint works in the deployed transport.
Qualification had already observed failure; exposing this as a primary click path
with a manual workaround was an implementation/delivery mistake.

A controlled owned-repository comparison found the same **27,753-byte, two-member
ZIP** for both latest-run and frozen-attempt routes, with the default version,
explicit `2022-11-28`, and explicit `2026-03-10`. The members were `0_rust.txt`
and `rust/system.txt`. Omitting `--include`, explicitly accepting JSON, using a
leading slash, and plain `gh api` also did not restore step files.
An earlier retained archive really contains 13 members, including steps
`1–9,18,19`; why that earlier response differs remains unresolved. API-version
selection is therefore not a supported explanation or a demonstrated fix.

The public FlashInfer target's log remains unqualified end to end: the earlier
unauthenticated read returned 403, and no authenticated escalation was attempted.
The findings above reproduce the failure on the owned repository; they do not
prove every repository or step endpoint fails.

## 2. Unparsed log markers

The retained whole-job log contains 12 matched pairs with shapes:

```text
##[start-action display=<title>;id=<opaque ID>]
##[end-action id=<same ID>;outcome=<value>;conclusion=<value>;duration_ms=<value>]
```

Examples of display titles are `Parse toolchain version` and `Set $CARGO_HOME`.
All 12 pairs also occur inside the earlier archive's
`rust/3_Run dtolnay_rust-toolchain@stable.txt`. They describe nested activity
within that step, not the eleven REST step boundaries.
After timestamp and ANSI removal, this capture has four leading marker families:
30 `group`, 30 `endgroup`, 12 `start-action`, and 12 `end-action`; no other leading
families were found.

The parser recognizes only `##[group]` / `##[endgroup]` and their `::group::`
authoring equivalents. It strips terminal controls but does not interpret the
additional structured markers. These should become readable nested display
groups with paired identities and safe malformed-input handling, not inferred
REST steps or arbitrary executed terminal commands.

## 3. Opening latency: source trace

### Known run

```text
open_ci
  clear view
  select_run -> clear detail/log, queue Detail
  worker: attempt GET -> jobs page(s) GET -> attempt GET
  deliver one complete Detail
  render jobs and step metadata
```

- One jobs page means **three serial requests**; the bounded maximum is five.
- The jobs response already includes steps. There is no per-step metadata N+1
  query in this opening path.
- `open_ci` clears `view` before `select_run`, defeating the same-run fast path.
  Leaving and reopening therefore does not reuse the prior Detail.

### Unknown run

Summary first reads runs, check runs, and legacy statuses sequentially. If it
finds an Actions run, Detail then loads. With one page per feed this is **six serial requests** before
jobs are ready (bounded maximum fourteen). Opening while the initial Summary
is pending can also cancel and restart that useful read.

### Delivery and scheduling

- The worker publishes one completed Summary/Detail, not individual feeds or
  pages. Background execution is not progressive display.
- Background Summary acquisition starts in the PR view; Detail is gated on the
  CI view, and output on explicit expansion. Scrolling schedules no next segment.
- Worker replacement synchronously cancels/joins the old worker before the next
  draw. That is a possible blocking boundary, but the measured preemption below
  did not explain the seconds-long wait.
- Completion does not wake the terminal event poll, whose usual cadence is
  50 ms. This can add latency, but cannot by itself explain a 1–2-second wait.
- “Loading next window…” is inserted above retained output. At the current
  output tail that line can be offscreen, exactly where the user needs a cue.

## 4. Measurements and proof scope

### Production reader

The probe links the existing slice029 release library and calls the real
`GitHub::ci_detail` and `GitHub::ci_summary` through the configured managed
`gh` transport. It prints only timing/count/error summaries, not raw logs or
redirect URLs. Calls were sequential; no reviewer network probe ran concurrently.

| Sample | Detail, one job / eleven steps | Summary, one run / one check |
|---|---:|---:|
| 1 | 2.104 s | 1.831 s |
| 2 | 1.583 s | 1.677 s |
| 3 | 1.500 s | 1.724 s |

All six high-level reader invocations completed without warnings. These are
end-to-end reader-call durations, each including multiple HTTP operations, not a
claimed stable benchmark distribution or a measurement on the user's machine.

### Composed opening and reentry

A second probe uses the real App, CI Worker and Ratatui TestBackend (120×36),
with fixture PR metadata and live owned-repository CI reads. It starts with a
loaded Summary, opens CI, drives/draws every 50 ms, exits with the real Escape
handler, then reopens the same run. It creates no PR API, local Git or publication
worker. The preemption case has an already-loaded Summary and starts a background
Summary refresh 50 ms before opening the known run; it does not measure the
unknown-run, initial-Summary-then-Detail path.

| Case | Open call to first draw | Detail visible | Longest worker drive |
|---|---:|---:|---:|
| First opening | 0.598 ms | 1.661 s | 0.024 ms |
| Reopen same run | 0.205 ms | 1.865 s | 0.021 ms |
| Reopen again | 0.216 ms | 1.817 s | 0.028 ms |
| Preempt Summary refresh (known run) | 2.711 ms | 1.819 s | 2.434 ms |

The assertion that Detail is discarded on each reentry passed. The distinction
matters: the placeholder can paint quickly while meaningful CI content still
takes nearly two seconds. This is a composed component probe, **not** a native
terminal key-to-pixel measurement or a reproduction of the user's full PR.

Probe sources/output are preserved in the Project's `evidence/030-*-probe.*`
files. The source-only independent review and transport probes did not change
production code. The earlier all-target test gates were not rerun or relabeled
as UX acceptance for this documentation-only investigation.

## 5. Required correction order

Follow [the UX contract](../spec/007-ux-principles.md), rather than adding another
transport mode:

1. Reuse exact-identity cached detail and useful in-flight work; prefetch the
   likely selected run's detail, not every run.
2. Overlap independent reads and publish qualified metadata incrementally,
   preserving identity checks and the reader's current position.
3. Make fallback automatic. If only job-wide output is obtainable, show it
   without a second navigation task and label its scope accurately; do not
   manufacture selected-step output.
4. Interpret supported structured markers as readable nested content.
5. Make logs continuous: prefetch at least the next segment, fetch through
   ordinary scrolling, and put loading/error/confirmed-end cues at the boundary.
6. Keep runs in the sidebar tree and remove irrelevant width/paging chrome.

Acceptance must include cold opening, repeat opening, entry during an in-flight
Summary, failed step retrieval with automatic fallback, a real fetch boundary,
and markers split across transport segments. A fast cached-scroll benchmark does
not cover these journeys.

## Source map

- [Opening and read selection](https://github.com/abcdabcd987/ght/blob/57a9399b020ecc7b86f7f29d3a8e87b82858d358/src/app/ci.rs#L47-L79)
- [Detail invalidation](https://github.com/abcdabcd987/ght/blob/57a9399b020ecc7b86f7f29d3a8e87b82858d358/src/ci.rs#L516-L531)
- [Summary and Detail REST reads](https://github.com/abcdabcd987/ght/blob/57a9399b020ecc7b86f7f29d3a8e87b82858d358/src/github/ci.rs#L103-L377)
- [Worker ownership, joining and one-shot delivery](https://github.com/abcdabcd987/ght/blob/57a9399b020ecc7b86f7f29d3a8e87b82858d358/src/ci_worker.rs#L36-L98)
- [Step acquisition and archive fallback](https://github.com/abcdabcd987/ght/blob/57a9399b020ecc7b86f7f29d3a8e87b82858d358/src/github/ci_logs.rs#L402-L650)
- [Marker parser](https://github.com/abcdabcd987/ght/blob/57a9399b020ecc7b86f7f29d3a8e87b82858d358/src/ci.rs#L330-L368)
