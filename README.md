# ght

A Rust terminal client and [browser/WASM reader](web/README.md) for reviewing GitHub pull requests.
This is an **iterating prototype**, not the whole [product specification](docs/000-index.md).

[Open ght on GitHub Pages](https://abcdabcd987.github.io/ght/). Press `g` to open a PR.
For private reviews, use a [read-only token saved in your browser](web/README.md#github-access)
or a [localhost snapshot](web/README.md#private-reviews-and-native-handoff).
Review drafts stay local. The browser can [mark an open PR ready or convert it to draft](web/README.md#github-access)
only with write access and explicit confirmation.

## Try it

You need a current Rust toolchain and, for live repositories, the
[GitHub CLI](https://cli.github.com/) authenticated to GitHub.com. Background
repository reading also needs system Git (qualified with Git 2.53 on Linux).

```sh
git clone https://github.com/abcdabcd987/ght.git
cd ght
cargo install --path . --locked

# No login or network needed; demo can never publish.
ght --demo

# Use your existing gh account and repository access.
gh auth login --hostname github.com
ght OWNER/REPO
ght OWNER/REPO --pr 123
ght https://github.com/OWNER/REPO/pull/123/changes
# Suffixes, query parameters, and fragments after the number are ignored.

# Standalone Actions viewer; no PR association or draft is needed.
ght https://github.com/OWNER/REPO/actions/runs/123456
ght https://github.com/OWNER/REPO/actions/runs/123456/job/789012
# Optional /attempts/N pins an older run attempt; ?pr=N is only a hint.

ght --list-themes
ght --demo --theme catppuccin-mocha --layout split
```

The repository is private: cloning requires your existing authorized Git setup.
If you already have a checkout, `git pull --ff-only` then reinstall.
No release packaging or system-wide setup beyond `cargo install` is assumed.

For a read-only diagnostic without a terminal:

```sh
ght --demo --check
ght OWNER/REPO --pr 123 --check --timings
# Also wait for exact-object Git preparation and recovery:
ght OWNER/REPO --pr 123 --check --check-local
# Disable background Git, retaining the API-only reader:
ght OWNER/REPO --pr 123 --no-local-git
```

## What works

- Open PR list (first 100), direct PR number or HTTPS GitHub PR URL.
- Progressive reading: description first, revision-validated diff next, discussion
  last. Direct PR startup combines account and metadata into one GraphQL read.
  Header-only views are read-only until the validated diff arrives.
- Rendered Markdown descriptions/discussion, including tables, and a raw toggle.
- Basic embedded HTML (paragraphs, breaks, emphasis, lists, tables, links and
  expanded details/summary) uses an inert HTML parser. No CSS/JavaScript or
  browser layout. Fenced/inline code stays literal; raw mode retains
  the original markup. CRLF prose is normalized without enabling terminal controls.
- **Description images:** Try `ght --demo --pr 43` in a direct Kitty session.
  Markdown and HTML images get inline previews as they load. Reserved space keeps
  the diff still. Press `m` for raw markup or `Ctrl+r` to refresh. Other terminals,
  tmux and screen keep the text view without downloading previews. The
  [web reader](web/README.md) also supports click-to-enlarge.
  On GitHub.com, existing `gh` access resolves private user attachments from
  the rendered PR and simple repository paths at the PR head. GitHub image
  hosts are supported, not arbitrary third-party hosts. Native reads keep up to
  eight distinct images (4 MiB each, 12 MiB total) and share a 30-second read
  budget. Previews support PNG, JPEG, GIF, WebP and SVG. Animated images show
  one frame. SVG rendering ignores external or nested images, and skips
  filters, patterns and excessively deep documents.
- Activity and the sidebar group review → original inline comment → replies.
  Replies stay with their original thread even when posted in a later review;
  recorded diff context appears once per attached thread. Thread roots use their
  explicit review ID, and top-level entries retain feed order. Missing, duplicate,
  or conflicting ancestry leaves comments independently readable.
  Dates use the machine's local
  timezone with its abbreviation (for example PDT/PST), on the same header line as the username
  and available location/ID metadata (horizontal scrolling reveals long headers).
  Every reply retains its author, timestamp, ID, and individual actions. Review
  decisions are bold and colored. Empty reply-only COMMENTED wrappers are omitted
  only for complete feeds; meaningful messages, other decisions, and uncertain
  or unmatched reviews remain visible.
  Undated top-level entries are last, and failed/limited feeds remain visibly partial.
  This is not the complete GitHub event timeline or an aggregate review status.
- `C` shows/hides loaded inline comments beside their qualified current diff
  lines. In split view, comment cards occupy the right pane with matching blank
  space on the left; source jumps retain the comment's original side. Unified
  comments use the full pane. Comment text reflows with the pane, while wide
  tables and metadata remain horizontally scrollable.
  `e` jumps from an inline activity to its exact side/line. Outdated,
  unverified, or unavailable locations cannot jump. Recovered exact Git lines
  may be read, but never gain API publication authority. File badges count
  deduplicated loaded inline **comments**, including replies/resolved threads.
  Comment badges follow filenames without changing tree indentation. Zero-count
  badges are omitted; `[N+]` is a lower bound when discussion is partial.
- Independent saved replies (`R`, `T`, `I`) and explicit resolve/unresolve
  confirmation (`U`). Only the active comment occurrence shows **R Reply**, **U Resolve/Unresolve**
  and **e Source** keycaps when available, with local reasons for unavailable
  actions. The bottom key bar is for global navigation; card/pane/dialog actions
  stay with their content. Replies are composed directly below their original
  comment in Activity and the diff; a new PR conversation comment has its own
  slot in Discussion. These never alter your staged review. GitHub PR
  conversation comments are not native nested replies.
- Unified or side-by-side patches, source line numbers, full-width line cursor,
  syntax highlighting, and selected-file or continuous all-files reading.
- Persistent PR state/title/branch comparison and aggregate totals; compact menus
  and contextual shortcuts, without hiding draft-safety status.
- Full-width file headers with aligned counts and pinned local review markers:
  `○` unreviewed, `✓` reviewed, `?` unavailable.
  Markers mirror the sidebar's `V` state and stay visible when folded or scrolled.
  When a file header scrolls out of view, the pane's top border shows the
  filename above the first visible line or thread, without covering any code.
  Gray hunk/omitted-context bands and shaded missing split cells distinguish
  omitted content from real empty source lines.
- Within-line changed-fragment emphasis in paired replacements, upright source
  text, and stronger syntax-role separation.
- Independent horizontal scrolling in files and diff, visible overflow arrows,
  Unicode-aware clipping, and fixed source gutters.
- Tree/flat file sidebar with status letters, aligned counts, collapsible folders
  and keyboard/drag resizing. Fresh profiles start wider; saved widths are retained.
- Selectable PR Description and individual Activity destinations, with sidebar
  dividers separating description, changed files and activity. Known activity
  IDs survive refresh; missing destinations return to Activity rather than code.
  Review and PR-comment cards use three lines: bold username + event type,
  right-aligned local date/time, and an overall message preview. Review children
  use one line each: `filename:line — comment preview`, with no individual time.
  Each child keeps its own reply/thread/source target; grouping grants no authority.
  Uniform bold
  keycap hints, a blank split seam, and a compact preview-friendly theme picker.
- Foldable diff files and manually toggled **local reviewed** marks with M/N
  progress. Marks persist per profile/repository/PR and exact base/head; changed
  revisions start at zero. They never stage comments, advance the `B` checkpoint
  or publish to GitHub. Unavailable patches retain their warnings when marked.
- All 65 bundled Hunk theme palettes in true color, with preview and persistence.
- Keyboard navigation, mouse file/source selection, and wheel scrolling.
- Concurrent API and local Git reads: recover missing text patches, expand
  context/full files, search the exact head repository, and compare against an
  explicit local reviewed-head checkpoint. Git progress has its own footer row
  above the bottom shortcut and draft-save status bar.
- Source-anchored inline-comment composers below the selected line, with
  independent multiline drafts, autosave, explicit staging and restart recovery.
  Overall messages and the review decision share a compact **Finish your review**
  form. Hovering a commentable source line reveals a right-edge `[+]`; enabled
  menu/button/keycap hit targets highlight without moving the cursor.
- A staged-review overview separates the always-included overall message,
  staged inline comments, excluded unstaged drafts, and blocked/old drafts.
  Compact raised dialogs preserve the safety footer; paged Help uses aligned
  key/action rows instead of a wall of shortcuts.
- Comment, approve, or request changes with a preview and explicit `y`
  confirmation. Only the overall message and staged inline comments are sent.
- Account/base/head rechecks, durable send intent, and conservative handling of
  failed or uncertain publication. Demo mode has no remote write path.

## Keys

| Key | Action |
|---|---|
| `Ctrl+p` or click a menu label | File / View / Navigate / Review / Help; arrows select, Enter runs the existing action, Esc closes |
| `Ctrl+o` / File → Open | Open `#42`, `owner/repo#42`, a repository, PR URL, or Actions run/job URL without restarting. Other HTTP(S) URLs and anchored deep links are explicitly labelled for your browser before Enter. |
| `Ctrl+k` / Navigate → PR stack | Native GitHub stack in authoritative order, current marker, and OPEN / DRAFT / MERGED / CLOSED status; arrows/wheel select, Enter/click opens any member, Ctrl+r refreshes, Esc closes |
| `Alt+Left` | Return to the previous qualified destination. Saved drafts survive; this is destination history, not a file/viewport bookmark. |
| `i` | Diagnostics, full profile/recovery details; arrows/PageUp/PageDown scroll, Esc returns |
| `Enter` | Open selected PR; edit selected draft |
| `j` / `k`, arrows | Move in focused pane |
| Vertical wheel | Scroll the pane under the pointer without changing its selected source/file/draft |
| `z` | Reveal/recenter the selected source once |
| `Tab` / `Shift+Tab` | Switch directly between files and diff; from drafts, return to diff |
| `PgUp` / `PgDn`, `g` / `G` | Page; first/last |
| `d` | Jump to selected file's diff |
| `p` / `P` | Jump to PR Description / Activity (also selectable in sidebar) |
| `w` | Open read-only CI Summary/jobs; Enter/Space on the sidebar CI root toggles failed-only/all checks |
| `[` / `]`, `{` / `}` in CI | Shrink/grow sidebar; previous/next attempt (current/latest-known shown) |
| `w` in CI | Focus the integrated runs/attempts/jobs tree for the loaded commit |
| `Tab`, `j` / `k`, `Enter` in CI | Switch tree/content focus; select exact tree item; toggle run/attempt or focus job content |
| `r` / `Ctrl+r` in CI | Retry the visible output failure, failed metadata, or selected check report; never refresh PR drafts |
| `s` / `S` in CI | `s` reads runtime summaries on the run Summary; `S` reviews cookie access. Consent: `y` on demand, `Y` adds prefetch, `x` revokes |
| `End` in CI content | Follow log tail; Up/Home/PageUp/wheel pauses, resize does not resume; in the tree, page/Home/End scroll only the tree |
| `n` / `N`, `Space` / `Enter` in CI logs | Select next/previous visible group; toggle its fold (or click the header) |
| `z` / `Z` in CI logs | Collapse / expand already loaded groups, without downloading every step |
| Ordinary scrolling in CI output | Read across bounded segments automatically, including reloading earlier content |
| `J` / `K` | Next / previous file; align its header at the top and reveal its tree entry |
| `F` | Fold/unfold selected file's diff, independently of sidebar folder folding |
| `V` | Toggle selected file's local reviewed marker; atomic save before changing progress |
| `h` / `l`, `Alt+←` / `Alt+→` | Scroll the focused pane horizontally (`Shift+arrows` also works); code is not soft-wrapped |
| `0` | Reset horizontal scroll in the focused pane |
| Horizontal wheel / `Shift+wheel` | Scroll horizontally in the pane under the pointer |
| `1` / `2` | Unified / side-by-side diff |
| `←` / `→` in split content | Choose left/right source cell; blank cells cannot be commented on |
| `v` | Selected-file / continuous all-files document |
| `m` | Rendered / raw Markdown |
| `f` | Tree / flat file sidebar |
| `Enter` / `Space` on folder | Collapse / expand |
| `[` / `]`; drag divider | Shrink / grow sidebar |
| `t` | Theme picker: `←` Light / `→` Dark; `↑`/`↓` or `j`/`k` preview within section; `Enter` save, `Esc` cancel |
| `/`, `n` / `N` | Search the loaded PR page (all files when enabled, not draft text); next/previous match |
| `o` / `O` | Local comparison with 30 context lines; again for full-file context; again or Esc returns |
| `Ctrl+f` | Literal repository search at the exact PR head, including unchanged files; Enter opens a hit |
| `Esc` in local reads | Source hit → prior results/query selection → original PR view |
| `Ctrl+g` | Pause background Git; resume/retry when paused or failed |
| `B` | Save an explicit **local** reviewed-head checkpoint; never publish a review |
| `b` | Show the net old-head → current-head changes since that checkpoint |
| `c` | Compose/edit a comment on the selected source line |
| `r` / `s` | Open Finish your review: message and Comment/Approve/Request changes |
| `D` | Drafts + staged-review overview; `Space` stages/unstages inline drafts; `PgUp/PgDn` or wheel over the preview scrolls its text |
| `C` / `e` | Toggle inline comments in diff / jump selected current inline activity to source |
| `R` / `T` | Reply to selected activity / compose a new PR conversation comment |
| `I` / `U` | Saved reply drafts / preview resolve or unresolve for the selected inline thread |
| `Ctrl+s` in reply editor | Save and preview reply; only `y` in preview sends |
| `Esc` in editor | Save text and return; never publish |
| `Ctrl+s` in editor | Save/stage inline comment; in Finish your review, prepare the exact preview |
| `A` | Open Finish your review with Approve selected, including an empty approval |
| `a` / `c` / `r` in preview | Choose approve/comment/request changes |
| `y` in preview | Confirm and publish |
| `Ctrl+r` | Refresh/retry current request |
| `x`; `Ctrl+x` in editor | Export private draft recovery JSON |
| `?` | Compact Help: `1`–`4` or `←/→` selects a page; arrows/PageUp/PageDown/wheel scroll; `Esc`/`?` closes |
| `Esc`, `q` | Back; quit (inside Help, `q` only closes Help) |

Enter inside an editor inserts a newline. Review text is not a conversation
reply; replies have separate drafts and confirmations. The review preview can be scrolled
with arrows/PageUp/PageDown or the wheel; it shows the checked decision, exact
base/head, literal overall message, each included inline comment and its
path/side/line, and the excluded unstaged count. Empty approval is valid; request
changes requires a message. Published review badges in Activity describe past
events, not an aggregate current approval/blocking status.
An inline composer occupies its source side in split view and reserves matching
space on the opposite side. It grows to eight text rows, then scrolls internally;
arrows/PageUp/PageDown or the wheel inside the editor move through its text.
On narrow split panes it uses the full content width **below** its anchor without
changing layout preferences. Reopening a saved comment reveals its exact file and
source side. Outdated/unavailable anchors use an explicitly **DETACHED** recovery
composer; they are not attached to a nearby line and publication remains validated.
While composing, outside clicks/wheel cannot move the source selection.
Reopening an inline draft unfolds its source file. File folds are temporary and
reset on PR/revision changes; they do not remove source from publication validation.
The reading pane allows trailing blank space so even a short final file can stay
top-aligned. Local reviewed marks live in a separate versioned progress file;
unreadable/unknown progress is preserved and marking is blocked, without blocking
draft editing. “Reviewed” is a manual reading aid, not verification of unavailable
content or GitHub's reviewed-file state.
Saved review comments remain in the draft overview. Qualified loaded remote
comments also appear in the source view; their rows remain read-only and cannot
be mistaken for source lines.
Below 55×12, editing/publication pause; `q` saves/quits and `x` exports.
View preferences live in `<host>/<account>/view.json`, separate from review drafts.
A corrupt/unknown preference file is preserved; views still work in memory but
preference saves are blocked until you repair or move that file while ght is closed.
Split replacement rows pair removed/added lines by order, not by semantic similarity.
Switching layouts preserves the selected source anchor, including left-side context.
`‹` / `›` at a clipped row's edges show that more text is available horizontally.
Files and diff keep independent offsets; moving sideways never changes comment
coordinates. Unmodified arrows still choose source sides in split diff.
Keyboard selection only moves the viewport when reaching an edge. Clicking a
visible line does not recenter it. Wheel scrolling may leave the selected source
offscreen; `c` then refuses to create a hidden-source comment until `z` reveals it
or you select another visible line. Explicit file jumps put the file header at
the top, including short final files with blank space below. Diff source
and hunk/file/gap landmarks survive reflow and late coloring; prose-only viewport
positions remain row-based when text rewraps.

### Syntax highlighting

Syntect with two-face's bundled grammars colors recognized filenames/extensions,
including Rust, Python and TypeScript/TSX. One owned worker colors source in the
background: the diff is immediately readable and commentable in plain text,
then gains colors without moving your cursor or replacing drafts. Styles are
cached across scrolling, resizing and layout changes. Obsolete snapshot/theme
results are discarded.
`similar` computes grapheme-level changed fragments on the same worker, pairing
removed/added lines in order within each changed run. A pair above 8 KiB, or
replacement work beyond 512 KiB per file, retains ordinary row coloring. Each
pair uses the library's 2 ms approximate-diff deadline; this is not a hard
worker/thread shutdown guarantee. These limits never remove source text.

API views start with patch context; local views can expand it. Old/new sides are parsed
separately; parsing resets at hunk gaps. Unknown syntaxes and parsing errors stay
plain. Lines over 16 KiB stay plain through the next hunk; after 512 KiB of source
per file the remainder stays plain. These limits affect colors, not readable
source, horizontal scrolling, or comment anchors.

### CI status, Summary, and job logs

CI follows the PR description and precedes Changes. The sidebar defaults to failed
checks; expand its root to see passed, running/queued, skipped, cancelled and
unknown checks. Color and text/glyphs communicate status together. The root
reports **failed checks**, not failed test cases: GitHub's generic Actions/Checks
APIs do not supply a test-case total. Partial feeds, unknown outcomes and active
workflows remain visible even when the failed-only tree has no children.

`w` opens a read-only view with one integrated Summary/run/attempt/job tree.
Select a check in the canonical sidebar and press Enter to open its mapped job
or external check output. The tree covers the exact loaded head, not all
repository history. Attempts stay pinned; a rerun never silently changes which
attempt's jobs or logs you are reading. Current-head counts remain independent
of the selected historical attempt.

Status/steps poll every five seconds while the selected run or any job is active; the
current-head summary refreshes every fifteen seconds while open or active, with
thirty-second backoff for errors/partial reads. Qualified partial metadata appears
progressively without erasing cached components. Exact-context reading state,
folds and horizontal position survive job switches and closing/reopening CI.
`r` retries the relevant read. Actual
step names/status remain visible before any log download. Completed steps start
collapsed; click their prominent **+** keycap or press Space to load output. This is
**live status polling plus log snapshots**, not guaranteed live console streaming.
`End` follows the loaded tail and opens the groups containing it; scrolling away
pauses. Nested explicit GitHub log groups remain separate from metadata-backed
steps. Active-job presentation defaults open; this does not change
log availability. `n`/`N` selects visible groups, `Space`/`Enter` or a header click
toggles one, and `z`/`Z` collapses/expands loaded output. Manual folding pauses follow;
explicit choices survive status polling, theme changes and resizing. Headers use
actual step identities; reconstructed output is explicitly distinguished below.

Step acquisition prefers the documented selective endpoint (zero-based position),
then a frozen completed-attempt ZIP member (actual step number). Archives may omit
step files and the selective endpoint may return 404. Ambiguous job-name mappings,
partial job lists, unsupported ZIP metadata and missing members prevent unsafe
member selection. There is no all-job log card: each activation stays with its
selected step. When neither exact source succeeds, a uniquely associated completed
job log can supply **Reconstructed from job log** output: a bounded scanner aligns
runner execution envelopes with ordered step metadata and returns only an
unambiguous, bracketed span. Command-prelude endings are not execution endings;
nested action commands stay within their parent step. Unresolved regions remain
locally unavailable rather than donating unrelated output to a neighboring step.
Reconstruction is a labeled reading aid, not authoritative per-line provenance
or support for every runner format. Its index is reused across selections;
known exact archive members take precedence. Explicit initial-read retry resets
acquisition, allowing newly available sources to be discovered.

Large output bypasses the generic 64 MiB collector. Private disk spools and
256 KiB / 8,000-line segments bound each read. The reader prefetches one adjacent
segment and retains a bounded neighborhood (768 KiB / 24,000 lines), protecting
visible body lines and carrying qualified folded headers. Ordinary scrolling
crosses boundaries; expanding an evicted folded group reloads its original body.
Loading, retry, limits and confirmed EOF appear at the affected edge. Loading
placeholders show downloaded body bytes / total when the server supplies a
validated size, or bytes received when it does not. Preparing/indexing are separate
phases, not download completion or log EOF. Progress stays visible despite source
horizontal scrolling; a bottom-edge step header temporarily carries its own compact
counter without moving the viewport. Readable content remains in place.
The underlying whole-job adapter uses validated HTTP 206 ranges, stable total size and a strong
ETag. Changed objects restart visibly rather than mixing bytes; missing/poisoned
spools replay from the origin under the same validator. This adapter is not a
per-step UI fallback. Archives require a
bounded full download and selected-member CRC check, not streaming ZIP extraction.
Raw acquisition and each spool are capped at 480 MiB. Expanded steps have no
four-output limit. Parsed reading data across active and cached views targets
64 MiB, with a 320 MiB accounted working ceiling including pending responses and
local-task scratch space (not an RSS guarantee). Offscreen data spills to a
process-private temporary cache capped at 512 MiB and restores automatically on
reading interest, preserving folds and typed reading bookmarks. A local failure
retains the last readable copy; `r` explicitly retries. Four cached reading views
and eight run details remain bounded, as do parser/context limits.

Original ANSI SGR colors and supported text styles survive decoding, paging and
backscroll. Standard palette colors use readable light/dark inks; explicit
indexed/RGB colors retain their values. Only typed styles reach the renderer:
OSC, cursor movement and other terminal-control commands are suppressed.

The selected job's exact **Check report** is fetched independently and rendered
as Markdown. Job/check/head/suite identity is validated; empty, unavailable,
refreshing and truncated states differ. Metadata transitions trigger a bounded
report refresh while keeping old content visible. These Checks fields are **not**
runtime `GITHUB_STEP_SUMMARY`.

On a **run Summary**, **s** opens a consent dialog for runtime job-summary
Markdown. All detected browser sources appear together, with Left/Right or click
selection: Chrome/Chromium browsers (including Comet), Safari's default profile
on macOS, or `GHT_GITHUB_USER_SESSION`. Read the one-page explanation and press
**y** for on-demand reads or **Y** to also prefetch summaries as you visit runs
(including while reading a job's logs), for **this ght session**.
Initial approval is required even with the
environment variable supplied; later **s** reads reuse permission. **S** reopens
cookie access; **x** there revokes it. Changing source/profile/account requires
approval again. Escape declines and Ctrl+g cancels the read. Native imports
may require Keychain/keyring access; Safari may require Full Disk Access.
macOS detection checks installed bundles in standard application folders, not
leftover browser-data directories; Linux detection checks browser-data roots.
The browser credential is account-wide, not read-only. Requests are GET-only to
github.com with redirects disabled, and the session must match the `gh` account.
Prefetch reads each visited run/attempt at most once per permission grant, with
up to 64 distinct visits and eight in-memory snapshots. It does not crawl other
runs, poll, or automatically retry failures/cancellations—even after cache
eviction. **s** explicitly refreshes/retries; **S** then **y** disables prefetch,
or **Y** renews its budget. No credential persistence. Temporary
cookie-store snapshots are removed on normal completion/cancel, but a crash can
leave private files behind.

See [consent, manual extraction, platform limits, and Comet test instructions](docs/design/039-cookie-backed-summaries.md).
See [prefetch scope and qualification](docs/design/040-summary-prefetch.md).
Native Comet summary reading has a user-confirmed macOS success; other
browser/OS combinations still need real-machine qualification. Automated tests
do not read personal browser stores. Safari named profiles and nonstandard
stores use the environment fallback.

Timestamp badges have a distinct background and show `[seconds.microseconds]`
relative to the first valid timestamp in the qualified job-log prefix, before
folding or paging. If that origin is unavailable, absolute timestamps remain
literal rather than silently rebasing each step.
Seven-digit fractional timestamps are converted using integer microsecond
truncation; clock regressions stay signed. Malformed/untimestamped text remains
literal. Line numbers are window-local; horizontal scrolling is retained.
No workflow is rerun, cancelled or executed.

An Actions run/job URL opens the same CI reader independently of a PR, including
push runs with no PR association. Job URLs pin the job's own attempt; run URLs
start at the latest attempt, or accept `/attempts/N`. A `?pr=N` hint never loads a
PR or authorizes review actions. `Esc`/`q` exits standalone CI. `--check` performs
read-only run/job/log diagnostics without opening the terminal. PR/archive/demo
and `--check-local` flags are rejected with Actions URLs. Missing/denied logs and
requested jobs absent from the bounded list remain explicit errors.

Summary uses run/job/step metadata, separately labeled check output, and optional
explicitly authorized runtime job-summary snapshots. Artifacts and parsed test
reports are not retrieved. Logs require a `gh` version supporting `api --allow-escape-sequences`
(qualified with 2.99); raw bytes remain captured in a child pipe and terminal
controls are removed before rendering. Reads cap runs/checks/jobs at 300 per
feed, check-output fields at 16,384 characters, and output windows at 1 MiB /
30,000 lines / 8,192 characters per line, with visible notices. ZIP indexing is
limited before allocation to an 8 MiB directory and 10,000 entries. Signed log
URLs and raw redirect diagnostics are neither persisted nor rendered.
Green status is not a required-check/mergeability verdict and does not prove
which ref a workflow executed.

### Themes

`--list-themes` lists the 65 named palettes; `--theme NAME` selects and remembers one.
The picker opens in the current theme's Light or Dark section. Vertical navigation
and the mouse wheel stay within that brightness group, including at the ends.
Use the left/right arrows or click a section tab to switch explicitly; each section
remembers its last preview while the picker is open. Clicking a theme previews it;
Enter saves and Escape restores the theme from before opening the picker.
These are Hunk's bundled Shiki-derived UI/diff palettes, including dark and light
variants. All 65 also have their named syntax palette from the pinned
`@shikijs/themes` **3.23.0** data, rather than a generic light/dark fallback.
Syntect/two-face still supplies the grammars; function-call/docstring scope
adapters reuse the named palette's colors. Text stays upright. This does not
claim identical tokenization to Hunk's Shiki grammars.

Token foreground alpha is flattened onto the theme's ordinary source background
at import, because terminal foregrounds are RGB. Raw syntax colors are retained
in the worker cache. Only visible spans receive a memoized contrast correction
against their **actual** diff, emphasis or cursor background, with a deliberate
3:1 colored-syntax floor; this is not a WCAG normal-text conformance claim.

Diff gutters remain distinct from empty split content. Half-block source rails,
theme-accent focus markers and stronger neutral separators distinguish panes.
The cursor blends each row's background 20% toward the theme foreground, retaining
added/removed tints and changed-fragment emphasis rather than replacing them with
flat gray. Sidebar/menu selection has a separate accent-tinted surface.
Composer and dialog borders explicitly paint their theme background. Blocking
popups use capped dimensions, a panel surface and clipped drop shadow with a
dimmed reading pane; the operational/safety footer stays visible. Theme preview
keeps the underlying theme undimmed. Attached inline composers remain embedded,
not floating dialogs.
Hunk's dynamic terminal-palette probing,
automatic light/dark switching, and custom theme extensions are not implemented.

Palette provenance: [modem-dev/hunk at 3958042](https://github.com/modem-dev/hunk/tree/3958042c691a51f26d3e52c86c3da515952f098e).
The generated data is in `assets/hunk-themes.json`; its upstream MIT notice is in
[`licenses/hunk-MIT.txt`](licenses/hunk-MIT.txt). Reproduction uses the pinned
checkout, TypeScript **5.9.3**, and the pinned Shiki theme package. Syntax data is
in `assets/syntax-themes.json`, with its MIT notice in
[`licenses/shiki-MIT.txt`](licenses/shiki-MIT.txt):

```sh
npm install --prefix /tmp/ght-theme-tools --ignore-scripts typescript@5.9.3 @shikijs/themes@3.23.0
TYPESCRIPT_PATH=/tmp/ght-theme-tools/node_modules/typescript \
  node scripts/import-hunk-themes.cjs /path/to/pinned-hunk
node scripts/import-syntax-themes.cjs /tmp/ght-theme-tools/node_modules/@shikijs/themes
```

## Your drafts and safety

### Background Git and local reading

API reading never waits for a clone-complete barrier. One separate owned worker
resolves the exact base/head comparison, fetches blobless shallow commits/trees
into an app-owned **bare** cache, then explicitly fetches needed blob objects.
No checkout, branch switching, repository code, hooks, external diff/textconv,
submodule initialization or LFS materialization is performed.

Recovery checks file identities and every available API source line against the
proposed old/new objects. Missing text patches must also match GitHub's reported
added/deleted counts. A historical merged comparison that cannot be qualified
stays unavailable; an empty local diff is not treated as proof of no PR changes.
Zero-text-edit rename metadata is still metadata, not verified byte equality.

Recovered patches are automatically shown in the normal document, labeled
**local Git / read-only**. They do not enlarge inline-publication eligibility:
only coordinates backed by the canonical API patch can be submitted. Expanded,
full-file, search-result and since-checkpoint views are read-only auxiliary views.
They preserve the original PR cursor, viewport, horizontal offset and preferences
on return. Context expansion retains the selected old/new source coordinate;
unchanged search hits use a neutral, single-column source view.
Auxiliary documents currently support `j/k`, Up/Down, PageUp/PageDown,
Home/End, `h/l/0`, split-side arrows, wheel scrolling, Esc and `Ctrl+g`;
`o` cycles context/full-file comparisons, not search hits or checkpoint diffs.
Recent context results are reused in a two-entry in-memory cache (at most 50,000
rows and 16 MiB decoded text across entries), scoped to the exact comparison and
paths. Oversized views remain readable but bypass this cache. Switching views
keeps one auxiliary syntax worker alive rather than joining/restarting it on
each keypress. Initial missing-object acquisition and large-file projection can
still take time; cached repeats avoid another Git read.
They inherit the layout selected before opening; menus, `/ n/N`, `z`, layout
toggles and modifier-arrow shortcuts remain canonical-PR-view controls.

Repository search is case-sensitive literal text, not a persistent index. It
explicitly prepares the head's regular-file blobs before searching. Binary files
and submodules are excluded; results stop at 500 with a **limited** label.
Errors/cancellation are never reported as a definitive zero-match result.

`B` advances the checkpoint only when explicitly requested. Opening a PR,
navigating and sending a GitHub review do not advance it. `b` compares the saved
head with the current head, not semantic range-diff; a base-only change is
disclosed even if the head diff is empty. Force-pushed heads are retained in the
cache when available. Missing old objects fail explicitly. A since-comparison
containing unsupported binary/symlink/gitlink/oversized content currently fails
as a whole rather than silently omitting it.

Cache objects and comparison evidence live under
`<host>/<account>/git-cache/`; durable checkpoint metadata is under
`<host>/<account>/reviewed/`. Neither is mixed with drafts or `view.json`.
There is no automatic cache eviction. Removing only the cache while ght is
closed preserves drafts/checkpoint metadata, but old unreachable objects may
then be impossible to reacquire.

Bounds: 120 seconds per Git command, 64 MiB command output, 16 MiB per text blob,
200,000 rows and 64 MiB decoded text per recovered/since result, 128 MiB for API
source verification, 1,000 files per since-comparison, and a 2 GiB cache threshold.
Disk is checked before/after commands and periodically during them; this is not a
byte-exact network-transfer cap. Preparation requires at least 512 MiB free.
Unsupported filtering fails rather than falling back to an unbounded full clone.
`Ctrl+g` cancels the owned process group. Work queues are bounded at four requests
and four replies; exact revisions, view/query identities and cancellation epochs
guard late results. Git status cannot replace save/send/export errors.

Large recovery projections use the same document builder on the Git worker.
Acceptance preserves the *current* source/landmark, not a request-time cursor.
If presentation changed meanwhile, current-state reprojection is still
synchronous; large auxiliary views and subsequent layout/reflow also remain
in-memory work. This is not a universal latency or million-line guarantee.

### Durable review drafts

Diagnostics (`i`) shows the actual state directory. The default comes from your OS
data directory (for example `~/.local/share/ght` on Linux). Override the root with
`--state-dir PATH`. Files live below
`<host>/<account>/<owner>/<repo>/<PR>.json`; demo uses a separate account.
Repository/account keys are normalized to lowercase.
The host defaults to `github.com`. Your existing `GH_HOST` is honored for
authenticated CLI proxies and is bound once to both API requests and the local
state namespace; different hosts never share draft files. Hostnames only (no
URL, path, or custom port). A proxy smoke does not qualify GitHub Enterprise.
PR URLs are GitHub.com-only: they reject other `GH_HOST` destinations, except
the managed `git-agent-proxy.perplexity.ai` GitHub.com transport, rather than
silently addressing another instance's same repository/PR number.

Multiple processes can share a state root, including viewing the same PR.
Draft saves compare the last observed file under a short write lock: conflicting
edits are retained in memory, never silently overwritten or merged. Export the
latest text (`Ctrl+x` in the editor, `x` outside), then **`Ctrl+r` explicitly
reloads the saved draft**. Further edits require a fresh export before reload.
Unchanged instances may refresh normally. A legacy exclusive-lock version must
be closed before using this version with the same profile.
Atomic replacement and flushes protect ordinary saves; Unix account directories
are mode 0700 and draft files 0600. Presentation preferences use last explicit
writer wins; local progress merges individual marks for the exact comparison.
Drafts contain private text in plaintext, **not credentials**, and are not a cache.
This is local persistence, not encrypted storage or cross-device backup.

- A corrupt/unknown draft is preserved and blocks editing, not silently reset.
- A failed save leaves the latest text in memory/editor; retry or export it.
- Drafts and comment anchors bind to **base and head**. A changed comparison
  blocks submission rather than silently moving comments.
- A send intent is saved before any review-creation POST. If the process dies or the reply is
  lost, the journal remains uncertain and **no automatic retry occurs**.
- A successful send clears only included compositions; unstaged drafts remain.
- A client-side revision check does not provide an atomic GitHub precondition.
  A change can still race the final request; this is not exactly-once delivery.

### Recover after a changed comparison or uncertain send

Conversation actions use `<PR>.conversation.json`, separate from
`<PR>.json` review drafts. `I` opens saved replies; `Ctrl+x` exports that book.
The same export-then-`Ctrl+r` recovery applies to concurrent reply conflicts.
After an uncertain reply, resolve, or unresolve, inspect GitHub first, close all instances,
then use `--archive-conversation` (with the same repo/PR/state-dir) to preserve
the book and journal before starting anew. Archival never retries a mutation.

1. Export with `x` (or `Ctrl+x` while editing). The status shows the private
   recovery file under your profile's `recovery/` directory. Copy it off-device
   if you need an independent backup.
2. For an uncertain send, inspect the PR on GitHub for the review before doing
   anything that could resend it. An error does not prove the POST failed.
3. Close all ght instances using this profile, then explicitly archive the old active draft:

   ```sh
   ght OWNER/REPO --pr 123 --archive-draft
   # Include the same --state-dir if you used one.
   ```

   This preserves all original bytes, including the publication journal, in a
   separate archive. It does not delete any review from GitHub.
4. Reopen and compose a new review against the current comparison, recovering
   text from the archive/export as appropriate. **Do not duplicate a review
   that is already on GitHub.**

There is no automatic reconciliation, reanchoring, or "force resend" button.
Keep archives until you have verified the outcome.

## Deliberate limits

- Terminal only, GitHub.com via authenticated `gh`; Enterprise is unqualified.
- No general Git history browser, semantic range-diff or million-line performance
  claim. The all-files projection is held in memory.
- File endpoint bounded at 3,000; discussion categories bounded at 300 entries.
  Missing/incomplete patches get a compact coverage summary, `!` sidebar markers
  and file-local explanations; `i` lists details. They cannot be commented on.
  Renames with explicit zero textual-change counts show rename metadata, not
  a missing-patch error; this does not establish byte-identical file contents.
  Parsed patch counts must match GitHub's added/deleted counts. A warning
  is not evidence that every API omission has been detected.
- Activity shows the three loaded comment/review feeds, not commit/push events
  or aggregate review status. Thread metadata reads are bounded at 300 threads,
  checking PR/base/head on every page and once afterward. Root-only GraphQL
  comment lookup is not a full thread-body fetch; REST feeds supply bounded
  bodies. Unmapped/outdated entries remain readable in Activity. No issue
  browsing or per-thread collapse yet. Resolve/unresolve requires qualified
  thread metadata, the respective permission, and explicit confirmation.
- Inline replies, new PR conversation comments, and resolution use independent
  frozen previews, account/target preflight, durable intent, and checked receipts.
  Permission can change after preflight; failed/ambiguous outcomes stay uncertain.
  No automatic retry or exactly-once guarantee. Wire behavior is tested with
  functional APIs, not live remote mutations.
- Inline-comment activity includes a small unified excerpt of GitHub's recorded
  `diff_hunk`, with old/new line numbers and added/removed coloring. It is not
  today's file and cannot create new review comments. Partial/outdated, missing,
  malformed and over-budget context are labeled explicitly; previews show at most
  nine source lines from recorded hunks within 64 KiB / 4,096-line limits.
  Timezone labels follow the event's DST state; a zone name is used when its tzdb
  abbreviation is numeric. Failed local-zone discovery is labeled, with UTC as
  an explicit fallback rather than guessing an abbreviation.
- Markdown tables can extend past the prose measure: a bounded 128-column
  layout preserves short columns and gives the remaining room to long cells.
  Use `h/l` to read wider tables. Mixed HTML tables reserve readable text widths
  before distributing remaining space; complex HTML retains the parser's
  fallback rather than claiming browser/CSS layout parity.
- No images in activity comments, remote reviewed marks, or per-PR resume store.
- `/` searches the loaded PR page, not the draft overview; `Ctrl+f` searches the
  exact head tree.
- API commands have a 45-second timeout and a 64 MiB output limit. Unix process-group
  cancellation also terminates pipe-holding CLI descendants. No blind write
  retries. Description/diff reading does not wait for discussion feeds; diff
  editing still waits for file pagination and base/head revalidation.
- `--timings` reports phase readiness since launch (after terminal exit, or during
  the headless check's completion). Exact latency depends on GitHub/gh/network.
  No matched subsecond benchmark against Hunk is claimed.
- Tested on Linux; macOS/Windows/SSH/tmux are not yet qualified.
- Review wire contracts are tested without live GitHub writes. No unrelated
  PR receives test comments or approvals.

## Develop and verify

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release --locked
python3 tests/pty_smoke.py target/release/ght
cargo run --release --example render_bench
cargo run --release --example syntax_bench
```

Replay the public [FlashInfer #6584](https://github.com/flashinfer-ai/flashinfer/pull/6584)
stress case through the real parser, application, syntax worker and renderer:

```sh
bash scripts/capture-stress-pr.sh /tmp/ght-6584
cargo run --release --example stress_pr -- /tmp/ght-6584/header.json /tmp/ght-6584/pages.json
# Optional native inspection; temporary drafts, no network/publication:
cargo run --release --example stress_pr -- /tmp/ght-6584/header.json /tmp/ght-6584/pages.json --view
```

The capture is unauthenticated and read-only. Replay timings exclude network
acquisition and exercise only the patches GitHub returns, not omitted content.
For the qualified snapshot, all 518 filenames load but 19 changed-file patches
are absent (97,026 changed lines); 8 additional files expose only zero-text-edit
rename metadata. See [exact evidence and limits](docs/design/012-large-pr-coverage.md).
Color completion updates existing cells rather than rebuilding the document.

For real public Git qualification against that captured snapshot (no review
publication), pass the merge base verified by the public compare endpoint:

```sh
cargo run --release --example local_stress -- \
  /tmp/ght-6584/header.json /tmp/ght-6584/pages.json \
  6eb3221c969fc681f64bf5b04a34e534abd427e9 /tmp/ght-local-6584
# Append --view for native inspection, or --search 'literal text'.
```

This second harness uses the production owned Git lane and event driver.
Its profile persists cache/checkpoints for cold/warm comparisons; API publication
is disabled. See [local-Git evidence and limits](docs/design/013-local-git.md).

Rust test bodies live in separate files: `tests/unit/` for private component
contracts, `tests/review_contract.rs` for composition. Real filesystem and
Ratatui test-backend tests run without credentials. The handwritten API fake
models remote revisions/account and accepted payloads; no mock framework,
monkeypatch, or global application state is used.

See [the engineering plan](docs/design/000-engineering-plan.md) and
[prototype qualification](docs/design/008-prototype-qualification.md) for scope,
review corrections, measurements, and remaining validation limits.
The [reading iteration](docs/design/009-reading-iteration.md) records subsequent
layout, loading, Markdown, theme, and interaction qualification.
The [reading polish](docs/design/010-diff-reading-polish.md) covers syntax,
section dividers, direct pane/file navigation, and horizontal overflow.
The [contrast and inline-composition pass](docs/design/014-contrast-and-inline-composition.md)
records source-anchored editing, named syntax palettes, stronger visual cues,
regression coverage and qualification.
The [thread interaction slice](docs/design/023-inline-thread-interactions.md)
records current-source jumps, toggleable comments, file counts, independent
reply/resolve confirmation, concurrency safeguards, and qualification limits.
See [split inline comments](docs/design/024-split-inline-comments.md) and
[main-diff review markers](docs/design/025-file-review-markers.md) for pane
placement, pinned local progress, and their composed rendering regressions.
