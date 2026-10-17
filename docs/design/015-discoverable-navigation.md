# Discoverable navigation and quieter split geometry

Implement on `2225592`: remove the painted split seam while retaining its blank,
non-source column; give authored shortcut hints a shared bold/background keycap;
show `o` at omitted-context bands and `1`/`2` beside the current layout; add
semantic Description (`p`) and Discussion (`P`) sidebar destinations; reduce the
theme picker so the underlying preview remains useful.

## Boundaries

- Section destinations are typed document landmarks, not fabricated file indices.
  Tree rebuilds preserve section selection. File jumps continue to use real files.
- Shortcuts remain behind editor/query/preview modality. Hints describe the active
  input owner, not actions available only behind an overlay.
- Keycap formatting applies to authored UI segments, not PR prose, source, draft
  bodies, paths, or arbitrary error text.
- `o` still expands the selected file by 30 context lines, then full file; no new
  per-gap expansion or publication authority. Unavailable Git is labeled.
- Split source, inline reserved space, and mouse hit mapping retain the same
  one-column seam geometry without a vertical glyph.
- Theme selection keeps preview/save/cancel behavior and source identity.
- A chronological activity timeline and staged-review redesign are proposals for
  discussion only. Current Discussion is grouped, not chronological.

## Qualification

Real renderer/input regressions: typed section jumps and rebuilds; modal typing;
blank seam clicks and inline layout; gap readiness; keycap style without changing
source/body content; compact theme selection/scroll/cancel at 55×12 and normal
sizes. Run existing safety suite, fmt, Clippy, release, PTY and native light/dark
checks before direct landing. Record measured results below after qualification.

## Added user scope

- J/K/sidebar file activation starts at the file header, not the middle. Retain
  first-source selection for the existing d→c workflow.
- Normalize CRLF before terminal-control filtering. libfabric #11915's 97 CRLF
  endings became replacement characters. Lone CR and ESC remain inert. Public
  REST evidence: head `b729e611d8819a9edbdc4411c08db4a0dd5daf1b`, base
  `e2c27ad4bf33f395a9b6f1b7eebe0e05b160c491`.
- Basic HTML uses a mature parser, inert script/style content, no network,
  preserved fenced/inline code, and the existing raw-text view.
- F folds only a file's projection, never canonical source data. Folds are
  ephemeral per snapshot, separate from sidebar folders. Reopening an inline
  draft explicitly unfolds its exact source file.
- V toggles manual local reviewed status. Atomic persistence is separate from
  drafts/checkpoints, scoped to repo/PR + exact base/head + path. Save before
  applying; preserve corrupt/unknown files. Never automatically carry marks
  across revisions, stage, advance checkpoints, or write to GitHub.
- Header shows M/N progress and colored additions/deletions. N includes
  unavailable patches; marking reviewed never removes coverage warnings.

## Qualified implementation

The delta over `22255929bbe5dd49fc00d260d2a6b0401bf5e63c` passed independent
workflow and safety review. No live reviews were posted and no reviewed source
was checked out or executed.

- **148 tests:** 139 library, 3 CLI, 2 coverage composition, 4 review-contract.
  Offline all-target Clippy with warnings denied, formatting and diff checks
  passed. Release binary and examples built successfully.
- **Real PTY:** terminal restoration, Unicode draft recovery, and the new
  p/P/d/F/V/theme navigation sequence passed. Local reviewed progress persisted
  across exit without changing the draft JSON.
- **Real renderer/input cases:** section identity and sidebar focus; per-file
  source/section synchronization; short-last-file top alignment through redraw
  and movement; ignored blank tail/seam clicks; long folded Unicode path
  extents; exact-anchor draft reopening unfolds its file; fold-aware prepared
  projections; narrow/paused/modal shortcut hints; compact theme scrolling and
  cancellation; reviewed progress save failure, revision/profile isolation,
  corrupt/unknown schema preservation; HTML/control sanitization.
- **Native Alacritty:** light and dark surfaces, file-header alignment, fold
  and local marker display, Description navigation, blank split seam, compact
  theme preview/cancel, captured libfabric description, and synthetic mixed
  HTML/code rendering were visually checked. Screenshots are retained in the
  Project evidence, separate from source.

### CRLF and HTML evidence

The [public PR header](https://api.github.com/repos/ofiwg/libfabric/pulls/11915)
contains 97 CRLF endings, zero lone CR, zero literal question marks and zero
existing replacement characters in its 3,297-character body. Its
[six changed files](https://api.github.com/repos/ofiwg/libfabric/pulls/11915/files?per_page=100&page=1)
are modified/added; unknown file-status fallback was not the cause. The saved
body regression verifies rendered/raw description and discussion without
changing stored text. CRLF normalization removes the unwanted artifacts while
standalone terminal controls remain inert.

Mixed HTML uses pulldown-cmark and html2text/HTML5ever, not a custom HTML grammar.
Basic prose, lists, tables, emphasis, breaks and expanded details/summary are
supported. This is not browser/CSS/GitHub rendering parity. Scripts/styles are
not executed, images are not fetched, code remains literal, and final decoded
spans in both rendering paths are sanitized again. The native HTML screenshot
uses a clearly labeled synthetic body, not a claim about the real PR's content.

### Bounded performance measurements

Current release build, Linux sandbox, no concurrent reviewer test or benchmark
jobs. These are single-run component measurements, not a baseline comparison,
network/terminal latency, universal latency bound or million-line qualification.

| 120×36 TestBackend, 1,000 frames each | p50 | p95 | p99 |
| --- | ---: | ---: | ---: |
| Light unified, move + draw | 315.3 µs | 324.1 µs | 341.7 µs |
| Light split, move + draw | 336.9 µs | 344.0 µs | 362.6 µs |
| Dark unified, move + draw | 317.6 µs | 323.7 µs | 332.6 µs |
| Dark split, move + draw | 336.7 µs | 343.5 µs | 359.4 µs |

The demo contains two files and 22 source rows. Inline textarea-cursor + draw
measurements (no save) had p95 306.1–341.0 µs across the same themes/layouts.
Construction and immediate plain-source projection took 1.52 ms.

The captured libfabric replay had six complete patches and 237 source rows:
parse 0.23 ms, receive/projection 1.72 ms, first 160×48 draw 1.18 ms.
Its four active move/draw samples are too few for a useful percentile claim.
Acquisition, native paint latency and live publication are excluded.

### Residual observation

One existing DraftStore immediate reopen test returned `EAGAIN` during concurrent
full-suite runs. It then passed 10/10 isolated repeats, and the final independent
all-target run passed all 148 tests. Transient inherited descriptor lifetime is
an unproven hypothesis, not an established cause or demonstrated polish
regression; no speculative lock implementation change was made.

## Next UX proposals (not implemented)

- **Activity:** P remains explicitly grouped Discussion. A true timeline needs
  stable remote event/thread IDs, event types, timestamps and partial/loading
  states before chronological navigation, expandable threads and source jumps.
  Navigation alone must neither reply nor mark an item reviewed.
- **Staged review:** improve the existing D overview with decision/body summary,
  staged versus unstaged counts, exact side/path/line and stale/blocked markers.
  Enter can retain editing and Space can retain explicit staging. Keep s as the
  exact-payload confirmation boundary; do not add another publishing shortcut.
  Overall body is included, unstaged inline comments are excluded, and empty
  approval remains valid. Local V progress is separate from all of these.
