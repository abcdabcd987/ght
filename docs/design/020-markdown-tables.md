# Readable Markdown tables

User evidence: a four-column ownership table gives Team, Approval policy and
Stellar result only a few cells while Explanation takes nearly all the width.

- Keep prose at its existing 88-cell maximum. Give tables a separate bounded
  128-cell readability budget, independent of pane size, not a hard output cap
  for irreducible many-column tables. Preserve table rows
  intact so existing grapheme-aware horizontal scrolling exposes the remainder.
- Use tui-markdown's existing balanced column allocator for GFM: short columns
  stop at natural width; remaining space goes to longer columns. Keep the whole
  document parser so references, escaped pipes, list/quote prefixes and declared
  alignment remain library-owned. Its StyleSheet marks authored table borders
  solely inside the adapter; the marker is stripped before visible styles.
- For mixed Markdown/HTML, retain html2text's real parser and table machinery.
  Render at 128 cells, with 24-cell minimum text blocks before proportional table
  allocation, while max_wrap_width keeps ordinary prose narrow. Tiny values use
  natural widths; very wide/complex HTML tables retain the library's fallback.
  Do not implement a second HTML parser or split Markdown on literal pipes.
- Tables remain prose rows with no source identity. Final entity-decoded text is
  still sanitized. Raw mode and stored PR/comment/draft text remain unchanged.

Acceptance: screenshot-shaped GFM and mixed HTML reproductions; intact headers
and identifiers, complete borders, styled Unicode and links, reference/escaped
pipe/alignment/list behavior, narrow horizontal reachability and resize,
activity ownership and source-action refusal. No claim of browser CSS parity.

## Qualification — 2026-10-17

- The shared 019/020 gates passed: **183 tests**, all-target Clippy with warnings
  denied, formatting, diff check, release and PTY smoke. Independent workflow
  review repeated the locked offline runtime gates.
- Four dedicated real-parser tests reproduce the supplied four-column layout
  in ordinary GFM, mixed Markdown inside HTML details, and an HTML table.
  Team identifiers, approval policy and result stay on intact readable lines;
  Explanation wraps separately. Ordinary prose remains narrow while table
  rows retain their full width.
- Cases cover quoted/list tables, reference links, escaped pipes, alignment,
  styled text, emoji/CJK, entity-decoded controls, literal box-drawing code,
  and many-column irreducible width. The adapter's internal marker never
  reaches output spans or the real TestBackend buffer.
- A composed App test reaches the complete right table edge at 55×12 in both
  layouts, resizes back to 160×36, retains owning activity identity, and refuses
  source actions. No source, raw body, draft or publication authority is added.
- Native light/dark demo inspections confirm the four-column table extends
  beyond the prose measure, with full short headers/values and a readable
  explanation column. The existing offline snapshot viewer also replayed a
  synthetic reproduction of the supplied ownership table inside HTML details;
  native inspection confirmed all three short columns remain intact while the
  long explanation wraps. No network or live GitHub write was involved.

The 128-cell table measure is a layout budget, not a hard maximum for a GFM
table with many irreducible columns. HTML tables whose minimum widths exceed it
use html2text's stacked-cell fallback. Full browser CSS/HTML layout parity and
arbitrary deeply nested tables are not claimed.
