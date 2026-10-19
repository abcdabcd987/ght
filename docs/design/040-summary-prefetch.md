# Opt-in runtime summary prefetch

## Contract

The one-page cookie consent now offers **y — on demand** and **Y — + prefetch**,
both with keyboard and mouse controls. Enter does not approve. The original
repository/account/source/profile grant gains an explicit read mode; a worker
checks that automatic requests have Prefetch permission before handling credentials.
Environment input still requires consent.

Approval reads the current run. With **Y**, visiting another run or its job logs
prefetches that run's summaries once its complete, attempt-verified job list is
available. It does not enumerate additional runs or poll summary endpoints.
Results stay job-level Markdown snapshots, not live logs or per-step summaries.
The run Summary displays the result; a job-view status directs the reader there.

**S** opens settings from Summary or job logs. **y** replaces the permission with
on-demand mode; **Y** explicitly renews the prefetch budget; **x** revokes permission
and cancels pending work. **Ctrl+g** cancels the current read, not the entire grant.
No setting, permission, cookie or snapshot is written to the preference store.

## Bounded state and identity

- One existing isolated worker handles both explicit and automatic requests.
  No concurrent cookie imports or new transport path.
- Eight session-only content snapshots, each subject to the existing 4 MiB
  total-Markdown reader bound. Current displayed content may hold one additional
  copy. Credentials and browser-store copies are not part of this cache.
- A separate history retains up to 64 run/attempt/head/account visits. UI
  generation changes and content eviction do not retry failed or cancelled reads.
  At 64 distinct visits, prefetch pauses until explicitly renewed. Manual `s`
  reads still work. An evicted snapshot explains how to read again.
- A snapshot retains its original Target. Reuse requires matching run, attempt,
  account, head and the complete job/check/name list. A changed job list explains
  that the snapshot is stale rather than silently relabeling it.
- Active requests retain full Context and serial identity. Real selection,
  account, head, generation or job-list changes cancel stale work; late replies
  cannot update another view.
- Routine incomplete metadata refresh is not selection loss. The last validated
  display target can remain only while the exact selection and full Context
  still match. Already-authorized work may finish, but new imports wait for
  complete verified metadata. Settings/revocation remain reachable during this wait.

## Reading behavior

Prefetch never changes the selected job, focus, folds or scroll position.
Snapshot statuses remain below cached Markdown, with the existing surviving-text
viewport anchor. Job titles retain FOLLOW/PAUSED before compact cookie controls.
Both approval keys require the complete disclosure and authored footer to fit;
ordinary 80×24 layouts include all platform candidates on one page.

## Verification scope

Regression coverage includes both consent modes, mouse `Y`, downgrade and revoke,
job-view prefetch without `s`, generation-stable history, LRU eviction, 64-visit
pause/renewal, frozen snapshot provenance, changed job membership, partial-detail
readiness, settings during refresh, and a forged automatic request under an
on-demand grant. The real PTY smoke exercises uppercase `Y`, subsequent settings,
lowercase `y` downgrade and revocation with synthetic input and demo effect guards.

Automated tests do not read personal cookies or native keys. The previously
user-confirmed Comet/macOS import establishes that import on one installation;
it is not a new live prefetch, all-browser, or live-streaming qualification.

Local gate result: formatting and warning-free Clippy passed; all-target Rust
tests passed **387 tests with two existing ignored benchmarks**; the optimized
release built successfully; all four repository PTY smoke groups passed.
These are Linux sandbox results, not new native macOS-import evidence.

## Separate live-log research

Summary prefetch retains the existing `github.com` HTTPS GET-only boundary.
The shipped GitHub frontend's live-log protocols are being investigated
separately. They are not enabled by `Y`, and any socket or session-refresh POST
needs its own disclosed permission and runtime qualification.
