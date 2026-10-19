# UX principles and prior corrections

This is the standing product contract recovered from the user's original
instructions, not a description of everything currently implemented. It applies
across PR reading, comments, CI and future views. The latest explicit correction
takes precedence over historical proposals or shipped experiments.

## Core philosophy

CI step expansion is not a cache reservation. Multiple small steps must remain
open and readable together; the reader must not fold earlier steps to open the
next one. Resource pressure is the application's responsibility. Preserve source
ANSI colors/styles safely as typed rendering, not executable terminal controls.

### 1. The app owns acquisition; the user owns the reading task

The interface should expose files, comments, runs, jobs and steps—not the backend
strategy used to obtain them. Use ready content immediately, prepare other useful
sources asynchronously, and choose/fall back automatically. Running appropriate
reads in parallel is an option, not a requirement to download everything.

A failure of one endpoint is not an acceptable stopping point when another route
can supply useful content. Do not ask the user to understand archive association
or move to a separate "Whole job (paged)" mode to recover. Preserve accurate scope
when a fallback is broader than the requested step; never relabel unrelated output
as that step. The later per-step-only correction further prohibits opening a
combined job stream in response to a step click. The subsequent correction
explicitly permits reconstructing step spans from that stream: preserve the
selected step, label inferred attribution, and show a local unavailable/retry
state only where supported reconstruction also fails. Do not expose an all-job
card as a substitute. Only an actual remaining limitation should require a user
decision.

### 2. Continuous reading should hide fetch boundaries

Scrolling a log should keep reading the log. Page size, spooling and retention
limits are implementation concerns, not user navigation concepts. Preload at least
the next log segment; prioritize the current request and likely next content over
speculative bulk work. Reuse what is already available.

If the reader reaches content that is still arriving, show loading **there**.
Do not present the end of a local buffer as the end of the log. A real end, an
in-flight read and a failed read must look different. No special next-page key
should be necessary for the normal reading path.

### 3. Async work must be understandable without destroying usable content

Put initial placeholders in the field/panel where the result belongs. Put
background work with no natural field in the status bar. Keep prior data visible
during refresh, with an appropriate freshness/loading indication.

Distinguish not loaded, loading, refreshing, confirmed empty, partial coverage,
failure and confirmed completion. An offscreen loading line does not adequately
explain why scrolling has stopped at the visible edge.
Large log downloads show received/total size when known, and received bytes
otherwise. Keep download, preparation and indexing phases honest; progress
updates must not move the viewport or discard already readable content.

### 4. Preserve place, focus and context

Selection is not the viewport. Click the visible line to select it without moving
the page; scroll independently. Explicit file navigation top-aligns the file.
Restore reading position on return. New content, automatic fallback, polling,
layout/theme changes and prefetch must not move the reader away from their place
or reset explicit folds. Inline comments need their code context and inline editors.
Each composition retains its own draft. Preserve reading state for surviving valid
identities, not by treating a changed revision or removed target as the old one.
Explain such changes and use an understandable fallback rather than silently
retargeting source or discarding text.

Published inline replies stay beneath their original comment, even when GitHub
assigns them to a later review submission. Organize review → thread → replies,
show recorded code context once per attached thread, and keep each reply's own
identity/actions. The sidebar must show the same hierarchy.

### 5. Prefer an understandable hierarchy over new navigation modes

Keep related navigation next to the document. The continuous PR page and sidebar
should let the reader move naturally between description, files, activity and CI.
For CI, put runs in the sidebar tree with their related job navigation; remove the
separate runs view. Make run/workflow/attempt relationships clear, not a pair of
ambiguous previous/next controls.

Completed jobs show their **actual step titles**, folded but visible; activation
opens the output. Nested log markers are not substitutes for steps. Group toggles
must be obvious. Compact dialogs remain appropriate for genuine dialog tasks, not
as a substitute for ordinary navigation; preserve useful content behind previews.

### 6. Discoverability means relevant cues, not more shortcut text

Use familiar keys and support mouse interaction. Preserve the same meaning across
views: `[`/`]` is sidebar resizing, not CI run selection. Show all available local
actions next to the **active cursor's context**, consistently styled as
bold/background keycaps. Do not repeat enabled R/U/e cues on every visible comment:
the user must know exactly which comment receives the key. The active inline
comment must expose Reply and Resolve/Unresolve, not require
Help or memorization. The bottom key bar is reserved for global, non-local actions.

Do not promote every global command into every title/footer. In particular,
`[ / ] width` does not belong in CI log chrome; width remains a layout operation.
Help is supplemental, not a prerequisite, and actions cannot depend on F-keys.
Ordinary pane navigation must not detour through unrelated editors.

### 7. Visual structure should reduce effort, not add clutter

Strong contrast and clear boundaries distinguish sections, focus, selection,
statuses and inline discussion. Keep metadata compact and meaningful, omit empty
comment badges, and keep tree alignment independent of badges. Prose must remain
readable in a fullscreen terminal; tables need sensible column widths and may
exceed the prose limit. Long source lines and paths must remain reachable.

Activity uses local timezone names rather than raw offsets. Log timestamps use
elapsed time from the first timestamp, with a distinct background. These are
examples of information made useful for the current task, not extra decoration.

Theme previews separate Light and Dark. Open in the current brightness group;
vertical browsing and mouse-wheel navigation must not cross between them, even
at list boundaries. Switching brightness is an explicit section action, not a
side effect of browsing interleaved theme names.

### 8. A usable journey is the acceptance criterion

Prototype small, useful increments and learn from actual reading. Keep UX
requirements separate from implementation design. Tests should demonstrate user
behavior through composed components—not merely that an endpoint, parser or
bounded buffer works. Review cold and warm access, delays, fallback and boundaries,
not only the happy-path screenshot.

Technical safety remains required. It should be achieved behind the reading flow,
not used to justify avoidable user work. Never trade truthful source identity,
draft preservation or explicit publication confirmation for apparent convenience.

## Corrections to slice 029: required, not yet implemented by this document

| Rejected behavior | Required experience |
|---|---|
| A step-source failure ends with "open Whole job (paged) below" | Automatically use an appropriate alternative; present accurately scoped content in the same reading flow |
| Normal scrolling stops at a page boundary; `.` advances it | Continuous scrolling with next-segment prefetch and automatic acquisition |
| Loading is offscreen/indistinguishable from EOF | Visible pending/error/end state at the affected reading boundary |
| Width controls repeated in CI log chrome | Relevant local hints; resizing remains consistent without dominating log controls |
| A separate runs picker/view | Runs integrated into the CI sidebar tree |

This supersedes the UX choices in
[slice 029](../design/029-step-logs-and-loading.md), not its evidence about transport
limits. The README still describes shipped behavior until the implementation changes.

## Required review scenarios

Before a future CI UX implementation is accepted:

1. Fail the first acquisition path while an alternative succeeds. The user stays
   in the same task without selecting a transport or following a workaround.
2. Scroll through more than one fetched segment with delayed delivery. Prefetch is
   exercised; a visible loading boundary becomes content without changing the
   reader's place. Only confirmed EOF appears as the end.
3. Scroll away, switch items or fold a group while a read is pending. Late delivery
   cannot steal focus, reopen the group or jump the viewport.
4. Navigate runs/jobs through the sidebar tree and open visible step headers using
   both keyboard and mouse, including a narrow terminal. No hidden selection or
   separate runs mode is required.
5. Check local cues in both themes: relevant keycaps, obvious toggles and loading,
   no repeated global shortcut inventory, and retained drafts/source identity.

## Original instruction trail

These quotations are human instructions; assistant proposals and reviewer mail are
not treated as user decisions. Dates below are UTC.

| Source | Original instruction | Principle |
|---|---|---|
| [UX discussion, Oct 11 04:35](https://www.perplexity.ai/search/5a8e952d-8f2a-4732-8b3c-a0b5e51d2885) | "When the pending field is clear ... put the placeholder there." | Local loading cues were an initial requirement, not a new polish request |
| Same, 04:35 | "Prefetch: don't brute force scan everything. Just prefetch potential interests." | Bounded anticipation and fast continued reading |
| Same, 04:49 | "When local is not ready yet, use api request." | Automatic alternative acquisition |
| Same, 04:58 / 05:15 | "Let's focus on UX / feature discussion"; "add the specific behavior into the spec" | User behavior first, mechanisms separate |
| Same, 05:15 / 05:23 | Restore reading position; inline comments/editors; separate drafts; no F-keys | Stable context and approachable controls |
| [Acquisition correction, Oct 11 06:26](https://www.perplexity.ai/search/016afd8a-92ba-42a2-9438-174ad4b4a958) | "Like I said in ux specs, we should leverage async to load content from difference sources" | Async cooperation was explicitly reiterated |
| [Implementation conversation](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5), Oct 16 06:54, turn 2 | "As long as we don't overbuild ... more meaningful inputs as I try it out" | Small usable increments |
| Same, Oct 16 20:13 / 20:49, turns 3–4 | Faster opening; direct pane switching; overflow must be readable | Speed and direct access, not feature existence alone |
| Same, Oct 16 21:29, turn 6 | Clicking should move the cursor, not "the whole screen" | Independent cursor and viewport |
| Same, Oct 17 19:28, turn 17 | "naturally know what to press"; consistent keycap styling; smaller theme menu | Contextual discoverability without obscuring content |
| Same, turns 14–22 | Stronger contrast; top-aligned file jumps; compact metadata; "Omit `[0]`" | Reading hierarchy and restraint |
| Same, Oct 18 03:04, turn 26 | Step titles visible/folded; consistent width keys; in-panel loading; obvious toggles | CI must follow the same established principles |
| Same, Oct 18, correction after commit `57a9399` | "Users shouldn't know about 'paged'"; "preload at least for the next page"; "fold runs into the side bar, as a tree" | Current binding correction to the CI interaction model |
