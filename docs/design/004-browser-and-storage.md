# Browser networking, storage, and recovery

> Imported from Project Files `design/architecture.md`, lines 311–384 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Browser networking, Git, and deployment

### Preferred browser path

Run document interpretation, source mapping, review logic, settings, and viewport behavior in the browser's Rust/WASM core. Obtain normalized revision-bound content through a browser HTTP adapter; do not stream a remote terminal or put the application state machine on a terminal server.

The proposed authenticated deployment uses a same-origin backend-for-frontend for authorization and, where useful, bounded Git/object acquisition and background preparation. This is a proposal requiring an explicit trust/deployment decision, not permission to upload private repository data to a third-party service.

- **Content service contract:** Return trees, blobs, and comparison manifests by exact repository/revision with explicit coverage and provenance. Never require the browser to download a whole pack just to show one selected file.
- **Complete large comparisons:** If API coverage ends, a controlled Git service can compute the missing comparison inputs and stream only the needed material. It must also use bounded acquisition rather than silently cloning Linux in full per request.
- **Proactive service preparation:** An approved service may begin preparing a repository before API coverage fails, using the same size/resource-adaptive policy. A repository on the service is not browser-local data: cache returned content in OPFS and measure browser-to-service latency separately from actual browser-local reads.
- **No duplicate product semantics:** The service supplies Git facts and bytes, not UI selection, wrapping, review drafts, or a second independent review state machine. If it computes a comparison for cost reasons, identify its algorithm/policy and normalize the result into the same source model.
- **Credentials:** Prefer server-side token storage with an HttpOnly, Secure, SameSite session cookie, CSRF protection, validated redirect state, and least-privilege access. No client secret in WASM, JS, configuration, OPFS, or LocalStorage.
- **Isolation:** Authorize every private resource read, segregate caches by access context, redact signed URLs/tokens, and prevent redirects from forwarding authorization to arbitrary hosts.
- **Gateway boundaries:** Allowlist hosts, endpoints, methods, and resource sizes; apply timeouts/rate budgets and strict origin policy. Do not deploy an arbitrary-URL CORS relay or use a public demo proxy for private Git.
- **Static/client-only alternative:** Keep public/API-supported reading possible without the service where browser transport permits. Do not claim equivalent private auth or complete large-diff support until the exact route is qualified.

Current GitHub.com OAuth documentation supports and recommends PKCE with `S256`, while still listing `client_secret` as required for the web code-to-token exchange and stating that CORS preflight is unsupported ([GitHub OAuth authorization](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps)). Therefore, neither “GitHub has no PKCE” nor “PKCE automatically makes this a secret-free static SPA” is an acceptable design assumption.

### Browser preparation follows the same contract

Browser filesystem storage, a Git engine, and network/auth transport are separate requirements. OPFS does not implement Git or make native Git subprocesses available, and browser WASM does not inherit ordinary `std::fs` behavior ([MDN OPFS](https://developer.mozilla.org/en-US/docs/Web/API/File_System_API/Origin_private_file_system), [Rust target documentation](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html)).

The browser must share the local-first/foreground-fallback/background-preparation policy, rather than becoming a permanently API-only product because its Git adapter is harder to build. The exact browser Git implementation must prove its filesystem adapter, protocol/filter support, authenticated transport, pack ingestion, bounded memory, cancellation, and quota recovery; a successful small shallow clone is not evidence of a suitable Linux-scale partial-clone client.

- **Foreground behavior:** Show API or cached content while browser-local preparation runs. Do not require any in-browser clone to finish before normal reading or review becomes useful.
- **Default local preparation:** Cache API-acquired content in OPFS immediately and proactively warm useful coverage. When a Git engine is qualified, automatically prepare an OPFS-backed repository in a worker using a full plan for suitably small repositories and supported bounded plans for larger ones.
- **No accidental scope cut:** Browser Git engine feasibility is an early design gate, not a reason to redefine preparation as offline-only. An initial content-cache-only prototype must state its unimplemented Git capability; any lasting substitute or deferral needs an explicit scope decision.
- **No fake filesystem promise:** Do not require POSIX path, locking, symlink, mmap, or subprocess semantics from the browser store.
- **No browser worktree by default:** A display snapshot is enough for read-only workflows. If export/materialization is later needed, give it its own explicit capability and permission flow.
- **Unresolved blocker:** If the product must be client-only, private, and complete for API-truncated changes, a qualified browser-local completion path is release-blocking; no service fallback can be assumed. The chosen deployment must state its remaining capability gaps.

## Storage, cache, and recovery

### Native and browser mapping

| Logical store | Native candidate | Browser candidate | Retention rule |
|---|---|---|---|
| Configuration overrides | Minimal TOML at a discoverable config path | Canonical TOML text/version in IndexedDB; import/export file | Never removed by cache cleanup |
| Drafts and staged comments | Separate SQLite database | Separate IndexedDB database | Explicit deletion only; include standalone text and anchor context |
| Publication journal | Same durable-user-state boundary | Same durable-user-state boundary | Preserve uncertain outcomes until reconciled |
| Reviewed progress and resume | Durable user-state records | Durable user-state records | Independent of code-byte eviction |
| Mutable API metadata | Disposable metadata database | Disposable IndexedDB cache | Freshness/validator and authorization policy |
| Immutable content and derived indexes | Managed byte files | OPFS | Byte budgets, active leases, complete-object publication |
| Managed Git repository | Automatically prepared app-owned Git storage | OPFS-backed Git engine to qualify; approved service preparation is distinct from browser-local storage | Adaptive preparation, Git-aware cleanup, not generic blob eviction |
| Optional worktrees | Native app-owned materialization root | Not part of baseline browser path | Lease-controlled disposable resources |
| Credentials | Qualified OS/`gh` credential adapter | Proposed server session; avoid persistent browser tokens | Separate security lifecycle |

Native drafts must not be placed under an OS-disposable cache directory. A user-chosen “ght data location” can contain separate state/cache/repository children, while the bootstrap configuration remains at a stable discoverable location or an explicit launch override.

### Browser persistence semantics

Browser storage is best-effort by default, persistence requests can be granted or denied, quota writes can fail, and eviction can remove an origin's data across APIs together ([MDN quotas and eviction](https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria)). Separating drafts into IndexedDB and blobs into OPFS prevents ght's own cache cleaner from deleting drafts, but does not protect drafts against site-data clearing or origin-wide eviction ([MDN quotas and eviction](https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria)).

- **Capability probe:** Check actual storage open/write/read behavior, estimated usage/quota, and persistence status. Do not infer a private-browsing mode or promise a fixed number of gigabytes.
- **Persistence request:** Request persistence at an understandable moment, such as saving the first draft or opting into offline retention; display the outcome without blocking public reading unnecessarily.
- **Save receipt:** Record composition ID and edit revision only after the storage transaction completes. Request IndexedDB strict durability for drafts and relaxed durability for rebuildable metadata; the API expresses this as a durability hint, not an off-device backup guarantee ([MDN transaction options](https://developer.mozilla.org/en-US/docs/Web/API/IDBDatabase/transaction)).
- **No unload-only saving:** Save incrementally; do not rely on an asynchronous operation during tab closure as the primary persistence mechanism. Keep newer unacknowledged text visibly unsaved.
- **Recovery:** Export drafts/settings with an explicit warning that the export may contain private material. Cross-device encrypted backup or synchronization remains a separate product choice.
- **Quota pressure:** Stop prefetch, reclaim only inactive disposable content, retry boundedly, then preserve unsaved text in the UI with recovery actions. Reserve headroom as policy, but do not claim it guarantees that the browser will allow the next write.
- **Account changes:** Switch namespaces and capabilities explicitly. Signing out stops access; private-content removal and draft deletion are separate visible actions.

### Atomicity, ownership, and multi-tab behavior

Keep each draft's text, save revision, anchor context, and staging state in one user-state transaction. Draft recovery must never depend on an OPFS object surviving.

- **Byte-store commit protocol:** Write a temporary/generation-specific content object, verify length/hash and successful flush/close, then publish its manifest in IndexedDB. Readers see only committed manifests; startup recovery removes orphan temporaries and treats missing/mismatched bytes as cache misses.
- **No assumed cross-store transaction:** An OPFS write and an IndexedDB manifest update must tolerate a crash between them. Do not pretend that sharing an origin makes them one atomic commit.
- **Data layout:** Start with chunked immutable files and measure directory/file-count overhead before choosing pack-like cache segments. Do not equate one source line with one stored object.
- **Single writer proposal:** One writer per profile owns settings/drafts and its OPFS handles. Additional tabs can offer a read-only session or explicit handoff; storage locking alone is not edit conflict resolution.
- **Coordination:** Web Locks can coordinate same-origin tabs and workers, including a non-waiting `ifAvailable` acquisition ([MDN Web Locks](https://developer.mozilla.org/en-US/docs/Web/API/Web_Locks_API)). Use them for ownership, plus draft/config versions for stale-write rejection; do not use “steal” to discard another editor's work.
- **Migration failure:** Preserve unknown/newer schemas and backups; never reset a draft database merely because an upgrade fails. Cache indexes may be rebuilt only through a distinct disposable path.
- **Recovery tests:** Kill a tab/worker at every publication boundary, fill quota, revoke folder permission, corrupt a manifest, deny persistence, and open competing tabs.
