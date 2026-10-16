# Initial native implementation research

> Imported from Project Files `research/implementation-research.md`, lines 1–251 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

Research date: October 10, 2026, initial native-focused pass. This report records the earlier terminal/library investigation; the current cross-platform proposal and new survey are in [architecture survey](../design/001-direction-and-survey.md), and user-visible requirements are in [product requirements](../spec/001-product-direction.md).

Status after the large-repository/browser requirements: Rust and browser WASM support are required, not optional stack recommendations. The native Tokio/SQLite/system-Git proposals below are native-host candidates only; they do not define the portable core, browser renderer, browser storage, or browser authentication. The new design takes precedence on nonblocking multi-source reading with automatic background repository preparation, optional worktrees, rendering boundaries, settings, onboarding, and current-software targeting; older crate-version suggestions here must be requalified rather than frozen as the target stack.

Acquisition clarification: “no full-clone prerequisite” means reading must not wait for preparation, not that automatic cloning is prohibited. The current direction is ready-local reads first, APIs for foreground misses, automatic full clones for suitable small repositories or bounded strategies for large ones, and progressive same-revision local reuse; exact strategies and thresholds remain to be qualified.

Five concurrent investigations originally covered terminal UI, documents/local Git, GitHub reviews, runtime/persistence, and CI logs. These source-backed findings remain background research, not approved dependencies or demonstrated performance.

## Executive recommendation

Build a Rust application around reusable terminal and infrastructure libraries, but keep the source document, review state machine, and acquisition policy as explicit application-owned components. The central risk is not drawing a TUI: it is preserving source identity, drafts, reading position, and responsiveness while content, layout, and remote state change independently.

Proposed stack: Ratatui/Crossterm for the shell; Tokio for I/O; a bounded application-owned CPU pool; SQLite/rusqlite for persistence; an explicit GitHub adapter; and system Git behind a narrow local-repository interface. These are recommendations to qualify, not a tested lockfile or a claim of million-line performance.

The companion decision register separates user-owned support/workflow choices from engineering choices that should be settled by evidence. Do not start by asking the user to select every crate.

## Design implied by the UX

The most consequential architectural choices follow directly from the required behavior. None of the following should be delegated to whichever widget happens to be easiest to use.

### One source model, several presentations

- **Source snapshots:** Identify a document by host, account context, repository, pinned revisions, comparison policy, and completeness. A source anchor names a snapshot, path, side, and logical source position; it is never a terminal row.
- **Independent presentations:** Continuous PR page, diff focus, single/all files, unified/split, full/limited context, and wrapping are views over the same source identities. Switching presentation must not rewrite draft anchors.
- **Mixed document blocks:** Model prose, timeline events, code hunks, comments, and editor placeholders as addressable blocks. A viewport obtains visible block fragments rather than building one giant styled string or one widget per document line.
- **Selection and clipboard:** Store selection endpoints in source coordinates. Convert hit tests from terminal cells through grapheme/tab/wrap mapping, and copy from underlying source without gutters, other panes, comment blocks, or display-only line breaks.
- **Reading position:** Store a semantic anchor plus intra-block offset, not an absolute global scroll-row count. When layout or content changes, preserve that anchor and surface a fallback if its target disappears.

### Narrow ownership, explicit composition

Use a small number of modules initially, not a workspace crate for every proposed boundary. The composition root owns concrete dependencies and supplies only the capabilities each component needs.

| Owner | Owns | Must not receive |
|---|---|---|
| Terminal shell | Input normalization, focus, hit testing, permanent chrome, paint | Credentials, SQL, Git operations |
| PR/review workflow | Typed actions, current snapshot, staged review state, presentation state | Raw HTTP responses or terminal escape sequences |
| Acquisition coordinator | Cache/API/local readiness, identity matching, completeness | Editor contents or publication authority |
| Document engine | Source/display indexes, anchors, search and style caches | Network credentials or draft persistence |
| Draft/publication service | Independent compositions, acknowledged save revisions, submission journal | Cache-eviction authority |
| Workspace owner | App-owned objects/worktrees, ownership records, leases, recovery | User-checkout mutation authority |
| Task coordinator | Priority, budgets, deduplication, cancellation and result routing | Review-body semantics or renderer internals |
| Provider adapters | Protocol translation and capability reporting | Global application state |

Prefer concrete types and ordinary composition inside each module. Introduce consumer-owned traits at meaningful effect boundaries, such as draft storage, publication, object reading, clock, and task execution; do not create a registry or trait around every helper.

### Remote and local are acquisition paths, not competing semantic implementations

Normalize both paths into revision-bound document values. A matching local result may fill missing data or replace an equivalent representation, but must not silently substitute a newer head or alter what a comment refers to.

- **Readiness:** Track exact objects/comparisons, not “repository exists.” API acquisition can proceed while local preparation is pending.
- **Completeness:** Keep complete, partial, unavailable, and failed states distinct. Missing API patches are not empty files.
- **Comparison identity:** Include base/head and merge-base versus direct-comparison semantics. Different algorithms may produce different hunk boundaries without changing source identity.
- **Progress fingerprint:** Bind a reviewed marker to the affected file's old/new identities, paths, relevant modes, and comparison semantics. An unrelated file changing should not clear it; base-side changes also matter.
- **Workspace safety:** Read objects without checkout when possible. Own temporary worktrees explicitly, hold leases during use, and never mutate the user's active branch/index/worktree as a viewing operation.

## Terminal stack and reusable libraries

Ratatui is the leading shell candidate because its immediate-mode rendering and changed-cell output fit an explicit view-state boundary. Its terminal buffer diffing saves terminal writes, but does not by itself eliminate the cost of constructing an entire document every frame ([Ratatui rendering internals](https://ratatui.rs/concepts/rendering/under-the-hood/)).

The decisive limitation is `Paragraph::scroll((u16, u16))`: an absolute wrapped-row offset above 65,535 cannot be represented by that API. This is a reason to own the global viewport, not a reason to reject Ratatui; small visible fragments can still use reusable widgets ([Paragraph API](https://docs.rs/ratatui/latest/ratatui/widgets/struct.Paragraph.html)).

| Area | First candidate and verified capability | Design recommendation / qualification |
|---|---|---|
| Shell | Ratatui with Crossterm; the 0.30 family separates core, widgets, and backends ([release design](https://ratatui.rs/highlights/v030/)). | Start with the 0.30 Ratatui / 0.29 Crossterm family as a candidate graph, not independently floating latest versions. Verify every widget's dependency compatibility and toolchain requirement. |
| Comment editors | `ratatui-textarea` supports multiline input, soft wrapping, undo, selection, and `input_without_shortcuts()` ([editor documentation](https://docs.rs/ratatui-textarea/latest/ratatui_textarea/)). | Own draft identity and save state outside the widget. Route keys explicitly so text editing cannot trigger workspace actions; Enter inserts a newline, never publishes. Qualify mouse selection, large paste, and independently restored editors. |
| Editor alternative | `rat-text` supplies rope-backed text editing and wrapping ([rat-text documentation](https://docs.rs/rat-text/latest/rat_text/)). | Compare if the first editor fails the input/selection spike. Do not adopt its surrounding application framework just to acquire an editor. |
| Markdown | `pulldown-cmark` exposes source-offset iteration and opt-in extensions; Comrak offers CommonMark/GFM parsing with an AST ([pulldown-cmark](https://docs.rs/pulldown-cmark/latest/pulldown_cmark/), [Comrak](https://docs.rs/comrak/latest/comrak/)). | Prefer pulldown-cmark into ght's block model initially. Compare a real PR corpus containing tables, task lists, alerts, HTML images, and `<details>`; parsing Markdown does not establish GitHub-equivalent rendering. |
| Highlighting | `syntect` with `two-face` offers an existing syntax/theme collection; two-face documents regex-engine-dependent syntax coverage ([two-face documentation](https://docs.rs/two-face/latest/two_face/)). | Show plain code immediately and overlay styles asynchronously. Measure stateful random access and long-line behavior before choosing it over Tree-sitter. |
| Images | `ratatui-image` handles Kitty, Sixel, iTerm2, and half-block protocols with terminal-specific caveats ([image documentation](https://docs.rs/ratatui-image/latest/ratatui_image/)). | Qualify Kitty first; offload decode/resize/encode. Bound image memory and explicitly manage clipping/removal. Do not promise every protocol merely because the crate supports it. |
| Remote clipboard | Crossterm offers OSC 52 copying, conditional on terminal and intermediary support ([CopyToClipboard](https://docs.rs/crossterm/latest/crossterm/clipboard/struct.CopyToClipboard.html)). | A candidate for copying from a remote app into the local terminal's clipboard. Treat unsupported or blocked writes explicitly; emission is not proof of successful clipboard receipt. |
| Local clipboard | `arboard` supports local clipboard access, with Linux ownership/lifetime behavior that needs care ([Linux clipboard behavior](https://docs.rs/arboard/latest/arboard/trait.SetExtLinux.html)). | Share a `ClipboardSink` contract with OSC 52, but distinguish destinations. Test whether copied content remains after app exit on each supported environment. |
| Text metrics | `unicode-width` computes display widths including multicharacter cases ([width documentation](https://docs.rs/unicode-width/latest/unicode_width/)). | Use one source/display mapping policy for viewport, hit tests, wrapping, and copy. Library width calculations still need real-terminal CJK/emoji/tab tests. |
| Shell tests | Ratatui provides `TestBackend`; `vt100` parses terminal output into screen state ([TestBackend](https://docs.rs/ratatui/latest/ratatui/backend/struct.TestBackend.html), [vt100](https://docs.rs/vt100/latest/vt100/)). | Combine deterministic buffer/action tests with a PTY lifecycle harness. Neither substitutes for real image/clipboard/input checks. |

### Alternatives and integration pitfalls

Prefer the lightweight Ratatui composition over adding an application framework before its value is demonstrated. Cursive exposes callback-driven view-tree manipulation, while tui-realm adds component mounting/focus/event orchestration; both are credible designs, but they would make more of ght's ownership model framework-defined ([Cursive](https://docs.rs/cursive/latest/cursive/), [tui-realm](https://docs.rs/tuirealm/latest/tuirealm/)).

- **Input owner:** Select one Crossterm input mechanism; its documentation says not to mix `EventStream` with `read`/`poll` ([Crossterm events](https://docs.rs/crossterm/latest/crossterm/event/index.html)).
- **Clipboard and tmux:** Terminal and multiplexer configuration must be qualified together; tmux's clipboard policy distinguishes application writes from external clipboard integration ([tmux clipboard guide](https://github.com/tmux/tmux/wiki/Clipboard)).
- **Editor shortcuts:** The candidate editor's default Ctrl+R is redo, which is acceptable inside an editor but must not leak into workspace refresh; its shortcut-free input method gives ght explicit routing control ([editor key mappings](https://docs.rs/ratatui-textarea/latest/ratatui_textarea/)).
- **Protocol capabilities:** Negotiate enhanced keyboard/image support without making essential actions dependent on it. Use one typed action path for keyboard, menus, and mouse.
- **Safety:** Treat repository prose, filenames, diffs, logs, image URLs, and link destinations as untrusted. Parse/sanitize rather than writing arbitrary source escape sequences directly to the terminal; apply separate policy to terminal-emitted clipboard commands.

## Million-line documents and local Git

Use immutable byte-backed source snapshots plus line indexes for read-only code, and bounded caches of derived display fragments. Ropes are useful editing structures, but source editing is out of scope; a rope does not automatically solve document virtualization or source/display mapping.

### Virtualization without hidden full-document work

- **Indexes:** Maintain an ordered block index and a prefix-sum height index. Use wide logical coordinates, converting to terminal-sized coordinates only at the paint boundary; do not let a terminal API's integer width become a document limit.
- **Viewport:** Request only visible source fragments plus bounded overscan. Avoid a styled object per line and avoid formatting the whole page before selecting the visible rows.
- **Wrapping:** Cache wrap maps by source/block identity, width, tab policy, and text metrics. A width change invalidates geometry, not source identity.
- **Cold resize:** Exact global wrapped height can require document-wide measurement. Re-measure incrementally in the background, preserve the semantic anchor, and either label scrollbar estimates or temporarily omit exact position totals.
- **Cold jumps:** Jump to a file, source line, search result, or final block using source indexes; measure the destination's local geometry. Do not promise viewport-only complexity for an unindexed extremely long wrapped line. Indexing, exact global row lookup, and cold jump latency are separate measurements.
- **Inline blocks:** Inserting an editor or receiving a thread changes block heights without moving source anchors. Correcting estimated heights above the viewport must not shift the text currently being read.
- **Search:** Search source content independently of rendered rows and expose searched coverage. Bound pattern complexity and result storage; a partial search cannot conclude “no matches.”
- **Text fidelity:** Preserve original bytes, line endings, and newline-at-EOF information. Define how non-UTF-8/binary content is displayed and copied rather than silently decoding away information.

### Diff and highlighting candidates

| Candidate | Verified capability | Recommendation |
|---|---|---|
| `imara-diff` | Myers and Histogram algorithms; tokenized input; hunk iteration; indentation postprocessing ([imara-diff documentation](https://docs.rs/imara-diff/latest/imara_diff/)). | First diff-engine candidate, initially Histogram with human-readable postprocessing. Own side-by-side alignment, source mapping, and display; its unified printer is not the document model. |
| `similar` | Alternative diff algorithms and deadline-based options ([similar documentation](https://docs.rs/similar/latest/similar/)). | Keep as comparison candidate where deadline control or output semantics matter. Compare adversarial workloads, not only crate-published speed claims. |
| `syntect` | `ParseState` can be cloned/cached with highlighting state, but line parsing requires contiguous text and its docs explicitly discuss very-long-line problems ([ParseState](https://docs.rs/syntect/latest/syntect/parsing/struct.ParseState.html)). | Store sparse parser checkpoints; highlight near the viewport from the nearest valid checkpoint. Cap expensive highlighting and show uncolored source rather than delaying navigation. |
| `tree-sitter-highlight` | Provides language/configuration-based highlighting with per-highlighter state ([Tree-sitter highlighting](https://docs.rs/tree-sitter-highlight/latest/tree_sitter_highlight/)). | Compare only if its quality/latency merits grammar packaging and parse-tree memory. No source editing means incremental edit support alone is not a reason to select it. |

Diff-algorithm benchmarks do not establish interactive TUI latency. Test preparation, first useful display, steady scroll, split/unified switching, resize, search, and memory separately; also verify that commentable source positions remain valid when ght's hunk segmentation differs from GitHub's.

### Git strategy and alternatives

Start with system Git for app-owned fetches, direct object reads, comparison inputs, and worktree lifecycle. Batch object reads to avoid process-per-line/blob behavior; `git cat-file` exposes batch object access, making it a useful first baseline before adding an in-process Git implementation ([git cat-file](https://git-scm.com/docs/git-cat-file)).

| Option | Evidence | Proposed disposition |
|---|---|---|
| System Git | Supports partial-clone behavior and worktree administration ([partial clone](https://git-scm.com/docs/partial-clone), [worktree](https://git-scm.com/docs/git-worktree)). | Initial implementation, behind typed operations with controlled environment/configuration and subprocess lifecycle. A Git executable is a product dependency to approve. |
| `gix` | Supplies Rust repository/object APIs; its capability status documents incomplete partial-clone/on-demand-fetch support ([gix](https://docs.rs/gix/latest/gix/), [gitoxide capability status](https://raw.githubusercontent.com/GitoxideLabs/gitoxide/main/crate-status.md)). | Candidate for in-process object reads after measurement. Keep missing-object acquisition in the coordinator; do not accidentally introduce a second implicit fetch policy. |
| `git2` / libgit2 | Partial-clone support remains a tracked upstream capability issue ([libgit2 partial-clone issue](https://github.com/libgit2/libgit2/issues/5564)). | Not the first choice for this design's partial-acquisition path. This is not a claim that it cannot perform ordinary repository reading or full clones. |

One investigator preferred Git CLI plus gix immediately. The synthesis recommendation deliberately starts CLI-only to reduce duplicated configuration/auth/object-availability semantics, then adds gix if profiling demonstrates material process or parsing overhead.

Worktrees created from an existing repository share administrative data with it, and Git warns that shared/alternate-based clones can depend on objects later removed from the source repository. Prefer an app-owned repository and explicitly imported objects over mutating or indefinitely borrowing a user's checkout ([Git worktree administration](https://git-scm.com/docs/git-worktree), [Git clone sharing warning](https://git-scm.com/docs/git-clone)).

Harden subprocesses with fixed argument construction, path-safe/NUL-delimited parsing, explicit protocol/credential policy, no prompts, no external diff/textconv, controlled configuration, and no repository-provided code execution. Git documents separate controls for configuration, hooks, protocols, and lazy fetching; selecting these controls must preserve the app's intentionally supplied authentication rather than blindly inheriting or disabling everything ([Git environment](https://git-scm.com/docs/git), [Git configuration](https://git-scm.com/docs/git-config)).

Worktree support needs a separate safety spike for filters, hooks, submodules, symlinks, and arbitrary repository content. Until that passes, object-only reading is the safe default; passing a flag such as `--no-ext-diff` is not proof that all checkout execution paths are disabled.

## GitHub transport, authentication, and review safety

Use direct `reqwest` HTTP behind small domain adapters, with typed REST payloads and one of `cynic`/`graphql_client` for the GraphQL operations actually needed. These crates provide HTTP and typed GraphQL building blocks; they do not own ght's pagination, freshness, publication safety, or permission model ([reqwest](https://docs.rs/reqwest/latest/reqwest/), [cynic](https://docs.rs/cynic/latest/cynic/), [graphql_client](https://docs.rs/graphql_client/latest/graphql_client/)).

The proposed initial authentication bridge is `gh auth token --hostname … --user …`, if a `gh` dependency is acceptable. Scope every authenticated operation/cache entry by host and verified account; environment tokens can override stored credentials, so selecting a profile must include verifying the identity actually used ([gh auth token](https://cli.github.com/manual/gh_auth_token), [gh environment](https://cli.github.com/manual/gh_help_environment)).

| Transport choice | Tradeoff | Recommendation |
|---|---|---|
| Direct HTTP + typed GraphQL | Explicit request/response/status handling and reusable client; more adapter code. | Preferred production direction. Pin API/schema versions and request only necessary fields. |
| `gh api` subprocess | Existing authenticated REST/GraphQL command interface with pagination options ([gh api](https://cli.github.com/manual/gh_api)). | Useful prototype/comparison path, especially if avoiding token handling matters. Per-request subprocess supervision/output parsing is additional work; measure rather than assume it is too slow. |
| `octocrab` | Broad Rust GitHub client with typed and lower-level interfaces ([Octocrab](https://docs.rs/octocrab/latest/octocrab/)). | Optional if it materially reduces adapter code; verify the exact review operations instead of assuming complete coverage from the crate's name. Avoid simultaneously maintaining two general-purpose HTTP stacks without a reason. |

### Operation-level API map

| Workflow | Documented operation | Consequence for ght |
|---|---|---|
| Read PR context and changed files | REST PR endpoints and separately paginated resources ([pull requests](https://docs.github.com/en/rest/pulls/pulls?apiVersion=2022-11-28)). | Metadata, comments, files, commits, and CI cannot be treated as one freshness/completeness unit. |
| Publish review decision/message/new comments | REST create review accepts `commit_id`, `event`, and `comments`; GraphQL `addPullRequestReview` has typed review/thread input ([REST reviews](https://docs.github.com/en/rest/pulls/reviews?apiVersion=2022-11-28), [GitHub GraphQL schema](https://docs.github.com/public/fpt/schema.docs.graphql)). | Local staging followed by one create-review request is the first candidate. One request is not a documented cross-operation transaction; test invalid-anchor failure behavior. |
| Manage a remote pending review | Omitting REST `event` creates pending state; explicit submit/delete operations exist, with deletion restricted to pending reviews ([REST reviews](https://docs.github.com/en/rest/pulls/reviews?apiVersion=2022-11-28)). | Remote staging is an optional synchronization policy, not the same thing as local editor drafts. Discover/conflict-check existing pending state before using it. |
| Reply to an existing thread | REST replies target a top-level review comment; GraphQL thread reply input can carry `pullRequestReviewId` ([REST review comments](https://docs.github.com/en/rest/pulls/comments?apiVersion=2022-11-28), [GraphQL schema](https://docs.github.com/public/fpt/schema.docs.graphql)). | Make immediate reply versus pending-review inclusion explicit. Do not infer atomicity across reply and review publication. |
| General conversation reply | Issue-comment creation applies to PR conversations ([issue comments](https://docs.github.com/en/rest/issues/comments)). | Separate composition and publication path from the overall review message. |
| Inline anchor | Current REST inputs use `line`, `side`, optional `start_line`/`start_side`, and commit/path identity; `position` is being retired ([review-comment anchors](https://docs.github.com/en/rest/pulls/comments?apiVersion=2022-11-28)). | Derive publication coordinates only from source anchors. Full-file display does not prove every displayed line is API-commentable. |
| Reviewed-file synchronization | GraphQL offers `markFileAsViewed`, `unmarkFileAsViewed`, and viewed-state fields ([GraphQL schema](https://docs.github.com/public/fpt/schema.docs.graphql)). | Useful optional integration, but qualify reset semantics rather than assuming remote state matches the spec's per-file rule exactly. |

### Publication is not an exactly-once operation

The documented review mutation inputs do not expose an expected-head compare-and-swap precondition; `commit_id`/`commitOID` binds the review reference but does not prevent a head change between validation and publication. A pre-submit read narrows that race, not eliminates it ([REST review inputs](https://docs.github.com/en/rest/pulls/reviews?apiVersion=2022-11-28), [GraphQL mutation inputs](https://docs.github.com/public/fpt/schema.docs.graphql)).

Likewise, GraphQL's `clientMutationId` is a correlation identifier, not a documented deduplication guarantee. Do not promise exactly-once review creation based on it or based on a local journal ([GraphQL schema](https://docs.github.com/public/fpt/schema.docs.graphql)).

- **Before send:** Save the intended payload and attempt identity durably, validate the selected head/anchors, and present exactly the included staged content and decision.
- **Confirmed success:** Record the remote ID and mark only the confirmed compositions published. Preserve unrelated editors and drafts.
- **Timeout or disconnect:** Enter `OutcomeUnknown`, retain content, and inspect remote state before any retry. Match available review/comment IDs and payload evidence; identical body text alone is not unique attribution.
- **Ambiguous reconciliation:** Ask for manual reconciliation rather than silently retrying. Do not insert hidden comment markers without separate approval.
- **Head change:** Default proposal: block normal submission and request revalidation. If the head races after that check, display the returned commit/outdated state rather than claiming a guarantee the server did not provide.

### Large API results and access policy

The PR-files endpoint documents a 3,000-file response maximum, while compare has a 300-file limit and recursive trees can return a `truncated` indicator. Pagination does not erase those endpoint-specific limits ([PR files](https://docs.github.com/en/rest/pulls/pulls#list-pull-requests-files), [compare](https://docs.github.com/en/rest/commits/commits#compare-two-commits), [Git trees](https://docs.github.com/en/rest/git/trees)).

GitHub separately publishes limits for rendered diff views; do not turn those into an asserted universal REST raw-diff threshold. The practical conclusion is that API-only complete million-line coverage has not been established, so local Git is the primary completeness path and every API response needs explicit coverage accounting ([repository diff limits](https://docs.github.com/en/repositories/creating-and-managing-repositories/repository-limits)).

Authentication must be tested for the actual repositories, token type, host, SSO policy, and required operation. In particular, the current check-run endpoint documentation lists fine-grained PATs with Checks/read, despite conflicting broader token guidance encountered during research; do not categorically exclude them or promise they work in every account without an endpoint test ([check-run token permissions](https://docs.github.com/en/rest/checks/runs)).

## CI log feasibility

Provider selection is a user decision because the UX requires live logs, not merely a status animation. Use a typed capability such as `PolledTail`, `CompletedSnapshot`, or `Unsupported`, and independently represent live/reconnecting/paused/completed state.

| Provider/path | Evidence | Proposed policy |
|---|---|---|
| GitHub Actions status | `gh run watch` watches run progress with periodic refresh; it is not a live-log transport ([gh run watch](https://cli.github.com/manual/gh_run_watch)). | Support status separately from log availability. |
| GitHub Actions job/step logs | The current REST reference documents redirect-based plain-text downloads for jobs and individual steps, with short-lived download URLs, but does not promise availability during execution ([workflow-job APIs](https://docs.github.com/en/rest/actions/workflow-jobs?apiVersion=2022-11-28)). | First qualify authenticated running-job and running-step behavior. Completed snapshots are a safe initial product proposal, not fulfillment of the live-log requirement. Do not rely on undocumented web-UI streaming. |
| Buildkite | Job APIs document HEAD for growth monitoring and suffix byte-range GETs with `Content-Range`; arbitrary start/end ranges are not supported ([Buildkite jobs](https://buildkite.com/docs/apis/rest-api/jobs)). | Strong candidate for an honestly labeled polled live tail if the user's repos use it. Prove running-job availability, overlap deduplication, reconnects, and gap handling against a real job before claiming support. |
| Other CI linked from checks/statuses | Provider-specific log delivery is not established by the existence of a GitHub check. | Show status and an external destination; label logs unsupported until an adapter is qualified. |

Buildkite documents both per-organization and per-user rate limits, so log polling needs a shared budget rather than a fixed fast loop per open job. A HEAD/GET strategy is not automatically cheaper than a single bounded tail request; measure actual growth and honor throttling ([Buildkite API limits](https://buildkite.com/docs/apis/rest-api/limits)).

### Shared log pipeline

- **Acquisition:** Preserve byte-range provenance, attempt identity, and completeness. Detect overlap, truncation, rewritten content, and unrecoverable gaps; never silently concatenate ranges as though no output were missing.
- **Framing:** Retain partial UTF-8 sequences and partial lines across chunks. Explicitly handle huge lines and carriage-return progress updates without unbounded buffering or silently dropping content.
- **Sanitization:** `vte` exposes parser callbacks suitable for an allowlisted terminal-control interpreter; it is not by itself a complete log safety policy ([vte parser callbacks](https://docs.rs/vte/latest/vte/trait.Perform.html)). Permit selected styling, never relay raw OSC clipboard commands or other arbitrary terminal controls.
- **Download security:** Handle signed download URLs as secrets. Follow validated redirects with a credential-free download client, enforce size/time limits, and do not log signed URLs or provider tokens.
- **Viewing:** Reuse the document viewport with bounded/spooled storage. Scrolling away pauses follow-tail; reconnecting must not pull the reader to the bottom.
- **Retention:** Decide whether private logs may be cached on disk and for how long. Keep log cleanup independent of drafts.

The CI investigator's unauthenticated running-job probe returned permission/not-found responses and is inconclusive; no live provider integration was established. The recommended next experiment is an authorized real job on the provider the user actually needs.

## Runtime and persistence

The proposed thread topology isolates terminal work from network, CPU, and storage latency. Tokio's documentation warns that started `spawn_blocking` tasks cannot be aborted and recommends additional limiting or specialized executors for CPU-heavy work, so dropping an async handle is not a CPU cancellation strategy ([Tokio blocking-task documentation](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html)).

- **I/O execution:** Use Tokio for HTTP, subprocess supervision, timers, and bounded message passing. Keep rendering/input ownership explicit and avoid blocking that path.
- **CPU work:** Use an application-owned bounded Rayon pool or dedicated workers; chunk search, indexing, diff preparation, and highlighting so they can cooperate with cancellation. Do not use a hidden global pool.
- **Scheduling:** Implement a small explicit foreground/visible/prefetch queue and resource budgets rather than assuming executor fairness means application priority. Tokio's semaphore is FIFO-fair, and a large acquisition can hold up smaller requests, which matters for mixed byte budgets ([Tokio semaphore documentation](https://docs.rs/tokio/latest/tokio/sync/struct.Semaphore.html)).
- **Cancellation:** Use scoped cancellation tokens, but separate cancellation of one consumer from cancellation of a deduplicated job still needed by another. Tag results with resource and generation identity, allowing a late response to fill its cache without replacing the current preview.
- **Shutdown:** Stop new speculation, preserve or report unsaved drafts, cancel cooperative work, terminate owned subprocesses safely, flush acknowledged state, and restore the terminal.

### Storage recommendation

Prefer `rusqlite` on explicit database-owner threads over introducing a general async database pool. A rusqlite connection is `Send` but not `Sync`, which fits single-owner execution; SQLx remains viable, but its SQLite implementation already introduces worker-thread machinery ([rusqlite connection](https://docs.rs/rusqlite/latest/rusqlite/struct.Connection.html), [SQLx SQLite worker](https://github.com/launchbadge/sqlx/blob/main/sqlx-sqlite/src/connection/worker.rs)).

| Store | Proposed contents | Lifecycle |
|---|---|---|
| Durable `drafts.db` | Each composition, staged comments, reviewed fingerprints, publication attempts, save revisions | Never touched by cache eviction; migrations and intentional deletion only |
| Disposable `cache.db` | Mutable API resources, validators, freshness, completeness, access context | Bounded and clearable without deleting drafts |
| Immutable content store | Revision-keyed blobs and derived indexes/diffs | Bounded; active readers hold leases; account/access policy still applies |
| Managed Git root | App-owned Git storage and optional worktrees | Ownership-verified cleanup and crash recovery |

Use SQLite WAL with `synchronous=FULL` as the initial proposal for acknowledged draft writes, then measure its cost. SQLite documents that WAL/NORMAL may lose committed transactions after power loss or a system crash, whereas FULL adds a WAL sync at commit; this does not turn text still waiting in a UI debounce queue into saved data ([SQLite synchronous settings](https://www.sqlite.org/pragma.html)).

The UI should track the current edit revision separately from the last durably acknowledged revision. An old save acknowledgement must not mark newer text “Saved”; normal exit must flush or disclose failure, and migration/newer-schema failures must fail safely rather than reset the database.

### Cache policy and supporting libraries

- **Freshness:** Give mutable subresources independent validators and timestamps. Correctly authorized conditional requests returning `304` do not count against GitHub's primary rate limit, but remain network work and are not a reason to ignore secondary throttling ([GitHub API best practices](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api)).
- **Migrations:** `rusqlite_migration` is a small candidate with schema validation helpers; keep real prior-schema fixtures and refuse writes to an unsupported newer schema ([rusqlite_migration documentation](https://docs.rs/rusqlite_migration/latest/rusqlite_migration/)).
- **In-memory cache:** Moka can coalesce concurrent same-key initialization, but its documentation says weight is not used in eviction-victim selection; an admission/byte-budget policy is still application work ([Moka cache documentation](https://docs.rs/moka/latest/moka/future/struct.Cache.html)).
- **Do not over-adopt:** Begin with SQLite plus explicit queues and maps. Add Moka, a separate content-addressed cache, or a general rate-limit crate only when they remove concrete complexity.

## Verification and delivery sequence

These are proposed experiments, not completed benchmarks. Pin the exact dependency graph and test each high-risk composition before expanding the feature set.

| Gate | Experiment | Must establish |
|---|---|---|
| Terminal compatibility | Real terminal, supported OS, resize, dialogs, mouse/keyboard, paste, image removal, clipboard, exit/panic | Permanent chrome, correct input routing, no leftover images or broken terminal state |
| Large-document engine | Million short lines; one huge file; many small files; huge single lines; Unicode/tabs; wrap/resize; inline blocks | Bounded steady-state work, exact source copying, stable anchors, and separately reported preparation/cold-jump costs |
| Hybrid acquisition | Real small repos plus functional remote fake; API/local completion order permutations | Correct revision/semantics matching; explicit partial coverage; no late-result overwrite or dirty-checkout mutation |
| Draft durability | Real SQLite; restart/kill; disk full; read-only/locked DB; multiple editors; migrations | Acknowledged edits restored, saving failures visible, unrelated drafts intact, cache clearing safe |
| Review publication | Explicitly authorized sandbox repo; independent reply/review operations; dropped responses; changed heads | Correct source coordinates and workflow transitions; no blind retry or misleading atomicity claim |
| Scheduling | Saturate CPU and storage while navigating/prefetching; cancel shared and unshared work | Responsive foreground path, bounded queues/bytes, no leaked leases/tasks |
| CI adapter | Real running job, disconnect/reconnect, truncation/missing ranges, scroll-away | Truthful live/snapshot labels, explicit gaps, safe log rendering, stable follow-tail behavior |

A sensible delivery order is document/terminal and API-review feasibility spikes in parallel, followed by a read-only PR slice, durable composition and review publication, then additional code/issue/CI workflows. Include CI feasibility early because a required provider's API can change the product plan; do not defer discovering that until after the UI exists.

Use real local Git and SQLite in tests, an explicit functional GitHub/provider fake for expensive failure permutations, and handwritten recorders only for protocol contracts. Add composition tests for the invariants between modules, not just snapshots of individual screens.

## Research limits

This pass is documentation-backed design research. It does not establish a compatible crate lockfile, supported terminal matrix, observed throughput or memory, private-repository authentication success, or live provider behavior on a real job. Those remain qualification gates, not promises.
