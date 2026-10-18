# Context-owned comment composition

Status: implemented alongside the CI work in slice 032.
This records the user's correction after slice 031; passing 031 gates did not
establish that repeated shortcut cues or popup reply editors were good UX.

## Required experience

- Only the active comment context advertises Reply/Resolve/Unresolve/Source.
  A key cue is visible only when that key acts on that specific target. Selection
  and viewport remain independent; scrolling alone does not silently change target.
- Reply composition lives directly below its owning original comment in both
  Activity and source-adjacent diff presentation. PR conversation composition also
  lives in the PR reading flow, not a popup.
- The overall review message and Comment / Approve / Request changes decision
  share a compact "Finish your review" popup, modeled on the supplied GitHub UI.
  Keep exact explicit confirmation, saved independent drafts and uncertain-send
  handling; editing/ordinary exit must never publish.
- Sidebar review previews use the actual overall message, or `(No message)`.
  "N inline comments" is not a replacement message.
- Mouse hover over a commentable diff line shows a right-edge `[+]` for adding
  an inline comment. Hover over an enabled menu or button (including clickable
  shortcut cues) highlights that actual hit target. Hover never moves selection,
  changes reply ownership, grants a source anchor or activates an action.

## Qualification

Use real geometry/renderer/key and mouse regressions for active-target cues,
inline placement in Activity and split/unified diff, draft/focus restoration,
popup radio/submit/cancel controls, narrow resizing, unavailable/uncertain state
and exact publication targets without live mutation. Native screenshots must
demonstrate one active cue owner, contextual composition and the review popup.
Exercise hover and click agreement on both diff sides, unavailable source lines,
horizontal scrolling, narrow layouts and modal ownership; mouse movement alone
must leave cursor, drafts and effect count unchanged.

## Implementation

- The active occurrence is a typed `Band::Activity` or `Band::Thread`, not only a
  comment ID. Only its available controls are painted. Sidebar selection resolves
  the Activity occurrence; a duplicate diff card does not inherit those cues.
- A reply composer has a display owner distinct from its immutable saved send
  target. It inserts after the complete comment card, stopping before subsequent
  source rows. Diff discussion replies follow the card's split-right placement;
  Activity and new PR conversation comments use the full reading width.
  Reprojection relocates the owner, not the send target; a missing owner retains
  the draft with an explicit detached-context notice.
- The overall message and decision share one `Finish your review` input owner.
  Text focus treats ordinary letters and Enter as text. Preview saves and
  validates the current draft before entering the existing frozen exact-request
  confirmation. That confirmation, not typing, navigation or normal exit, owns
  publication. Independent reply and review journals remain unchanged.
- Hover rectangles and click dispatch share clipped screen geometry, including
  horizontal overflow markers. Partly hidden keycaps and menu borders are not
  active buttons. Shortcut hits carry their input owner, preventing stale page
  controls from becoming text in a newly opened composer.
- Commentable source cells expose a right-edge `[+]` without selecting the line.
  Clicking it uses the same exact source-anchor validation as the keyboard path.
  Blank split halves, seams, local-only/unavailable source and uncertain review
  state do not gain authority from hover.
- Sidebar reviews display the actual body preview or `(No message)`. Inserted
  composers display `UNSAVED` after a real save/conflict failure; they do not
  promise that the draft is saved merely because the editor is visible.

Real-renderer regressions cover placement in split/unified layouts, one painted
cue owner, actual hovered foreground/background cells in light/dark themes,
negative source targets, horizontal clipping, small layouts, stale hits, real
filesystem conflicts and exact draft targets. The release smoke uses the actual
inline titles and the form-to-frozen-preview transition, preserving its existing
no-publication, journal, restart and terminal-restoration assertions.

## Release evidence — 2026-10-17 PDT

The shared [032 release gate](032-continuous-ci-reading.md#release-qualification--2026-10-17-pdt)
passed 310 tests, formatting, Clippy and the release build. All four real PTY smoke
groups passed. Independent source reviewers found no remaining publication or
reply-retargeting blocker in the reviewed changes.

Native Alacritty captures show:

- A single active diff comment with highlighted Reply hit target; its composer
  below that same card, before the next source row.
- The same saved thread draft reopened below its Activity occurrence.
- A separately labeled new PR conversation composer at the Discussion end.
- The compact Finish review form, multiline message, radio decision and hovered
  Preview button; no publication during the check.
- Source-line `[+]` in both light and dark themes without cursor movement.
- The review form at a verified 55 × 12 terminal size, retaining text, decision,
  preview/cancel and save controls.

Screenshots and test logs are retained under the Project's `evidence/` directory.
Native checks used offline demo data and real local draft storage. They do not
qualify live review publication, a remote GitHub session, or another platform.
