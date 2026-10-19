# Inline replies stay with their thread

Status: implemented and locally qualified, October 19, 2026.
Requirement: [the prototype conversation](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5).
Supersedes the cross-review placement rule in [031](031-review-groups-and-local-actions.md).

## Projection

`activity::threads` resolves each inline comment's explicit REST reply ancestry
to a unique loaded root. Only positive inline IDs participate; review and
conversation IDs belong to separate namespaces. Qualified thread metadata must
agree with the ancestry. Missing parents, duplicate IDs, cycles and conflicting
metadata leave comments independently readable, with their recorded context.
Outdated/resolved status does not prevent presentation grouping.

The root is first, followed by replies in original feed order. Distinct roots
remain separate even at the same source coordinate. `activity::blocks` nests
these threads under the root's unique review, or leaves the thread standalone
when that review is absent/ambiguous. The discussion vector is never rewritten.

Only a complete feed's empty COMMENTED review can disappear, and only when it has
known children, all successfully moved as replies, and no remaining root thread.
Body-bearing reviews, other decisions, empty zero-member events, partial feeds,
and unresolved relationships stay visible.

## Rendering and interaction

Activity and source-side discussion consume the same thread projection. Attached
replies do not repeat recorded code context. Each reply has a compact author,
local timestamp and ID header; the sidebar places it one level below its root.
Source-side placement still requires a member's qualified current source
location and an actual loaded line.

Every comment keeps its original discussion index, `ActivityKey`, and individual
Activity/Thread `Band`. Local actions, sidebar jumps, editor ownership and frozen
publication targets remain comment-specific. Grouping neither grants mutation
permission nor changes draft targets, source qualification, or transport.
Existing activity reprojection restores the surviving comment's header, not an
arbitrary body-relative pixel position.

## Qualification

Eleven focused tests cover cross-review and same-coordinate threads, malformed
ancestry, partial-feed wrapper retention, standalone roots, transitive/transient
replies, Activity/sidebar/source ordering, context deduplication, an open reply
draft through root arrival/removal, missing source authority, transient selection
invalidation and adjacent source continuity. The offline demo contains a
cross-review reply.

`cargo fmt --check`, locked all-target Clippy (`-D warnings`), all-target tests
(405 passed; two existing tests intentionally ignored), release build and
the general PTY suite passed. Native Alacritty inspection confirmed the hierarchy,
single recorded context, per-reply controls and stationary body selection.
Independent release PTY checks passed at 150×48 and 55×12: nested sidebar
navigation, exact reply selection, stationary body clicks, Activity/source
attached composers, the same root-2 draft after Escape/reopen, retained approval
event, Idle publication journal and terminal restoration.
No live publication is part of this change.
