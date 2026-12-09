# Contextual background syntax highlighting

## Problem and user task

When a diff shows only local hunk context (GitHub's default 3 lines, or `o`
30-line context), resetting the syntax parser at each hunk header starts cold
from the grammar's root state. Lines inside multiline comments, Python or TOML
triple-quoted strings, Markdown fenced code blocks, HTML `<script>` / `<style>`
sections, or multi-line declarations mis-highlight as ordinary code or lose
enclosing lexical context.

Parsing entire files on every hunk is unacceptable for large files or large
PRs. The goal is accurate highlighting for normal files and deep hunks without
stalling input, inflating memory, or flickering already-visible text.

## Architecture and ownership

- `syntax::context`: Pure, presentation-only warmup context extractor operating
  on already-loaded Git blobs (`old_text` / `new_text`) and parsed hunk line
  ranges. Produces bounded `FileContext` (`old` and `new` `SideContext`s of
  `ContextSegment`s keyed by target hunk line). Never mutates canonical diff
  coordinates, `LineAnchor`, or `review_lines`.
- `syntax`: Owns the `ght-syntax` background worker thread, viewport-prioritized
  work queue, `SideParser` (`ParseState` + `HighlightCursor`), and snapshot
  cache. `PreparedView::build` uses a non-spawning `Syntax::passive()` holder so
  background local preparation never spawns throwaway syntax threads or blocks
  the UI thread on `join()`; `App` keeps one long-lived `Syntax` instance.
  - Warmup lines execute in `HighlightCursor::Warmup(ScopeStack)` mode, updating
    syntect's `ParseState` and `ScopeStack` without theme matching or `Span`
    allocation. Visible diff lines transition into `HighlightCursor::Active(HighlightState)`
    using the warmed `ScopeStack`.
  - When `old` and `new` hunks share an identical non-bridging warmup prefix,
    `build_file_context` deduplicates their `ContextSegment.lines` onto one
    shared `Arc<[String]>`, and the worker runs warmup once and clones the
    resulting `(ParseState, ScopeStack)` to the opposite side (cutting both
    memory and warmup CPU in half and preventing asymmetric warm/cold split
    diffs).
  - Per-file warmup time budgets plus deterministic byte caps (`512 KiB` per
    file / `16 KiB` per line) enforce speed-first degradation without cutting
    off visible diff lines to monochrome text on wall-clock timers. Aborting
    warmup or skipping an overlong line resets cleanly to root state rather than
    leaving a corrupt half-warmed scope stack or leaking stale multiline state
    across hunk gaps.
  - Individual lines exceeding `MAX_HIGHLIGHT_LINE_BYTES` (16 KiB) fall back to
    plain text in isolation without disabling highlighting for subsequent lines.
- `local` / `local_worker`: Reuses the exact `old_text` / `new_text` blobs
  already read during `recover()`, `context(ContextSize::Expanded)`, and
  `since()` — zero extra Git subprocesses. `ContextCache` counts
  `syntax_contexts` bytes toward its 16 MiB memory cap.
- `app` / `projection` / `reading` / `main`:
  - **Two-phase non-flicker upgrade**: Phase 1 renders API diffs immediately
    with plain text, then applies fast cold background syntax highlighting.
    When background local Git recovery qualifies, `Syntax::provide_contexts` /
    `install_contexts_for_pr` installs bounded warmup contexts and queues
    contextual re-highlighting in the background without blanking existing
    colors or moving cursor, viewport, folds, selection, or drafts. Monotonic
    `work_seq` and `with_context` guards ensure a late Phase 1 result can never
    overwrite a contextual Phase 2 result.
  - **Viewport-first scheduling**: `Syntax::prioritize` moves currently visible
    files (or the active file) to the front of the worker queue when the
    viewport or file target changes, gated by a priority key so idle ticks do
    not re-sort the queue. Leaving PR/local views clears pending syntax work so
    polling returns to idle cadence.
  - **Adaptive event polling**: `main` polls at 16 ms while syntax work is
    pending and returns to 50 ms once idle. Theme switches clear cached colors
    while preserving the current PR's source contexts.

## Tiered context heuristics

`ContextBudget::for_pr(file_count, total_diff_lines)` scales context budgets
with PR size:

| Tier | Trigger | Top-of-file scan | Inter-hunk bridge | Backward anchor search | Fallback window | Per-side cap |
| --- | --- | --- | --- | --- | --- | --- |
| Single / normal PR | `<= 25` files and `<= 4,000` diff lines | `<= 1,500` lines / 96 KiB | `<= 400` lines / 32 KiB | `<= 600` lines / 48 KiB | 160 lines / 16 KiB | 160 KiB |
| Medium PR | `> 25` files or `> 4,000` diff lines | `<= 600` lines / 48 KiB | `<= 200` lines / 16 KiB | `<= 300` lines / 24 KiB | 100 lines / 12 KiB | 64 KiB |
| Big PR | `> 80` files or `> 15,000` diff lines | `<= 200` lines / 16 KiB | `<= 80` lines / 8 KiB | `<= 120` lines / 12 KiB | 64 lines / 8 KiB | 24 KiB |

Global caps skip blobs larger than 2 MiB (`MAX_CONTEXT_BLOB_BYTES`), cap total
PR context memory at 4 MiB (`MAX_PR_CONTEXT_BYTES`), reject minified files
(probing up to 32 lines before the hunk: `>= 4` lines averaging `> 400` bytes
or `>= 8` lines with `> 20%` over 512 bytes), and skip warmup lines over 4,096
bytes.

For each hunk on a side (`old` or `new`):

1. **Tier 1 (Exact scan / inter-hunk bridge)**:
   - If the first hunk starts within the top-of-file budget, scan monotonically
     from line 1.
   - If the gap from the previous hunk fits the inter-hunk bridge budget, bridge
     from the previous hunk's final parser state without resetting.
2. **Tier 2 (Bounded backward anchor search for deep hunks and long functions)**:
   - Walks backward within the anchor budget (never overlapping the previous
     hunk), tracking multiline state per language family:
     - C/Rust/JS/TS/Java/Go/Swift/Kotlin `/* ... */` block comments (including
       nested block comments for Rust, Swift, and Kotlin).
     - Python/TOML `"""` / `'''` multiline strings, including mid-docstring
       parity recovery when a hunk begins inside an unclosed triple-quoted block
       and encounters a closing delimiter before the opening delimiter.
     - Markdown ```` ``` ```` / `~~~` fenced code blocks.
     - HTML/XML/Vue/Svelte `<!-- -->` comments and `<script>` / `<style>`
       blocks.
   - Avoids landing on backslash line continuations and attaches immediately
     preceding decorators/attributes (`#[...]`, `@...`).
   - Anchor priority:
     1. Column-0 top-level declaration (`fn`, `struct`, `impl`, `class`, `def`,
        etc.) once outside any required multiline block.
     2. Low-indent method declaration (`indent <= 8` for keyword-prefixed
        methods, `indent <= 4` for unprefixed function signatures) so hunks
        inside multi-thousand-line `impl` or `class` blocks anchor at the
        enclosing method instead of walking thousands of lines to the top of
        the type.
     3. Required multiline opener (block comment, docstring, fence, `<script>` /
        `<style>`).
     4. For very long single functions with no enclosing header in budget, a
        clean blank-line or low-indent statement boundary inside the fallback
        window.
3. **Tier 3 (Speed-first worker budgets and progressive publishing)**:
   - One-time lazy grammar deserialization and root-context regex compilation
     are primed once per syntax definition before warmup timing so the first
     file of a language does not spend its warmup budget on initial grammar
     setup.
   - Release worker caps optional context warmup at 250 ms per file (80 ms when
     the queue has `>= 8` backlogged files). Exhausting the warmup budget skips
     remaining warmup only; visible diff lines are never cut off to monochrome
     plain text by a wall-clock timer, keeping only the deterministic 512 KiB
     per-file and 16 KiB per-line byte caps plus generation cancellation.
   - Synchronized `Context` lines with identical `old`/`new` parse states parse
     and highlight once and share `Arc<Line<'static>>` across both sides,
     forking lazily on divergence and reconverging once states match again.
   - Large files publish completed chunks progressively every 80 ms (checked
     every 64 lines) so earlier hunks color on screen while later lines finish,
     and finalize once the whole file completes.

## Measured release performance

Measured via `cargo test --release --locked --lib -- --ignored --nocapture measure_contextual_syntax_latency`
(first Rust and Python cases include cold grammar regex compilation on a shared
worker; identical `old`/`new` warmup prefixes share `Arc<[String]>` and reuse
the warmed `ParseState` across sides):

| Scenario | Context extract | Warmup lines / side | Context bytes | End-to-end highlight |
| --- | --- | --- | --- | --- |
| 500-line Rust file (Tier 1 full top scan) | 0.20 ms | 479 | 33,378 B | 30.90 ms |
| 4,000-line Rust `impl` method (Tier 2 method anchor) | 0.68 ms | 108 | 5,475 B | 16.05 ms |
| 4,000-line single Rust `fn` (Tier 2 fallback window) | 0.31 ms | 148 | 7,763 B | 14.61 ms |
| 7,600-line Python docstring (Tier 3 big-PR budget) | 0.28 ms | 39 | 1,566 B | 32.10 ms |

## Remaining limits

- Pure API-only PR views (when no local repository clone is available or before
  local recovery qualifies) do not have full source blobs and continue to
  highlight from local hunk context only.
- Deeply nested language constructs whose opening delimiter lies farther back
  than the PR tier's backward anchor window (for example, a 1,000-line multiline
  string literal in a huge file) intentionally fall back to speed-first root
  parsing rather than scanning the entire file.
- Language-specific heuristics cover C-family, Rust, Python, TOML, Markdown, and
  HTML/XML/Vue/Svelte multiline constructs; exotic heredocs (such as arbitrary
  Ruby/Perl/Shell custom delimiters) fall back to standard indentation/blank-line
  anchoring when deeper than the Tier 1 scan window.
