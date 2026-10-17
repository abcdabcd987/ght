# Activity cards and recorded inline context

Baseline: `b6770e55316210cec75c85f8efff8ccc36fef01e`.

- Show the machine-local timezone abbreviation at the event instant (PDT/PST),
  not a numeric offset. Use an established timezone implementation for system,
  TZ override and historical DST discovery. Keep adapter ordering in UTC.
- Each sidebar activity has exactly three display lines: date/time, username and
  event kind, message preview. A continuous bracket/rail, card surface and
  whole-card selection group them. Store presentation at sidebar rebuild, not
  Markdown parsing on each frame. Preview is sanitized display text, never raw
  body mutation or an input/publication target.
- Sidebar selection retains semantic entry identity. Its normal viewport uses
  physical rows; a shared row-range mapping drives draw, scrolling, reveal and
  mouse hits. All three lines select the same activity. File/section/divider rows
  remain one line; the independent draft sidebar keeps its two-line mapping.
- Preserve remote inline `diff_hunk` as recorded comment context. Show a bounded
  unified excerpt with old/new line numbers and added/removed coloring before the
  message. Do not substitute today's file or promote excerpt rows to source
  anchors, comment targets, folds, reviewed progress or local Git actions.
  Missing/malformed/outdated context remains explicit. No additional API calls,
  reply publishing or full thread-resolution workflow.

Acceptance: actual App/renderer/input tests for mixed-height sidebar clicks,
keyboard/wheel/resize/long-list behavior, independent viewport and refresh
identity, Unicode/HTML/empty preview, timezone DST labels, partial recorded hunks,
both sides, outdated/missing/malformed context and source-action refusal. Retain
full existing draft/publication gates. Independent review, release/PTy/native
checks and scoped rendering measurements precede direct master landing.

## Qualification — 2026-10-17

Qualified together with design 020 against the baseline above:

- **183 tests passed** (174 library, 3 CLI, 2 coverage, 4 review-contract);
  two intentional measurement tests ignored. All-target offline Clippy with
  warnings denied, formatting and diff checks passed. The workflow reviewer
  independently repeated these gates with the locked dependency graph; the
  safety reviewer inspected source and tests without competing runtime work.
- Seven new composed App/filesystem/parser/renderer tests cover three-line
  grouping and all-line hits; physical scrolling, clipped-card hits, End,
  page keys, draft-view independence and 55×12; inert Markdown/HTML/Unicode
  previews; historical LEFT/RIGHT snippets in both layouts; malformed/overflow/
  over-budget/partial snippets; real PreparedView recovery and feed refresh;
  and wide table activity scrolling. Historical excerpts remain non-source even
  when local Git is qualified, and leave drafts unchanged.
- The functional API fixture preserves raw `diff_hunk` and tolerates non-string
  optional data. The exact same partial hunk is rejected by canonical
  `parse_patch` but shown as explicitly partial recorded context.
- Timezone child-process goldens cover UTC, America/Los_Angeles, Asia/Kolkata,
  Pacific/Honolulu, POSIX DST rules and an IANA zone with a numeric tzdb
  abbreviation. Winter/summer, date rollover and both repeated 01:30 DST
  instants are independently expected; no shared environment mutation.
- Optimized release build and real PTY smoke passed, including PDT display,
  sidebar activation, editor/draft recovery, modal ownership, publication refusal
  in demo mode, restart and terminal restoration.
- Native Alacritty demo inspected in light and dark themes with
  `TZ=America/Los_Angeles`: date labels, card rails/surfaces, colored review
  states, recorded context, third-line card click, source-comment refusal and
  normal exit. No live reviews or reviewed-source execution.
- Optimized 120×36 Ratatui TestBackend, two-file demo/four activities with
  recorded context, 1,000 activity+sidebar frames: light p50 **311.7 µs**,
  p95 **319.2 µs**, p99 **330.4 µs**; dark p50 **317.3 µs**, p95 **335.3 µs**,
  p99 **351.1 µs**. This measures in-memory drawing, not terminal transport,
  acquisition, full refresh, large feeds or end-to-end interaction.

Timezone discovery is host-dependent. Failed discovery is explicitly labeled
with UTC fallback; other OS integrations are not qualified here. Recorded
snippets show at most nine source rows from at most 64 KiB / 4,096 input lines,
not a full thread diff or current-source attachment. Sidebar previews are
bounded teasers, while the original bodies remain available in the main view.
