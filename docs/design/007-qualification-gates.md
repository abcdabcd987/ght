# Long-term qualification gates

> Imported from Project Files `design/architecture.md`, lines 485–509 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Qualification gates and delivery order

Every gate below is still pending. Prefer a thin vertical slice in both hosts over completing the entire native implementation before discovering a browser-incompatible boundary.

| Gate | Experiment | Pass evidence |
|---|---|---|
| Portable core | Build and run representative workflows natively and as browser WASM with no native effect dependencies | Exact target/lockfile and working browser behavior, not compilation alone |
| Dual renderer | Same fixtures/actions through native and DOM shells; compare Ratzilla if useful | Equivalent copy/review/settings outcomes, permanent chrome, IME/paste/focus/zoom, accessible controls |
| Native lifecycle | Real supported terminals and OSes, mouse/clipboard/images, resize, error exit | Correct terminal restoration and capability behavior |
| Concurrent repository opening | Cold small and Linux-scale repositories with foreground API access and automatic background preparation | First useful content does not wait for clone/fetch; configured small-repository full clones and bounded large-repository plans start without per-visit opt-in |
| Adaptive native Git | Compare API-only baseline, background full clone for small repos, and selected-ref partial/shallow/deepen paths for large ones | Cold/warm latency, time to useful local coverage, bytes/metadata cost, merge-base correctness, filter refusal handling, and incremental reuse |
| Multi-source handoff | API-first, Git-first, both in flight, failure, stale head, cancellation, and second visit before/after preparation | Exact-revision fidelity, unchanged anchors/drafts, cached API reuse, no redundant queued request, no reads from incomplete packs |
| Background interference and rate budgets | Saturate network/CPU/disk during reading and draft saves; simulate primary/secondary API throttling | Bounded foreground p95/p99 regression, safe pause/cancel, quota reserved for foreground needs, decreasing requests as local coverage grows |
| Large PR completeness | Truncated file lists, missing patches, huge files, renames, binaries, diverged branches | Honest coverage and a qualified completion route in each host |
| Browser preparation | Foreground Fetch/content cache plus background worker/filesystem/Git transport on small, then Linux-scale fixtures | Actual browser-local reuse; qualified full/bounded strategies, pack/decompression memory, filter support, quota/cancel/restart behavior; server-cache benefits reported separately |
| Million-line document | Many files, one huge file, long lines, wrap/resize, source selection, dynamic inline blocks | Separate preparation and p50/p95/p99 interaction latency; source correctness and peak/steady memory |
| Persistence | Real stores; normal restart, killed worker/tab/process, disk/quota full, migration failure, stale acknowledgement | Only committed edit revisions show Saved; drafts survive app cache deletion; no silent reset |
| Multi-instance ownership | Two native processes/tabs, handoff, owner termination, stale save | No unacknowledged overwrite, clear second-writer policy |
| Config and onboarding | Empty/invalid files, UI/file round trip, external edit, native settings imported on web, denied storage, preparation disabled/paused | One effective configuration, minimal overrides, no destructive conflict, no setup wait, policy-respecting preparation when a repository opens |
| Root migration | Unwritable destination, cross-filesystem copy failure, interruption, active readers | Old state remains recoverable and cleanup remains ownership-safe |
| Security and auth | Approved test repository; private access, redirects, hostile paths/prose/logs, expired authorization | No secret leakage, arbitrary proxying, repository code execution, or cross-account cache access |
| Review and CI | Explicitly authorized review sandbox and real running CI job | Anchor correctness, unknown-outcome recovery, actual provider live-log capability |

Recommended order: portable document/action/config core and two minimal renderers; a read-only slice combining immediate API/cache access with automatic background preparation and same-revision handoff; independent durable drafts; then qualified publication and complete-large-diff paths. Run browser Git, auth/gateway, and CI feasibility early because they can expose product blockers; optional worktree materialization must not block ordinary reading, and an incomplete browser preparation adapter must remain an explicit delivery gap rather than silently redefining the UX.
