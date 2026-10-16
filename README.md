# ght

A small Rust terminal client for reading and reviewing GitHub pull requests.
This is an **iterating prototype**, not the whole [product specification](docs/000-index.md).

## Try it

You need a current Rust toolchain and, for live repositories, the
[GitHub CLI](https://cli.github.com/) authenticated to GitHub.com.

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
```

## What works

- Open PR list (first 100), direct PR number or HTTPS GitHub PR URL.
- Progressive reading: description first, revision-validated diff next, discussion
  last. Direct PR startup combines account and metadata into one GraphQL read.
  Header-only views are read-only until the validated diff arrives.
- Rendered Markdown descriptions/discussion, including tables, and a raw toggle.
- Conversation comments, reviews, and inline comments, grouped by category.
- Unified or side-by-side patches, source line numbers, full-width line cursor,
  syntax highlighting, and selected-file or continuous all-files reading.
- Persistent PR state/title/branch comparison and aggregate totals; compact menus
  and contextual shortcuts, without hiding draft-safety status.
- Full-width file headers with aligned counts, gray hunk/omitted-context bands,
  and shaded missing split cells (distinct from real empty source lines).
- Within-line changed-fragment emphasis in paired replacements, upright source
  text, and stronger syntax-role separation.
- Independent horizontal scrolling in files and diff, visible overflow arrows,
  Unicode-aware clipping, and fixed source gutters.
- Tree/flat file sidebar with status letters, aligned counts, collapsible folders
  and keyboard/drag resizing. Fresh profiles start wider; saved widths are retained.
- All 65 bundled Hunk theme palettes in true color, with preview and persistence.
- Keyboard navigation, mouse file/source selection, and wheel scrolling.
- Multiline overall-review and independent inline-comment drafts; autosave,
  explicit staging, and restart recovery.
- Comment, approve, or request changes with a preview and explicit `y`
  confirmation. Only the overall message and staged inline comments are sent.
- Account/base/head rechecks, durable send intent, and conservative handling of
  failed or uncertain publication. Demo mode has no remote write path.

## Keys

| Key | Action |
|---|---|
| `Ctrl+p` or click a menu label | File / View / Navigate / Review / Help; arrows select, Enter runs the existing action, Esc closes |
| `i` | Diagnostics, full profile/recovery details; arrows/PageUp/PageDown scroll, Esc returns |
| `Enter` | Open selected PR; edit selected draft |
| `j` / `k`, arrows | Move in focused pane |
| Vertical wheel | Scroll the pane under the pointer without changing its selected source/file/draft |
| `z` | Reveal/recenter the selected source once |
| `Tab` / `Shift+Tab` | Switch directly between files and diff; from drafts, return to diff |
| `PgUp` / `PgDn`, `g` / `G` | Page; first/last |
| `d` | Jump to selected file's diff |
| `J` / `K` | Next / previous file, staying in the diff; reveal its tree entry |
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
| `t` | Theme picker: `j`/`k` preview, `Enter` save, `Esc` cancel |
| `/`, `n` / `N` | Search the displayed document (all files when enabled); next/previous match |
| `c` | Compose/edit a comment on the selected source line |
| `r` | Compose overall review message |
| `D` | Show/focus drafts; `Space` stages/unstages an inline draft |
| `Esc` in editor | Save text and return; never publish |
| `Ctrl+s` in editor | Save; also stage an inline comment |
| `s` | Preview a comment review (needs text or staged comments) |
| `A` | Preview an approval, including an empty approval |
| `a` / `c` / `r` in preview | Choose approve/comment/request changes |
| `y` in preview | Confirm and publish |
| `Ctrl+r` | Refresh/retry current request |
| `x`; `Ctrl+x` in editor | Export private draft recovery JSON |
| `?`, `Esc`, `q` | Help; back; quit |

Enter inside an editor inserts a newline. Review text is not a conversation
reply. Thread reply publication is not implemented. The preview can be scrolled
with arrows/PageUp/PageDown; it shows exactly which staged comments are included.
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
or you select another visible line. Explicit file jumps center once. Diff source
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

Only patch context is available, not whole files. Old/new sides are parsed
separately; parsing resets at hunk gaps. Unknown syntaxes and parsing errors stay
plain. Lines over 16 KiB stay plain through the next hunk; after 512 KiB of source
per file the remainder stays plain. These limits affect colors, not readable
source, horizontal scrolling, or comment anchors.

### Themes

`--list-themes` lists the 65 named palettes; `--theme NAME` selects and remembers one.
These are Hunk's bundled Shiki-derived UI/diff palettes, including dark and light
variants. Syntax token colors use matching two-face families where available and
a dark/light fallback otherwise, with contrast adjustment for diff and selection
backgrounds; this is not identical to Hunk's Shiki token styling.
Reading chrome uses neutral selection/gap surfaces, a readable blue focus cue,
and Hunk-derived changed-fragment backgrounds. GitHub themes add explicit
keyword/function/parameter/string roles; comments/docstrings are upright.
Hunk's dynamic terminal-palette probing,
automatic light/dark switching, and custom theme extensions are not implemented.

Palette provenance: [modem-dev/hunk at 3958042](https://github.com/modem-dev/hunk/tree/3958042c691a51f26d3e52c86c3da515952f098e).
The generated data is in `assets/hunk-themes.json`; its upstream MIT notice is in
[`licenses/hunk-MIT.txt`](licenses/hunk-MIT.txt). Reproduction uses the pinned
checkout and TypeScript **5.9.3**:

```sh
npm install --prefix /tmp/ght-theme-tools --ignore-scripts typescript@5.9.3
TYPESCRIPT_PATH=/tmp/ght-theme-tools/node_modules/typescript \
  node scripts/import-hunk-themes.cjs /path/to/pinned-hunk
```

## Your drafts and safety

The status bar shows the actual state directory. The default comes from your OS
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

One process owns a state root at a time. Atomic replacement and flushes protect
ordinary saves; Unix account directories are mode 0700 and draft files 0600.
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

1. Export with `x` (or `Ctrl+x` while editing). The status shows the private
   temporary file. Copy that file somewhere durable if you need a backup.
2. For an uncertain send, inspect the PR on GitHub for the review before doing
   anything that could resend it. An error does not prove the POST failed.
3. Exit ght, then explicitly archive the old active draft:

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
- API-only reads: no background clone, general cache, full-file completion,
  or million-line performance claim. The all-files projection is held in memory.
- File endpoint bounded at 3,000; discussion categories bounded at 300 entries.
  Missing/incomplete patches get a compact coverage summary, `!` sidebar markers
  and file-local explanations; `i` lists details. They cannot be commented on.
  Renames with explicit zero textual-change counts show rename metadata, not
  a missing-patch error; this does not establish byte-identical file contents.
  Parsed patch counts must match GitHub's added/deleted counts. A warning
  is not evidence that every API omission has been detected.
- Discussion is grouped rather than chronological and not inserted into source
  hunks. No commits timeline, CI status/logs, issues, or conversation replies yet.
- No source-aware clipboard, images, remote reviewed marks, or per-PR resume store.
- Search is the displayed loaded document, not a repository-wide index.
- A command has a 45-second timeout and a 64 MiB output limit. Unix process-group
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
