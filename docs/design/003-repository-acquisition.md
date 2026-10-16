# Asynchronous repository acquisition

> Imported from Project Files `design/architecture.md`, lines 207–310 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Repository access at large scale

### Policy

Opening a repository starts two cooperating activities: serve requested content immediately from the best ready source, and automatically prepare useful local Git/content coverage in the background. A repository being known, a revision being known, an object being available, and a comparison being complete remain distinct facts; the UI must never wait for a global “clone complete” flag before showing available content.

- **First useful display:** Prefer matching memory, content-cache, and ready local Git data. For a miss, use API metadata/tree/blob access without waiting for preparation; an API request is not required when the exact local resource is already available.
- **Default background preparation:** Opening a repository or PR schedules one shared preparation job for that repository/access context. This does not require an offline request, an API failure, or a separate opt-in on each visit; configured pause, resource, and network policies still apply.
- **Cache API results too:** Publish validated API-fetched blobs or other immutable content into the local content store immediately. Reopening a file should not need another download just because the Git repository is still preparing.
- **Immutable identity:** Resolve moving branch and PR references to exact commits. Cache code by access context, repository, object identity, and derivation version; include comparison semantics in diff identities.
- **Lazy traversal:** List directories on demand, retain coverage, and avoid an up-front recursive tree or repository-wide index as the opening gate.
- **Foreground first:** Visible content, interaction, and draft saves outrank background acquisition and preview speculation. Bound network use, CPU, requests, workers, memory, disk I/O, storage, and temporary amplification rather than merely the number of PRs.
- **Adaptive scope:** A full small-repository clone is permitted. Large or unknown repositories begin with a bounded plan; do not turn brief previews into clones of every listed repository, unrestricted mirrors, automatic submodule/LFS expansion, or one checkout per PR.
- **Identity-safe enrichment:** Local or remote completion can fill the same snapshot without resetting anchors. A newer head is a new snapshot, not a replacement for the old review.
- **Independent collaboration:** Local objects do not replace GitHub access for descriptions, threads, review mutations, issue state, or CI.
- **Partial success:** Preserve usable content on a failed source. Return explicit unavailable/partial/error states instead of inventing empty files.

### Foreground and background coordination

Use one source-neutral read contract and one readiness catalogue, not separate API and Git workflows with independent correctness rules. Background preparation expands the sources that can satisfy later reads; it must not continually replace already-rendered equivalent content just to advertise that Git is ready.

| Event or state | Foreground action | Background action |
|---|---|---|
| Exact content already in memory or the local content store | Return it without a code-content network request | Prepare other useful coverage or refresh moving metadata according to its policy |
| Exact Git objects are safely readable locally | Read them through the local adapter and populate derived caches as useful | Fetch missing selected revisions/objects, not a replacement clone |
| Requested content is absent locally | Fetch the pinned resource through the API without waiting for the repository job | Continue or reprioritize preparation toward the active comparison and nearby content |
| API content arrives before Git preparation | Display and cache it immediately | Record acquired coverage and avoid duplicate targeted object fetches where feasible |
| Matching local content arrives before a queued API request starts | Satisfy the request locally and remove the redundant queued request | Continue useful missing coverage |
| Both sources are already in flight | Accept the first valid result for the exact identity; cancel avoidable work where safe | Reuse any remaining valid completion without changing the displayed revision or content |
| Git preparation fails, is paused, or hits a budget | Keep available content and API acquisition usable, with the limitation visible | Retain verified completed state; retry or resume safely under policy |

- **No all-source race by default:** Deduplicate by access context, repository, immutable resource/comparison, and derivation policy. Do not launch API and individual Git fetches for every read merely to race them; overlap between a foreground request and an already-running bulk clone is allowed and should be measured.
- **Ready means readable now:** A directory, advertised object ID, or pending promisor object is not a ready local source. Configure local-availability probes/read paths to avoid unbudgeted hidden network work, and surface a missing object to the coordinator.
- **Safe publication:** Expose only verified objects or snapshots from completed safe acquisition boundaries. Do not read a half-written pack or assume ordinary Git clone exposes progressive readable state; if the chosen backend publishes only at fetch completion, API/content-cache reads cover the gap.
- **Priority changes:** Prepare the active head and verified comparison base, then changed-file content and likely next destinations. A visible miss can promote corresponding work without duplicating a job already needed by another reader.
- **Stable UI:** An equivalent result changes availability/provenance, not source identity. Do not reset search, reflow the page unnecessarily, or rewrite staged comment anchors when the provider changes.
- **Observable benefit:** Track local-hit coverage, time until active content becomes local, avoided requests, and remaining missing scope. “Clone finished” alone is not the performance success criterion.

### Adaptive repository preparation

Strategy selection is a proposed engineering policy beneath the confirmed asynchronous UX. No small/large byte threshold, history depth, or prefetch window has been approved; choose them through cold/warm and foreground-interference measurements.

| Repository situation | Proposed preparation plan | Safeguards |
|---|---|---|
| Known small repository within budget | Full Git clone in the background, normally without checkout | Reading starts independently; ordinary full cloning is not unrestricted mirroring or submodule/LFS expansion |
| Large repository | Selected refs with blobless partial acquisition as a leading candidate, plus proactive batches for active snapshots | Measure commit/tree metadata as well as blobs; do not leave every next file to an individual demand fetch |
| Large history or unknown transfer size | Bounded-history acquisition where useful, potentially combined with partial filtering; expand progressively | Verify the merge base through authoritative evidence or sufficient history; never infer correctness from a shallow boundary |
| Existing managed repository | Reuse verified objects and incrementally fetch selected missing revisions/content | Do not reclone per visit or per PR; retain the old snapshot while new data arrives |
| Brief preview or resource pressure | Small bounded preview/content warming; defer substantial repository preparation | Stop or deprioritize speculation, not available reading or draft saving |

Partial filtering and shallow history are independent mechanisms, while demand fetching can incur repeated per-object network overhead ([Git partial-clone documentation](https://git-scm.com/docs/partial-clone)). The planner should therefore optimize useful ready coverage rather than minimize only initial clone bytes.

- **Admission:** Use available repository metadata, observed transfer history, access pattern, backend capabilities, free-space estimates, and configured budgets. Treat estimates as estimates, not a guaranteed final transfer size.
- **Continuous accounting:** Count received bytes, temporary packs, indexing memory, stored content, and CPU/I/O contention. A subprocess may not support exact byte-by-byte pausing; stop/cancel at a safe boundary or decline further fetches rather than claim a hard cap the adapter cannot enforce.
- **Escalation:** Broaden a plan automatically while it remains inside the configured policy. If a filter is refused or the required transfer exceeds that policy, present a broader plan instead of silently falling back to an expensive full clone.
- **Persistence:** Retain useful app-owned repositories between sessions and update them incrementally. Pause/disable and retention controls belong in Settings; background preparation must never gain mutation authority over the user's checkout.

### API budgets and foreground protection

GitHub documents a usual authenticated user REST budget of 5,000 requests/hour, 60/hour for unauthenticated requests, and additional secondary limits; app/token configurations can have different limits ([GitHub rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)). Read the actual response headers and share scheduling across ght's relevant consumers rather than assume that all of a user's quota belongs to this process.

Correctly authorized conditional requests returning `304` avoid the primary quota charge, while GitHub recommends queued serial API requests to reduce secondary-limit risk and backoff according to response headers ([GitHub API best practices](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api)). Conditional validation still involves a remote request; it is useful for mutable resources, not a substitute for ready immutable local content.

- **Reserve capacity:** Prioritize explicit foreground reads and collaboration operations over speculative metadata polling or API prefetch. Reduce speculation as local Git/content coverage improves or quota declines.
- **Independent budgets:** Track API quota/backoff separately from Git transfer concurrency/bytes, while sharing host bandwidth, CPU, memory, and disk priorities. Neither path should be treated as unlimited or used to bypass a provider's restrictions.
- **Async is not request fan-out:** UI tasks, API work, Git preparation, and storage work can proceed asynchronously while the API adapter remains conservatively queued. Nonblocking interaction does not require hundreds of concurrent API calls.
- **Freshness:** Reuse immutable revision-bound content directly; validate moving refs, comments, CI, and other mutable resources according to their own freshness policy. Avoid unnecessary validation just to redisplay an immutable file.
- **Throttle behavior:** Honor `Retry-After` and rate-reset information, stop speculative requests, and preserve local reading. Do not retry write operations blindly or label unavailable remote data current.
- **Interference control:** Prefer smaller useful fetch batches, bounded worker/indexing capacity, and bandwidth/I/O limits where supported. Deprioritize or safely stop preparation when it harms foreground latency; merely moving clone work to an async task is insufficient.
- **Measurement:** Compare API-only, cache-only, and background-Git-enabled sessions for first useful display, warm navigation, API requests per session, duplicate bytes, foreground latency under load, and peak resources. Local-first is the design objective, not a claim that every local pack read/diff computation is already faster.

### Complete comparison without treating API caps as repository caps

Resolve the PR base tip and head, then obtain a merge base for those exact revisions or compute it from sufficiently complete history. The PR's base-branch tip is not interchangeable with its merge base; if merge-base evidence is unavailable or ambiguous, report that comparison limitation rather than guess.

- **Fast discovery:** Page the PR-files endpoint while tracking its documented cap and available totals. Missing `patch` text means the patch is unavailable, not that the file has no changes.
- **Tree reconstruction:** If the changed-file list is incomplete, compare ready local merge-base/head trees when available; otherwise an API path can skip identical subtree object IDs and expand differing subtrees under request/byte budgets while Git preparation continues. This is a proposed completion route, not a tested claim of unlimited API coverage.
- **Blob acquisition:** Fetch old/new contents for selected changed files and compute source correspondence in the shared document engine. Full-file context uses actual source, not reconstruction from an incomplete patch.
- **Special cases:** Preserve paths, file modes, deletions, symlinks, submodule entries, binary status, and source identities. Rename/copy classification and diff hunk layout need parity qualification; do not let display heuristics silently change review coordinates.
- **Missing capability:** If tree/blob endpoints, object accessibility, rate budget, or comparison semantics prevent completion, reprioritize the already-running native preparation or approved service path; do not wait for failure before starting preparation. A browser Git adapter may participate after qualification.
- **Honest failure:** A cap on one endpoint does not prove all API routes are impossible. Conversely, the existence of tree/blob APIs does not prove every arbitrary comparison is complete, cheap, or commentable.

### Native Git path

Use system Git behind typed operations as the leading native proposal; keep it out of the browser dependency graph. The Git executable and possible `gh` authentication bootstrap are native deployment choices, not dependencies of the shared core.

- **Managed repository by default:** Automatically prepare an app-owned repository in the background according to the adaptive plan: full clone for a suitable small repository, or partial/shallow/selected-ref acquisition for larger cases. Avoid checkout unless a consumer needs ordinary files.
- **History policy:** Shallow acquisition is an explicit bounded-history mode, not a correctness substitute. Deepen or obtain authoritative comparison evidence when a merge base is missing; never replace PR three-dot semantics with a two-tip comparison because it is cheaper.
- **Batching:** Read objects in batches and stream output rather than starting a process per line. Route missing-object network work through the acquisition budget and cancellation owner.
- **No hidden over-budget fallback:** Full clones are valid selected plans for small repositories. If a requested filter is refused, reassess scope and budget before broadening the plan; require approval when the replacement exceeds the configured policy.
- **Safe local reuse:** Reading a user's existing objects is an optional optimization. Do not modify their branch/index/worktree or assume that read-intent Git operations cannot trigger lazy fetches or shared-metadata writes; use controlled configuration and explicit mutation policy.
- **Git-safe reclamation:** Do not apply a generic file LRU to files inside `.git` or remove individual pack members. Initially evict only complete inactive app-owned repository units; any later repack/prune strategy needs leases, space headroom, and recovery tests.

### Worktrees are optional materialization

Code reading and diff computation consume tree/blob snapshots directly. A worktree is an optional native capability for a demonstrated consumer that needs ordinary files, not the repository interface or the default way to view a PR.

- **Ownership:** Create only under an application-controlled root with verified ownership records; never stash, reset, clean, or check out the user's active worktree.
- **Lifecycle:** Model acquire, prepare, ready, failed, release, evict, and recover. Active readers hold leases; cancellation of one reader must not remove shared resources.
- **Untrusted checkout:** Disable repository-provided hooks, external diff/textconv, filters, and automatic submodule activity through a tested hardened Git policy. Object-only reading is the default until checkout execution paths pass security tests.
- **Sparse materialization:** If actual files are necessary, materialize only the requested scope and record which revision and paths exist.
- **Crash cleanup:** Remove only verified app-owned abandoned resources; refuse ambiguous paths, symlinks, or ownership rather than risk deleting user files.
- **Draft isolation:** A draft includes enough identity, text, and anchor context to survive deletion of its downloaded source. Revalidation may need a refetch, but recovery of the user's words must not.
