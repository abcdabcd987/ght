# Concurrent ght instances

Run multiple instances with one host/account profile, including the same PR.
Replace the lifetime exclusive profile lock with a shared compatibility lock.
An old exclusive-lock version still requires closing before using this version;
archival is exclusive maintenance from startup, never an in-place lock upgrade.

Draft saves hold a short, nonblocking write lock across compare-and-swap and
atomic durability. Compare actual bytes with the last successful observation;
unobserved paths are create-only, failed loads cannot authorize writes. A stale
editor retains its text and UNSAVED state; export before discarding/reloading.
After exporting the exact latest draft, Ctrl+r explicitly reloads the saved
draft; both the current text and the recovery file must still match the export.
This is deliberate recovery, not an automatic rebase on a new CAS baseline.
There is no implicit rebase or silent last-writer-wins for drafts/send journals.
Competing intent saves can dispatch at most one network action from the same
observed draft state. Confirmation saves also compare against that intent.

Progress updates apply an explicit mark/unmark to the newest same-comparison
set. Changing comparisons requires an unchanged observed file, preventing an
older instance from erasing newer progress. View preferences are atomic last
explicit writer wins, with current schema validation under the same write lock.

Git workers serialize complete per-repository cache actions with a separate
lock outside the cache directory. Waiting is cancellable off the input thread,
bounded to 120 seconds; the guard is released before channel delivery. Different
repositories can acquire concurrently; shared parent-directory creation handles
creation races without accepting symlinks.
Pure, identity-matched in-memory context hits bypass the cache action lock.

No database, draft schema migration, automatic merge, or automatic resend.

## Qualification

- Main and independent locked/offline gates: 195 tests pass, two optional
  release-measurement tests ignored; formatting, Clippy and diff checks clean.
- Release build and real dual-PTY same-profile/same-PR test pass: simultaneous
  startup, conflict retention, export/reload, preserved winning draft and both
  terminal restorations. The existing complete PTY smoke also passes.
- Real stores and child processes cover concurrency, exclusive archival, legacy
  ownership, process death, competing intents, progress comparison changes,
  unknown preferences, and cancelled cache-lock waiting.
- Explicit lock guards unlock on owner drop, including when a duplicate file
  description survives. A real-descriptor regression qualifies this mechanism;
  it does not prove the cause of every earlier intermittent test lock failure.
- These checks do not publish reviews. Shared local files are coordinated;
  cross-device filesystems and remote synchronization remain unqualified.
