# First prototype qualification

Date: October 16, 2026. Scope: native terminal PR review only.

## Result

The small single-package prototype is usable for initial feedback. It implements
PR listing/direct loading, per-file unified diff reading, local independent
drafts/staging, review preview, and explicit publication with a send journal.
This is **not** qualification of the broader terminal/browser product spec.

Keegan implemented and resolved findings. Two independent reviewers checked
workflow and publication/persistence safety; their reviews are reflected in the
regression cases below. All Rust test bodies are in separate files, as requested.

## Reproduce the gates

Run from the repository root:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --release --locked
python3 tests/pty_smoke.py target/release/ght
cargo run --release --example render_bench
target/release/ght --demo --check
target/release/ght OWNER/REPO --check
```

Local result: formatting, warning-free Clippy, and release build passed;
**35 Rust tests passed** (30 library, 1 CLI, 4 integration). The real PTY smoke
passed. The `master` push workflow runs the format/lint/test/build/PTY gates;
this document does not claim a hosted CI run has passed.

## Evidence by boundary

| Boundary | Evidence |
|---|---|
| Domain/source coordinates | `tests/unit/domain.rs`: malformed/truncated patches rejected; old/new sides and multiple hunks; repository parsing; terminal-control sanitization |
| Draft store | `tests/unit/drafts.rs`: real temporary filesystem, one-writer lock, restart roundtrip, corrupt/future-schema preservation, private permissions, normalized/long repository identities, unknown-send archive |
| Application composition | `tests/unit/app.rs`: independent multiline drafts; Enter/Escape never publish; real failed-save/late-refresh composition; failed intent save and repair; direct-load retry identity; durable intent before effect; stale comparison, unknown send, and remote-success/local-save-failure |
| GitHub reads/processes | `tests/unit/github.rs`: typed null/deleted-user handling; GraphQL query/error contract; functional 101-file pagination; secondary discussion failure; comparison changes during load; real process-group timeout/cancel/early-wrapper-exit with pipe-holding descendants |
| Publication boundary | `tests/review_contract.rs`: functional remote model verifies event/body/commit/path/side/line payloads; stale head/base/account accepts zero review POSTs; confirmed send retains unstaged compositions and the receipt/payload journal |
| Renderer/input | `tests/unit/ui.rs`: real Ratatui test backend; source gutters and chrome; tiny-screen editor/publication suspension; rendered draft hit targets and mouse-motion focus; prose reflow preserves source anchors |
| Native assembly | `tests/unit/cli.rs`: normalized host binding rejects traversal/URLs/ports; API host and local namespace derive from the same resolved value |
| Real terminal | `tests/pty_smoke.py`: real release binary in a Linux PTY; multiline Unicode, inline staging, demo no-write guard, persisted text after restart, raw attributes/alternate-screen/cursor restoration |

Functional remote fakes are used only at the network boundary. Parser, store,
application, renderer, subprocesses, and PTY are real inexpensive components.
No mock framework, monkeypatch, global service registry, or separate test-only
review policy is introduced.

## Independent-review corrections

- Base **and** head bind the loaded comparison, saved draft, source anchors, and
  publication request. A same-head base change can invalidate a LEFT comment.
- A completed refresh cannot replace active/unsaved compositions.
- The send candidate is persisted before being assigned or emitted as a remote
  effect; a local intent-save failure remains retryable after repair.
- Tiny terminals suspend hidden editors and confirmation input.
- Mouse motion cannot steal focus; rendered draft item heights match hit tests.
- Failed direct PR loading retries the same PR rather than the list.
- Terminal cleanup shows the cursor and does not pop keyboard flags it did not
  push. Owned Unix process groups are terminated before pipe-reader joins.
- Repository aliases share one journal; filenames remain within component limits.
- First-created profile/owner/repository directories are synced, not only the
  replacement file and leaf directory. This is not a power-loss fault-injection
  qualification or a guarantee against storage hardware/filesystem failure.

## Real-service and visual checks

The actual release binary successfully authenticated and listed this authorized
private repository through the configured GitHub CLI proxy:

```text
Read 0 open PRs (first 100) from abcdabcd987/ght
```

The proxy is supplied through `GH_HOST`; the host is resolved once in native
assembly, passed explicitly to the adapter, and used in the draft namespace.
Bypassing that configured host failed authentication; honoring it succeeded.
The list uses a read-only GraphQL query. An HTTP POST carrying that query is
not a review-creation POST.

**No live PR review was posted.** This repository has no PRs, so live nonempty
PR loading/publication remain unqualified here. Their adapter contracts and
composed state behavior are tested locally; this distinction is intentional.

The native Alacritty demo was visually inspected for navigation, source gutters,
prose wrapping on resize, independent multiline editing/staging, review preview,
and recovery. Prose clipping found during inspection was corrected; code stays
unwrapped and has horizontal scrolling. The offline fixture never publishes.

## Measurements and limits

Environment: Linux x86_64, kernel 6.1.155, Rust 1.99.1; 4 logical CPUs,
Intel Xeon reported at 2.90 GHz, approximately 7.8 GiB memory.

- First release-profile dependency build in this session: **21.66 s wall time**,
  with downloaded dependencies already present. This is not a fresh-network
  install measurement; the later process-group dependency rebuild took 5.37 s.
- `render_bench`: real Ratatui `TestBackend`, 120×36 cells, 2-file offline
  fixture / 22 parsed diff rows (including hunk headers), 1,000 move+draw frames
  after one warm-up draw. Final run: **p50 180.7 μs, p95 396.8 μs, p99 403.6 μs**.
  An earlier run was 182.0 / 187.9 / 195.0 μs; the shared sandbox was not isolated.
  It measures in-memory layout/diffing, not terminal paint, network, autosave, or
  input-to-photon latency; no large-diff scaling conclusion follows.

Unqualified/deferred: live nonempty-PR end-to-end flow, crash/power-loss fault
injection, SSH/tmux/macOS/Windows, Enterprise, browser/WASM, million-line diffs,
local Git acquisition, full/split diffs, CI views, thread replies, and syntax
highlighting. The [README](../../README.md) lists API caps and recovery steps.

A final remote race can occur between revision preflight and GitHub's request
handling. Client validation is not an atomic server-side comparison precondition
and the journal does not provide exactly-once delivery. An uncertain send
requires human inspection before archiving/recomposing.
