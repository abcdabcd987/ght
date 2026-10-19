# Expanded steps and ANSI log colors

Status: implemented; local gates and live eleven-step qualification passed,
October 18, 2026.

## User correction

Opening steps 1–4 must not prevent opening step 5. Folding a previous step must
not be necessary to free a cache slot. Preserve original log colors rather than
discarding ANSI styling. The earlier live qualification folded each step after
reading it and therefore did not qualify simultaneous expansion.

## Boundaries

- Expansion and nested fold choices remain View-owned intent. Remove the fixed
  four-output admission rule, including its silent offscreen auto-fold branch.
- Charge parsed text, styles, composed data, projection allowance, prefetched
  pages and context/history across current, parked and retained job Views.
  The 64 MiB target is cache accounting, not an RSS claim. Protected current
  reading buffers and one admitted/in-flight bounded buffer use separately
  accounted working space. Admission checks include resident buffers, the local
  task (including composition scratch), and a pending network response reservation;
  the working ceiling is 320 MiB of conservative accounting, not measured RSS.
- Under genuine pressure, one owned local task spills immutable reading state to
  private temporary files. Deduplicate context tables, omit composed/rendered
  caches, restore off the UI thread. No persistent profile format or network
  request is introduced. The separate temporary reading-cache disk cap is
  512 MiB. Existing acquisition spool bounds still apply.
- Restore on fresh local reading interest, not by repeatedly walking all open
  missing outputs. Do not change network pending/error authority, folds,
  selection, scroll or source versions on cache completion.
- A failed local spill retains its original readable buffer and stops automatic
  retries. Existing healthy snapshots can still restore within the working bound;
  `r` explicitly retries local pressure handling. An unreadable selected snapshot
  can restart that exact step from its source, with a visible notice. Tree focus
  does not authorize discarding a residual content selection's snapshot.
- Interpret ANSI with bounded `vte`, accepting SGR colors and bold/dim/italic/
  underline/strike only. Suppress OSC, DCS, cursor/erase, conceal and blink.
  Private spools contain canonical SGR with line/giant-line checkpoints; scanner
  recognition uses plain text while offsets identify original canonical bytes.
  Render only typed spans; never forward remote escapes to the terminal.
- ANSI 0–15 are palette colors mapped to readable light/dark inks. Extended
  indexed and RGB colors retain their explicit values. Source styles cannot
  bleed into timestamps, keycaps or other outputs.

## Acceptance

1. All eleven actual owned-job steps stay open through ordinary mouse/scroll
   interaction; first-four-visible and earlier-offscreen branches both covered.
   Compare every step to the independent web oracle, not just the current one.
2. Cold acquisition then offline reuse; no network/paging/retry controls required.
3. Pressure, local offline restoration, nested folds, backward context, idle
   settling, job reentry, late completion, cache IO failure and retirement.
4. Real Cargo colors plus indexed/RGB/reset, hostile controls, split UTF-8/SGR,
   timestamp clipping, page/backscroll continuity and reconstruction scope.
5. Full format/Clippy/test/release/PTY gates and native light/dark screenshots.
   No claim of completion before these checks pass.

## Qualification

- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  `cargo test --locked --all-targets`, `cargo build --release --locked`, and
  `python3 tests/pty_smoke.py target/release/ght` pass. The all-target test run
  has 357 passed, zero failed, and two intentionally ignored tests.
- The real Worker/App/renderer journey opens all eleven steps of owned run
  `39100012199`, job `117594181688`, through projected mouse targets, without
  folding any earlier output. Every previously opened step remains resident and
  open, with text and typed ANSI styles equal to independently captured GitHub
  step bodies. Cold first-step click-to-render was 1742 ms; the remaining ten
  measured 11.5–15.5 ms using the qualified reconstruction cache. This is one
  observed run, not a general network-latency guarantee.
- Composed regressions cover 55/180-column all-step reading, four prior bodies
  still visible when the fifth arrives, offline cache restoration, five pinned
  pages, write failure and explicit retry, transition-level working charges,
  pending network reservations, stale reading intent, and cursor-independent
  parked bookmarks through an interim cold frame.
- ANSI tests cover actual Cargo cell colors on light/dark themes, giant Unicode
  lines across decode/page/backscroll, reset and elapsed-time isolation, colored
  reconstruction, style-only source changes, malformed extended-color tuples,
  hostile controls, and corrupt private-snapshot ingress.
- Native Alacritty launches in `github-dark-default` and `github-light` show the
  owned Clippy step's green, bold Cargo output, default-colored package text,
  separate timestamp chrome and confirmed log end. Both screenshots were
  visually checked for contrast, clipping and terminal-control leakage.
- A release benchmark with eleven synthetic 8,000-line outputs at 120×36,
  including cache maintenance and real renderer drawing, measured cached-frame
  p50/p95/p99 of 338/349/372 µs over 1,000 scroll frames; initial projection was
  42.3 ms. The grouped 7,998-line variant measured 309/318/326 µs and 68.4 ms
  initial projection. These are local synthetic CPU measurements, not RSS,
  terminal display latency, network, or arbitrary runner-format qualification.
- Independent source reviewers cleared the reported retention, ownership,
  cancellation, spool, and ANSI findings. Their verdicts are source-only;
  runtime evidence above was executed by the implementing session.
