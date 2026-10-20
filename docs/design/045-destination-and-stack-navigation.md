# Destination and native PR-stack navigation

## User task and scope

Open another PR, repository, Actions run/job, or URL without restarting ght.
Navigate a native GitHub PR stack, including merged, closed and draft members,
with authoritative ordering and readable status.

`Ctrl+o` and File → Open show a single address field. Accepted internal forms:
`42`, `#42`, `owner/repo#42`, `owner/repo`, canonical GitHub repository/PR URLs,
and Actions run/job/attempt URLs. Other HTTP(S) URLs, including anchored
comment/step/line deep links, are explicitly labelled **Open in your browser**
before Enter. Fragment URLs are not silently reduced to their enclosing resource.
Embedded credentials, controls and non-HTTP schemes are rejected. The mature
`open` crate handles detached OS browser invocation, not shell interpolation.
Demo mode never launches the browser.

`Ctrl+k`, the header Stack control and Navigate → PR stack open an ordered
picker with exactly one PR per line. Current PR and keyboard selection are distinct;
number and textual OPEN / DRAFT / MERGED / CLOSED / UNKNOWN status precede the
title on that same line. Long titles use the shared grapheme-aware clipping marker,
and the popup shrinks to its member count within the available height.
All states are openable through the same navigation boundary. The picker scrolls
with arrows or wheel. Enter and a deliberate click open; a drag does not.
Ctrl+r refreshes without dropping cached members or moving a surviving selected
member. Refresh errors label cached data rather than claiming no stack.

Alt+Left keeps at most 20 qualified destinations. This is destination-only
history, not a file/viewport/fold bookmark. Draft preservation is independent.

## Components and ownership

- `navigation`: bounded address parsing and typed destination/overlay state.
- `app/navigation`: input ownership, publication/editor guards, qualified history
  and transactional destination installation. It does not launch processes.
- `destination`: read-only native adapter using the existing staged PR reader,
  validating requested repository and PR number before the first installation.
- `main`: owns API cancellation/generation and rebinds CI, local Git and web
  workers only after a successful context change. Browser requests bypass the API
  job lane, as clipboard requests already do.
- `stack` / `github/stack` / `stack_worker`: typed membership, fixed endpoint
  parsing, independent bounded asynchronous read ownership.
- `ui/navigation`: compact overlay, status presentation and exact member hits.
  It clears background shortcut hits; selection's existing press/release arbiter
  rejects drags, stale stack serials and moved modal geometry.

Editors, confirmation dialogs, unsaved drafts and publication keep input
ownership. Address paste is one line and at most 8 KiB. Explicit github.com URLs
cannot be redirected through a different GH_HOST; relative identifiers retain the
configured host. Enterprise behavior is not newly runtime-qualified here.

## Navigation transaction

The old view and repository remain installed until the initial destination read
succeeds. The old progressive read is cancelled by the generic job lane. If it
was incomplete, retained content is marked partial with Ctrl+r retry; an
unvalidated diff retains its `diff_pending` write guard rather than pretending
to be complete. Escape or failure cannot leave a permanent loading claim.

Successful installation creates a fresh App context with the same profile,
account, theme and preferences. The generation is never reset. Repo-bound workers,
CI caches and local comparison scope are replaced. Same-repository web consent,
bounded snapshots and prefetch visit suppression survive, but requests and visible
targets do not. A different repository needs new consent; grants never broaden.
Saved review and conversation files are loaded by repository/PR identity, not
merely PR number. An installation failure invalidates queued diff/discussion
receipts before they could apply to the previous context.

## Authoritative stack acquisition

The adapter first requests
`GET /repos/{owner}/{repo}/stacks?pull_request=N&per_page=2`, then gets the unique
stack's detail resource. The list representation omits titles/URLs, whereas
detail includes them; this avoids one PR request per member. Both routes are
documented in the [GitHub stack REST API](https://docs.github.com/en/rest/pulls/stacks)
and independently visible in the [public list](https://api.github.com/repos/github/gh-stack/stacks?pull_request=528&per_page=1)
and [detail](https://api.github.com/repos/github/gh-stack/stacks/530) responses.

Only stack endpoints opt into API version `2026-03-10`; unrelated read/write
routes retain their existing version. The adapter validates a unique positive
stack number, 1–200 unique positive PR numbers, same-repository member URLs,
required bounded titles and current-member presence. Detail order is preserved
bottom-to-top, never sorted by PR number. A non-null merged timestamp takes
precedence over closed state. Nullable base SHA is not a membership failure.

Only a successful empty filter proves no native stack. Permission, unsupported
API, malformed, ambiguous or oversized responses are unavailable states, never
heuristic branch/body-link fallbacks. The worker owns repository, PR, generation
and request serial; it never advances App generation or cancels the staged PR
reader. Fresh data preserves selection by PR number when possible.

## Qualification boundaries

Use real parser/store/renderer composition for cross-repository same-number
navigation, partial-read interruption, failed installation and queued data,
stale stack receipts, refresh retention, modal ownership and deferred clicks.
Exercise mixed-status 12-member demo stacks at 55×12 and 80×24 through a real PTY.
Native screenshots must come from the release binary.

Public native-stack endpoints were read successfully; the screenshot's private
`ppl-ai/air` target returned 403 under the available integration and was not
retested with broader authentication. This does not establish that target's live
stack membership or accessibility. General browser display, exact internal
deep-link anchors, viewport bookmarks and broader enterprise qualification remain
outside this increment.
