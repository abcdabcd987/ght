# Review groups and local actions

Status: implemented and locally qualified, October 17, 2026.
Update, October 19: cross-review reply placement below is superseded by the
thread-first requirement in the [UX contract](../spec/007-ux-principles.md).
Requirements: [the ongoing prototype conversation](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5)
and [the standing UX contract](../spec/007-ux-principles.md).

## One submitted review, one group

The shared, read-only projection joins each original inline root's positive
`pull_request_review_id` to an actual review entry's ID. Explicit reply ancestry
now keeps later replies with that root; author, time and display order never
establish membership. The original discussion vector and indices remain
unchanged, including load-local transient activity keys. See
[the thread-first update](042-inline-thread-grouping.md).

The main Activity section contains a review's decision, overall message, and
indented inline children with their recorded diff excerpts. The sidebar uses a
three-row parent card (reviewer/decision, time, overall preview), followed by
single-row `filename:line — preview` children. Historical coordinates explicitly
say `(old)`. Missing or ambiguous parent metadata leaves comments visible and
ungrouped. Source-anchored thread cards remain beside their qualified source.

Every child owns its own activity band before context, body, and controls.
Selection, reply roots, thread resolution, and current-source jumps remain
independent of grouping. Replies now stay with their original thread, regardless
of their own submission's review ID. Only a complete feed's empty COMMENTED
wrapper whose known members all moved as replies is omitted; meaningful review
messages and other decisions remain separate. Surviving typed sidebar-top
identity is retained through regrouping; fresh transient/missing targets fall
back to Activity, not another item at the same numeric position.

## Actions belong to their content

Inline cards carry authored, styled keycaps for `R Reply`, `U Resolve/Unresolve`,
and `e Source`. Missing metadata, permission, and source qualification have local
explanations. Paint-time local-state eligibility dims unavailable actions and
shows the reason for an uncertain/unavailable conversation book or unsaved review,
without serializing draft policy into remote PR data or rebuilding the diff on
each draft save. Source remains usable during conversation-only locks.

Selection retains keycap contrast; recorded excerpts retain a visible selection
treatment. The bottom key bar contains global navigation only. Pane/dialog
controls remain local, including narrow editor recovery, stage/preview controls,
local-Git context cycling, and menu activation. Help supplements these cues.
Short conversation confirmations size to their actual literal content; long
messages retain the existing bounded, scrollable preview. Closing a preview
clears obsolete editor instructions without hiding an uncertain outcome.

## Resolve is not a runtime toggle

`U` prepares a frozen `Resolve` or `Unresolve` operation from the displayed,
qualified state. The preview does not change action if a later read changes that
state. Only explicit confirmation dispatches it, after durable intent saving.

The adapter rechecks account, exact thread ID, repository/PR membership,
expected prior state, and the respective `viewerCanResolve` or
`viewerCanUnresolve` permission. It uses the corresponding GraphQL mutation and
requires the matching thread ID and desired state in the receipt. Null, wrong,
lost, or errored outcomes cannot clear uncertainty or trigger retries.

Only a durably saved confirmation updates the local resolved state and returned
permissions. Old `Resolved` journal receipts without new permission fields
remain readable; missing permissions never become invented permission to reopen.
Live publication is not part of qualification.

## Qualification scope

Real parser/store/App/Ratatui tests cover exact membership, ID collisions,
distinct reviews sharing author/time, cross-review replies, missing/duplicate
parents, transient identities, compact child hits at 55×12, recorded-context
inertness, real reply/resolve/source keys, selected keycap styling, local locks,
refresh top preservation, and narrow recovery controls.

Functional API tests distinguish the two mutation fields and permission flags,
reject mismatched receipts and preflight state, retain frozen intent, and verify
legacy receipt loading and failed intent-save behavior.

Final local qualification, against the slice delta from `cb3e345`:

- **280 tests passed:** 270 library, 4 CLI, 2 coverage, 4 publication-contract;
  0 failures and 2 intentionally ignored release measurements. All example test
  targets compiled.
- Formatting, locked/offline all-target Clippy with warnings denied, release
  build, and diff whitespace checks passed. An independent reviewer repeated
  the formatting, all-target test, Clippy, and whitespace gates on stable source.
- The independent before/after source manifest matched:
  `84a21e3bf3293520dc8498d80f6bff8bee212047f298d60476d206c124b2c1bc`.
  It covers 82 tracked/untracked Cargo, source, test, and example files.
- The real Linux PTY suite passed: lazy CI step selection, nested folds and
  follow/pause, grouped child navigation, exact inline reply root and resolution
  preview, cancelled confirmations, separate saved replies, concurrent draft
  recovery, restart, and terminal restoration. Its obsolete eager-log expectation
  was corrected to exercise the current folded-step behavior.
- Native Alacritty demo inspection covered light/dark grouped reviews, one-row
  sidebar children, local action keycaps, exact-child reply/resolve previews,
  compact confirmation geometry, and the qualified source jump. No live
  publication was attempted. Resolve → Unresolve → Resolve is covered through
  the composed App/adapter fixtures, not a live GitHub mutation.
- An immediate grouped-body mouse → Shift+U regression passes at 55×12,
  120×40, and 213×52, without an intervening draw, preserving exact thread,
  viewport, and book identity. One batched native injection initially reported
  no selected thread before a separate U succeeded; the composed regression
  does not establish the cause of that native observation.

Logs and native captures are retained in the Project evidence files:
`031-offline-gates.log`, `031-independent-gates.log`, `031-pty.log`, and
`ght-031-*.png`. These gates do not establish the CI redesign below, live
publication, or new large-PR performance measurements.

## Still separate and unfinished

The CI UX work identified in
[the CI reading diagnosis](030-ci-reading-diagnosis.md)—automatic appropriate
log fallback, continuous prefetched reading, action-marker grouping, metadata
reuse/progression, and the run sidebar tree—is not implemented by this slice.

The newly reported missing CI runtime summary is also separate. The screenshots
show Air run `38950557028` attempt 1 and run `38959426612` reported attempt 2,
not one verified execution. Managed GitHub rejected both metadata reads with an
access error, so their exact check output and executed publisher remain
unverified. Current ght reads Checks output but has no runtime job-summary
attachment reader. It now states this implementation gap rather than claiming
GitHub universally does not expose summaries.

Restore authorized Project access to finish exact-run qualification. Do not
substitute current approval state, different-run output, inferred log content,
or an unverified artifact for the historical summary table.
