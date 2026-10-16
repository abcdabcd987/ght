# Proposed interaction and product acceptance

> Imported from Project Files `spec/requirements.md`, lines 183–262 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Proposed interaction contract

The following details are candidates, not an approved keymap or finalized screen design. Keep the permanent shell and independent controls while refining the exact presentation.

```text
 PRs   Issues   Code   CI     View   Actions   Settings   Help
 | Files            Active workspace          Timeline/Comments |
 |             Continuous reading and inline editors           |
 Diff · / Search · c Comment · Cached 2m · Refreshing… · 3 drafts
```

| Context | Candidate key | Behavior |
|---|---|---|
| Navigation | Arrows; `j` / `k` outside text | Navigate current list, tree, or viewport |
| Workspace | `Tab` / `Shift+Tab` | Cycle visible panes and controls |
| List or control | `Enter` | Open or activate |
| Dialog, search, nested view | `Esc` | Dismiss or go back without discarding drafts |
| Read-only viewport | `PgUp` / `PgDn`, `Home` / `End` | Page or jump |
| Workspace | Non-F-key binding, to choose | Focus menu bar |
| Read-only content/list | `/`; `n` / `N` | Search/filter; next/previous match |
| Read-only workspace | `[` / `]` | Toggle left/right sidebar |
| Valid source selection | `c` | Compose inline comment |
| Thread | `r` | Compose reply |
| Native read-only workspace | `Ctrl+R` | Refresh active resource |
| Read-only workspace | `?`; `q` | Help; request exit with draft safety |

Browser shortcuts must not blindly take over browser reload, quit, navigation, or text-editing conventions; use environment-appropriate defaults for the same actions. Less frequent toggles can live in the View menu rather than requiring obscure one-key shortcuts.

- **Narrow windows:** Keep menu/status bars, move menu overflow into a visible More control, and show a resize message if no usable content area remains.
- **Mouse actions:** Click menus and controls; scroll the pane under the pointer; drag dividers with a keyboard-accessible equivalent.
- **Selection safety:** Separate source dragging from the affordance that starts a comment.
- **Automatic layout:** Respect explicit user choices rather than silently replacing a requested split diff with unified mode.
- **Search scopes:** Offer current file, all changed files, and full-file context with clear labels.
- **Settings flow:** Search or choose a category, edit a value, see validation and effect, then reset or save as appropriate.
- **Setup flow:** Account or public browsing, storage review, then open a repository with a skippable guide.

## Acceptance scenarios and success measures

These are proposed acceptance gates, not claims of completed implementation. Measure native and browser behavior separately using declared hardware, software versions, network conditions, and cold/warm content.

| Given | When | Then |
|---|---|---|
| A first launch with no configuration | The user accepts recommended setup | They can reach a repository without hand-editing a file or downloading the whole repository |
| A Linux-scale repository with nothing stored locally | The user opens a directory, file, or available PR | Useful content appears progressively; whole-repository preparation is not a prerequisite |
| A small repository for which the configured policy selects complete preparation | The user opens it | Useful content is shown without waiting, and complete local preparation starts automatically in the background |
| A large or unknown-size repository | The user opens it | Bounded useful content is prepared automatically without requiring a complete download |
| Background preparation is running | The user navigates, requests a file, or writes a draft | Foreground work remains responsive and takes priority |
| A file was obtained remotely and broader preparation is unfinished | The user reopens that unchanged file | The available local copy is reused without waiting for another remote fetch |
| Matching local content becomes ready during reading | The user continues navigating | Local reuse increases without moving the reading position, changing the reviewed revision, or disturbing selection/drafts |
| Preparation returns a newer revision or fails | The user is reading usable content | The current revision stays visible; a newer revision or failure is reported rather than silently substituted |
| A repository was prepared in a previous session | The user returns | ght reuses suitable local content rather than starting an unnecessary replacement download |
| A partly loaded large repository | The user searches or opens missing context | Coverage and progress remain visible; missing content is never reported as complete or empty |
| Preparation would exceed the configured policy | ght proposes expanding it | Scope, storage impact where known, and cancellation are explained before the user approves the expansion |
| Remote service limits are reached | The user reads locally available content | Reading remains usable; unavailable remote content and retry timing are clearly identified |
| A long preview list | The user scans entries without opening them | Substantial repository preparation is not launched for every preview |
| A supported browser without local developer tools | The user opens ght | Core reading works without a terminal or local checkout |
| The same source selection in terminal and browser | The user copies wrapped split-diff text | The same original source is copied, without gutters, other panes, or wrap-only breaks |
| A supported screen size | The user changes view, opens Settings, or enters focus mode | Menu and status remain visible |
| A configured prose width | The window narrows or widens | Prose fits the smaller width and the reading location remains stable |
| A PR list | The user selects then opens an item | Preview selection retains the list; opening dedicates the workspace to the PR |
| A short PR description | Its page opens with enough space | The diff begins below the context without an overview-sized spacer |
| A previously read PR | The user revisits or toggles diff focus | Their place and drafts are preserved |
| Reviewed files | One file changes | Only affected reviewed marks reset |
| A focused timeline sidebar | The user presses Up/Down | Main content jumps while sidebar focus stays put |
| Several independent editors | The user edits, navigates, restarts normally, or sends one | Saved drafts return; unrelated compositions remain unchanged |
| Unfinished text and staged comments | The user prepares a review | Exactly the included content and decision are clear |
| A failed save or uncertain send | The user tries to leave or retry | Text remains available, failure is visible, and duplicate publication is not blindly attempted |
| A populated preview | Refresh fails or a prior item's request completes | Current content remains with appropriate status, never another item's replacement |
| Existing uncommitted user work | ght prepares or clears its own downloaded content | The user's branch, staged changes, and files are untouched |
| Saved drafts and settings | The user clears disposable repository data | Drafts and settings remain |
| A browser with unavailable persistent saving | The user writes a draft | The limitation and export/recovery path are visible, not a false Saved guarantee |
| A settings UI and a configuration file | The same setting is changed through either | Effective behavior agrees and unrelated values survive |
| Invalid configuration or concurrent file edits | The user opens or saves Settings | The problem is actionable and no silent destructive overwrite occurs |
| A native custom data location | Setup validates or later changes it | Unwritable destinations are reported; moving versus rebuilding data is explicit |
| Browser-managed storage | The user opens storage settings | Capacity and persistence are understandable, without a fictitious local path picker |
| A million-line diff and difficult-content fixtures | The user scrolls, selects, searches, resizes, or jumps | Responsiveness and correctness are measured separately from preparation |
| A running CI log | The user scrolls away from the end | Following pauses visibly; gaps and reconnects remain explicit |

Track time to first useful content, warm-navigation latency, input-to-visible-update latency with preparation running, cold jumps, search completion, peak/steady storage and memory, background download volume, remote requests per browsing session, setup completion, and draft/settings recovery failures. Measure the improvement from local reuse as well as background interference; establish a baseline and approve numerical thresholds before calling the scale target achieved.
