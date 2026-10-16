# Responsiveness, execution, and correctness

> Imported from Project Files `design/architecture.md`, lines 436–484 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Responsiveness and execution

### Document scale is independent of repository scale

Nonblocking acquisition plus background local preparation controls repository access cost; virtualization controls interactive document cost. Neither establishes the other, and both need cold/warm measurements with and without preparation running.

- **Bounded projection:** Supply visible blocks/fragments plus overscan, not one widget or DOM node per line in a million-line document.
- **Indexed source:** Use immutable byte chunks, line/block indexes, and source-anchored selections; keep draft editors separate from read-only storage.
- **Local geometry:** Cache wrapping by source identity and host text metrics. Resize invalidates geometry, not source identity, and remeasures incrementally without stealing the reading anchor.
- **Cold work:** Report cold loading, full indexing, diff computation, exact global wrap measurement, search, and uncached jumps separately from steady scrolling.
- **Web scroll window:** Use a logical large offset plus a bounded physical scroll window; do not encode the whole document as a giant spacer and assume platform coordinates are unbounded.
- **Long-line limits:** Bound highlighting and layout work for adversarial lines, retain readable plain source, and keep incomplete search/geometry visible.
- **Memory accounting:** Count source bytes, decompression buffers, diff tokens, indexes, Rust allocations, JS copies, DOM nodes, and graphics assets. Transfer/chunk buffers rather than serialize an entire repository across the worker boundary.
- **Bounded browser clone memory:** Reject a large-repository path that requires unbounded whole-pack/snapshot expansion in WASM memory. A small-repository full clone may stage data in memory within its measured budget, but must run outside the foreground path.

### Native and web execution

Use the same task priorities, cancellation identities, completeness states, and result-routing policy, but different execution adapters. A native Tokio/CPU-pool topology is not the portable runtime contract.

- **Native host:** Supervise HTTP, Git processes, timers, storage-owner threads, and explicitly bounded CPU workers. Use cooperative cancellation for long CPU work and terminate owned subprocesses safely.
- **Browser host:** Keep DOM/input on the main thread; place bulk OPFS access and expensive indexing/diff/search in workers. Send versioned requests/results and small visible projections, not whole-state snapshots.
- **No mandatory shared memory:** Begin with worker messages and transferable buffers. Add shared-memory/WASM threading only if profiling justifies its deployment and synchronization requirements.
- **Fairness:** Chunk expensive jobs and yield to foreground work; do not place draft writes behind a long pack-indexing loop. Bound clone/fetch bandwidth, CPU, and disk contention through host capabilities and safe task boundaries; use separate priority lanes or worker ownership where measured contention requires it.
- **Cancellation:** Cancelling one consumer must not cancel shared acquisition still needed elsewhere. Late results can fill their own cache but cannot overwrite another selection or revision.
- **Progress:** Report operation and coverage; use percentages only with a meaningful denominator.
- **Shutdown:** Flush or visibly report pending saves on ordinary shutdown, stop speculation, release leases, close storage handles, and restore terminal state on native exit.

## Preserved engineering and correctness contracts

These constraints were previously mixed into the product specification. Moving them here changes document organization, not their status as requirements.

- **Explicit ownership:** Define each component's responsibility, knowledge, interface, state owner, and lifetime. No global state, mutable singleton, service locator, or ambient application context.
- **Composition:** Compose smaller components and test the larger behavior they create. Prefer composition over inheritance and narrow capability dependencies over concrete infrastructure.
- **Type safety:** Parse API/Git/config/persisted data at boundaries into meaningful types; retain unknown external states and runtime revalidation. Distinguish source/display coordinates, identities, complete/partial data, leases, and publication states.
- **Library reuse:** Prefer mature libraries for terminal plumbing, input, image protocols, clipboard, parsers, and text controls. Qualify exact features, dependency compatibility, correctness, and scale rather than reimplementing them or trusting marketing claims.
- **Tests alongside components:** Test observable behavior and edge cases as each component is built. Integration tests do not replace focused tests, and isolated tests do not establish composition correctness.
- **Real dependencies first:** Use real small Git repositories and disposable native/browser stores where practical.
- **Functional fakes second:** Model remote resources, revisions, failures, timing, and publication rather than canned answer sequences; qualify shared contracts against real adapters where feasible.
- **Contract doubles only:** Use handwritten spies/stubs for interface contracts only; no mock frameworks, monkey patching, or call-count choreography as a substitute for behavior.
- **Access isolation:** Scope private cache/state to host, account, repository, and authorization context. Never leak credentials, signed URLs, drafts, or private source through logs/diagnostics.
- **Cache freshness:** Mutable subresources have independent validation time and policy; unchanged metadata does not prove threads or CI are unchanged. Keep usable content during refresh failure.
- **Review safety:** Keep draft, staged, checked, submitting, outcome-unknown, and published states distinct. Only validated source anchors enter publication requests; uncertain outcomes retain a journal and require reconciliation, not blind retry.
- **No invented atomicity:** Do not imply a transaction across separate replies/reviews or exactly-once remote publication. Head validation narrows a race but cannot invent a server precondition.
- **Reviewed-file identity:** Bind progress to the affected file's old/new identities, paths, modes, and comparison semantics; unrelated updates do not clear every mark.
- **Text fidelity:** Preserve bytes/line endings/newline-at-EOF and define non-UTF-8/binary presentation. Tabs, Unicode, wrapping, selection, and copying must retain source meaning.
- **Image and clipboard lifecycle:** Qualify clipping, movement, removal, memory, permissions, and actual destination. Emitting a terminal clipboard command is not acknowledgement from the receiving clipboard.
- **CI truthfulness:** Keep status, log capability, and live/reconnecting/paused/completed state separate. Handle partial UTF-8, huge lines, overlap, truncation, and gaps without executing arbitrary log control sequences.
- **Safe external downloads:** Validate redirects and size/time budgets, and keep credential-bearing API clients separate from signed-URL download handling.
