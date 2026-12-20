# ght for the browser

[Open ght](https://abcdabcd987.github.io/ght/) to start with the offline example. Press **g** (Go to) to enter `owner/repo`, `owner/repo#123`, a GitHub pull request, issue, Actions run or job URL. The file tree and flat list show per-file additions and deletions alongside totals for the loaded comparison. The [check workflow](../.github/workflows/check.yml) publishes only the tested `web/dist` from `master` to GitHub Pages.

## Open a GitHub link in ght

Replace `https://github.com/` with `https://abcdabcd987.github.io/ght/`. For example, [Rust PR #167866 on GitHub](https://github.com/rust-lang/rust/pull/167866) opens at [the same path in ght](https://abcdabcd987.github.io/ght/rust-lang/rust/pull/167866). You can also paste either URL into **Go to**. The address updates as you navigate, so you can bookmark a comparison or use Back and Forward.

- **Reviews:** `/pulls`, `/pull/123`, `/pull/123/files` (diff focus), `/issues` and `/issues/123`. The shortcut `owner/repo` still opens the PR list, while the full repository URL opens Code.
- **Actions:** `/actions`, `/actions/runs/123`, `/actions/runs/123/attempts/2` and `/actions/runs/123/job/456`. A `?pr=123` hint keeps the return link to a PR.
- **Code:** `/tree/REF/path` and `/blob/REF/path`. For a branch containing slashes, use a commit permalink or encode the slashes inside REF as `%2F`. Links identify destinations, not search filters, scroll positions, or individual GitHub comment anchors.
- **Offline:** The built-in example uses `?demo=1` to distinguish it from a real repository. Local snapshots do not put their identities or contents in the URL.

## GitHub access

Public reading works without signing in. For private repositories or a higher API limit, use **Settings → GitHub token** or **Go to → Add GitHub token**. Use a fine-grained personal access token with read-only access to just the repositories and features you need (pull requests, contents, issues or Actions). The browser checks the account with GitHub and sends the token only to `https://api.github.com`. There is no credential proxy or remote terminal.

On an open PR choose **Mark ready for review** or **Convert to draft** beside its status, or press `D`. Confirm the repository, PR and account. This requires Pull requests write permission and a role allowed to make that change. The browser rechecks the PR and revisions, saves the intent locally, then sends one [GitHub GraphQL mutation](https://docs.github.com/en/graphql/reference/pulls). If the outcome is uncertain, use **Check GitHub** to read the current status without repeating the write. The demo changes only until reload. Snapshots are read-only. The browser never submits your review, comments or replies.

**Save in this browser** keeps the token encrypted in a separate IndexedDB database using a non-exportable AES-GCM key stored alongside it. That avoids plaintext settings or exports, but is not a password lock. Other scripts on the same origin, including other Pages projects on the same host, could use that key. For sensitive work use a dedicated trusted origin, a local build or the offline snapshot flow. Uncheck Save for tab-only access. **Remove token** forgets it locally, not on GitHub, and preserves drafts.

Authenticated reads bypass ght’s public caches. Drafts and viewed marks are separate per GitHub account and contain local plaintext, potentially including source. Tokens and draft text are never added to links. Like other browser URLs, paths including private repository and file names can appear in browser history and reach the site host on direct loads and refreshes. Use a trusted local build if that metadata must stay local. Sharing a link does not grant access. Reloading with the same saved connection reopens the destination; history from a removed or expired tab-only connection does not automatically retry under another identity.

An opened PR can use temporary GitHub image URLs matched to attachment UUIDs from that PR’s rendered description. Image requests never carry the API token. If GitHub does not provide a matching URL, or a relative image needs private repository access, try the native snapshot flow below.

## Filter pull requests and issues

Press `f` in either list to search a title, an `@author` or an exact `#number`. Choose Open, Closed or All; PRs also offer Draft, Ready and Merged. **Author** and **Label** sit beside the status selector. Pick a suggestion from the list, or type a login or label and press Enter. **Author → Me** uses your connected GitHub account (maya in the demo). Signed-in PRs also offer **Review requested from me**. Click a filter chip to remove it or **Reset** to restore the open list. Direct issue links bypass filters.

The default view reads the first 50 open feed entries (the issues feed excludes PRs after loading). Other searches use [GitHub Search](https://docs.github.com/en/rest/search/search) across the repository, showing up to 50 matches and the reported total. Number lookups go directly to the item and apply your filters. Filters are saved as plaintext in IndexedDB by account, repository and list, separately from downloads, settings exports and URLs.

With caching enabled, ght shows recent results while refreshing and labels them if offline. It keeps up to 12 lists of at most 1 MiB each, reused for up to seven days. Public lists use Cache Storage directly; signed-in results are encrypted with the saved connection’s key, or held only in memory for tab-only access. Profile pictures load near the viewport from GitHub’s public avatar CDN without tokens or referrers. Up to 128 thumbnails of at most 64 KiB each are reused for 24 hours. Missing photos fall back to generated icons. **Settings → Clear downloads** clears results and pictures without removing filters or drafts.

## Run a trusted local build

Install a current Rust toolchain and Node.js (Node 24 in CI). Use the exact wasm-bindgen CLI version pinned by [core/Cargo.toml](core/Cargo.toml). From this directory:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version '=0.2.129' --locked
npm ci
npm run build
npx vite preview --host 127.0.0.1 --port 4173 --strictPort
```

Visit [the local preview](http://127.0.0.1:4173). For development, run `npm run wasm` after Rust changes and `npm run dev` for Vite. Serve only `dist/` for static deployment. Keep the origin (including port) stable to reuse drafts.

For a subdirectory deployment set `GHT_BASE=/ght/` when building and testing, and serve `index.html` for unknown paths. GitHub Pages uses the same shell as `404.html` so the browser can open a nested URL directly; the initial HTTP response is still a 404. For an embedded preview without a fallback, `npm run build -- --base=./` keeps the route in the URL fragment instead.

## Read and review

- **Orientation:** The PR title and description scroll away. The current filename stays at the top of the diff until the next file takes its place. Use `F` to fold that file. Choose **PR description** in the sidebar or press `Home` to return to the top, even in diff focus. Select a comment preview below the file tree to jump to the message, then press `Enter` to draft a reply.
- **Description images:** Open Stack → #129 for the sample SVG. Click a picture to enlarge it and press Escape to close. Public reviews show Markdown and HTML images from GitHub, including uploads and revision-relative repository files. The browser prompts before loading third-party images or additional images beyond the first eight. SVG files render as images, never as page markup.
- **Navigate:** Select a PR for a preview, then open it. Use the file tree, `f` to filter paths, `/` to search loaded patches, `n` / `N` to repeat, and `j` / `k` to move through lines. Use `1` / `2` for unified/split, `b` to show files, `d` for diff focus, and `v` to toggle local progress. Press `?` for the key guide, `,` for settings.
- **Draft:** Click the + on a line or select it and press `c`. Stage individual comments. The review popup (`r`) holds the overall message, decision, staged lines, backup and handoff. Conversation notes, replies and unstaged comments stay separate; they are included in the backup, not the native review. A backup is recovery JSON, not a file to feed to the native importer.
- **Storage:** Drafts, reviewed files and settings use IndexedDB. Drafts are scoped to source, repository, PR, head and base. A new comparison starts fresh, including viewed marks; use Older drafts to recover earlier text. Compare-and-swap preserves an existing record if another tab writes first. Unreadable data is never replaced. Site data is browser-managed, not a permanent backup. If the footer says Session only, Conflict or Unreadable, use **Review → Save backup** before leaving. Browser downloads may contain private text and source.
- **Cache:** OPFS stores at most 32 MiB of verified public Git blobs plus the last eligible public comparison up to 8 MiB. The latter can be read on network failure with a cache timestamp, without claiming fresh checks or activity. Settings can disable future caching, request persistent browser storage, clear downloads without touching reviews, or export/import the same settings as JSON. Embedded pages may have neither IndexedDB nor OPFS. Offline example means no GitHub access is needed after the app loads, not an installable offline site.

## Private reviews and native handoff

Build the [native client](../README.md) from the same revision. Only open private snapshots in your own trusted localhost build. The hosted preview has no snapshot picker. Use a private directory outside the repository and outside any served folder.

```sh
ght OWNER/REPO --pr 123 --web-snapshot pr.json
# In localhost ght: Go to → Open local snapshot → choose pr.json.
# Compose and stage comments, then Review → Export review.
ght OWNER/REPO --pr 123 --import-web-review review-123.json
ght OWNER/REPO --pr 123
```

The CLI uses existing GitHub CLI access. The snapshot includes PR metadata, discussion and API patches; it is not a checkout. Opening one makes no repository requests. Native import re-reads the PR, checks both revisions and every staged source anchor, and saves only a new draft. It refuses an existing draft or journal; use a separate `--state-dir` for both import and subsequent native review if needed. Reinspect the draft and choose the decision again in the terminal. Neither file operation publishes anything. Never put these files under `dist/` or commit them.

Snapshots can also contain private image bytes. For GitHub.com user attachments, the CLI requests the rendered description, checks the PR number, head and original Markdown, and matches each GitHub CDN image by its upload UUID. The browser needs neither GitHub credentials nor temporary download URLs. Simple relative image paths are read at the PR head. Up to eight PNG, JPEG, GIF, WebP or SVG images are included (4 MiB each, 12 MiB combined, within the 32 MiB snapshot limit). Missing, unsupported or oversized images keep their text fallback. The reader never fetches missing snapshot images. Use `ght --demo --pr 43 --web-snapshot diagram.json` to try this offline.

To try the round trip without network access, use `ght --demo --web-snapshot example.json`, export from the localhost reader, then `ght --demo --state-dir ./test-state --import-web-review review-42.json`. This is the native fixture, distinct from the browser's built-in example.

## Architecture and current limits

- **Rust:** [core](core/src/lib.rs) compiles the native domain, CI summary and GitHub patch validator into a worker-owned WASM comparison. It validates destination identities, hunk counts and source anchors, pages rows to the renderer, searches and checks review proposals. Only the native app submits reviews. The browser’s sole GitHub write is the separate, confirmed readiness action.
- **Rendering:** React uses semantic HTML, normal textareas, Markdown without raw HTML injection, and a virtualized list of 64-row source blocks plus neighboring blocks. Description image tags are parsed for image attributes only. Highlighting follows plain text in the worker, with up to 96 preceding patch lines per side input and size cutoffs. Split alignment is local to each block. Selection copying filters out decorations and the opposite pane within the mounted area, not arbitrary ranges across unmounted blocks. The full parsed comparison still occupies worker memory.
- **Bounds:** GitHub reads validate head and base again after file pagination. At most 3,000 files, 32 Mi code units of patch text, 16 MiB per parsed patch and 1.2 million parsed rows are attempted. Snapshots are limited to 32 MiB, native review imports to 2 MiB. Missing or invalid patches are labeled. For visible files, the reader attempts a bounded, read-only comparison of Git blobs at the merge base and head, with a 1 MiB UTF-8 limit per blob. Only complete original API patches grant anchors. There is no browser-local pack engine, worktree, full clone, or guarantee of recovering every file in an API-truncated comparison.
- **GitHub:** Lists are bounded first pages. Stack candidates are branch-name matches, not proven dependencies. Actions displays run, attempt, job, step status and available check output. Direct whole-job text responses stream up to 2 MiB; redirects, authorization requirements and CORS can prevent log access. There is a GitHub link, not native per-step log or live-stream parity. A server-side gateway still needs the [D12 trust decision](../docs/questions/001-decision-register.md).
- **Qualification:** Tested in Chromium 147 on Linux at desktop and phone-sized viewports. The synthetic million-line test opens a single added file of short lines, finds its final line and checks that fewer than 600 source nodes are mounted. This is not a Linux-scale clone, arbitrary-line-length, memory ceiling or cross-browser performance claim.

## Verify

```sh
cargo fmt --manifest-path core/Cargo.toml --check
cargo clippy --manifest-path core/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path core/Cargo.toml --locked
npm run format:check
npm run build
npx playwright install chromium
npm test
```

The browser suite uses the built site, isolated browser storage and fixture HTTP responses, not live publication. The native handoff tests run under the root Cargo suite.
