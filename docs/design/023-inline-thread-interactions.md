# Inline discussion and conversation actions

Implementation scope requested after the activity-card refinement:

- Jump a current inline activity to its exact source side/line.
- Toggle loaded inline threads inside the diff; count loaded comments per file.
- Reply to an inline thread, post a PR conversation comment, and resolve a thread.

## Reading boundaries

Enrich the existing REST activity feed with bounded GraphQL review-thread
metadata. Qualify all pages against the loaded PR base/head, recheck revisions,
and require explicit `isOutdated == false`. Unknown, stale or mismatched metadata
never grants a jump. Resolve exact path/side/current-line in canonical source;
never substitute `original_line`. Keep raw recorded context for historical reads.
Exact recovered Git source can qualify **read-only** jumps and projections;
it never widens `allows_review_anchor` or staged-review publication.

Thread Node IDs, REST root-comment IDs, individual comment IDs, and source
anchors remain distinct. Use GraphQL `fullDatabaseId`, including decimal-string
BigInt responses. First-comment lookup identifies roots, not complete bodies.
Existing paginated REST comments supply loaded bodies. Bound thread pagination
and retain partial-feed warnings. File counts mean loaded inline comments,
deduplicated by stable REST ID; partial counts are explicitly lower bounds.

Projected thread rows have typed reading identity but no source anchors/cells.
Toggling, reflow, folding, recovery and search cannot borrow nearby source
authority. Current-source jumps explicitly unfold/reveal the exact destination.

## Outgoing boundaries

Keep review drafts and staging unchanged. A separate versioned conversation file
uses the same short-lock/observed-bytes CAS persistence from design 022. Reply
drafts bind stable targets; uncertainty journals block repeated mutations.
Controls are `R` selected activity reply, `T` new PR comment, `I` saved replies,
`U` resolve preview, `Ctrl+s` reply preview, `y` confirmed action. `C` toggles
diff comments and `e` jumps current source. PR conversation comments are not
natively nested replies. `--archive-conversation` is exclusive maintenance.
Conflict recovery requires exporting the exact current book and revalidating
its bytes before reload; later edits/tampering invalidate the export.

- Inline replies POST to the verified root comment, not to a reply ID.
- PR replies create a new PR conversation comment; GitHub has no native nested
  issue-comment reply field. Label this distinction.
- Resolution requires a verified thread Node ID, expected repo/PR membership,
  explicit permission, and unresolved state.

Freeze the operation ID, account, repo/PR, target and exact body in a confirmation
preview. Only explicit `y` dispatches after durable intent. Revalidate account and
target at the adapter; validate receipts against that frozen operation. Errors,
timeouts, malformed GraphQL responses and failed receipt persistence retain
uncertainty, never auto-retry. Demo and headless checks remain read-only.

## API evidence

- [REST inline replies](https://docs.github.com/en/rest/pulls/comments#create-a-reply-for-a-review-comment)
- [PR conversation comments](https://docs.github.com/en/rest/issues/comments#create-an-issue-comment)
- [Thread fields and resolution](https://docs.github.com/en/graphql/reference/pulls)

No live publication is authorized as a test. Qualify mutation contracts through
functional API adapters, real stores, composed input/rendering, and PTYs.

## Qualification — 2026-10-17

Reviewed against `fc33033bc22df70803128b7d1a60d63becd09c5b`.

- Main and independent gates: **216 passed**, zero failed, two deliberate
  release-measurement tests ignored (207 library, 3 CLI, 2 coverage, 4 review
  contract tests). Formatting, locked offline all-target Clippy with warnings
  denied, and whitespace checks passed.
- Read-path composition covers exact LEFT/RIGHT qualification, large root IDs,
  malformed/missing metadata, duplicate IDs, bounded pagination, changing
  comparisons, collapsed file navigation, renamed-path counts, hidden/removed
  thread ownership, and Local Git reading without new publication authority.
- Conversation contracts cover body-only reply endpoints, account/root/thread
  membership and permissions, canonical managed-proxy resource identities,
  exact previews, competing intents, corrupt books, failed receipt persistence,
  restart uncertainty, export/reload, and independent retained review drafts.
  Pending reads do not freeze editing/scrolling; actual sends retain modal input.
- Release build and real Linux PTYs passed. New PTY coverage saves/reopens a PR
  comment, opens its confirmation, verifies demo refusal and the idle journal,
  then checks clean exit and terminal restoration. The existing same-profile
  two-instance conflict/recovery and full reading/review smoke also passed.
- Native Alacritty demo QA covered light unified and dark split projections,
  file badges, comment toggling, an exact current-source jump, inline reply and
  resolution previews, and saved replies after restart. Screenshots were
  inspected for contrast, clipping, and preservation of the safety footer.
- Release TestBackend measurement: 120×36, two demo files / 22 source rows,
  four activities / one current projected comment, 1,000 move+draw frames per
  layout/theme. Diff p95 was **0.390–0.411 ms**; Activity + sidebar draw p95 was
  **0.324–0.326 ms**. These are small-fixture CPU render measurements, not native
  input latency, network timing, or a large-thread benchmark.

Both independent source reviews found no remaining blockers. Mutation behavior
is qualified through functional adapters and durable local components, **not
live GitHub publication**. Thread/body pagination remains bounded; unresolve,
per-thread collapse, and native nested PR conversation replies are not provided.
