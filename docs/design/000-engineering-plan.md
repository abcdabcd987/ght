# First prototype engineering plan

Status: implementation plan, October 15, 2026. The goal is the
[first usable terminal reviewer](../spec/000-first-prototype.md), not an early
implementation of every box in the research architecture.

## Ownership and landing

Keegan plans and implements; subagents provide independent review. Accepted work
lands directly on `master`; never open PRs. The user explicitly superseded the
initial Andy delegation request: "It's just you. You can spawn subagents for
review." No implementation handoff is required.

## Small architecture

One Cargo package with ordinary modules. Model/review logic does not depend on
terminal widgets, subprocess syntax, or global state.

| Boundary | Owns | Does not own |
|---|---|---|
| Domain/diff | Parsed repository/PR/revision identity, hunks, source anchors, coverage | Screen coordinates, auth, subprocesses |
| GitHub adapter | Fixed `gh` argv, API DTO conversion, pagination, errors | UI state or draft deletion |
| Draft store/review state | Independent compositions, staging, atomic persistence, send intent and outcome | Rendering or network retries |
| Application | Navigation, focus, current resource, explicit actions/effects | Credential material or terminal protocol |
| Terminal renderer | Visible document projection, input cues, editor view | Publication policy |
| Native assembly | CLI, owned workers, event loop, terminal restoration | Hidden service lookup |

Use Ratatui/Crossterm and a mature multiline editor where compatible. Reuse `gh`
for native authentication and API access. Prefer an ordinary bounded worker and
channels over adding an async framework unless the implementation needs one.
Use atomic JSON files for the small draft store rather than a database service.
The lockfile, compilation, and tests qualify the chosen versions.

## Work items and acceptance

| ID | Work item | Review evidence |
|---|---|---|
| W0 | Split existing documents; preserve requirements, proposals, and open questions separately | Source-section coverage map; current milestone clearly overrides old sequencing |
| W1 | Domain values, unified-patch parser, source anchors | Add/delete/context, multiple hunks, rename/binary/missing patches, malformed input and Unicode |
| W2 | GitHub CLI read and review adapter | Typed JSON conversion, pagination/coverage, fixed argv, errors, read-only real smoke; no live test writes |
| W3 | Independent drafts and safe publication state | Real temporary store round trips, atomic save/corruption/lock behavior, base/head binding, failed and uncertain send retention |
| W4 | TUI/app composition and native entry point | Demo + live PR launch, navigation/search/editor, loading/error/late-result behavior, real renderer tests |
| W5 | Integrate publication and recovery | Explicit staged inclusion/confirmation, detected stale comparison refusal, journal-before-send, no automatic uncertain retry |
| W6 | Independent review, regression fixes, qualification, direct push | Format, warning-free Clippy, tests, release build, PTY and visual smoke, measured small-fixture timing, README limits |

Reviewers receive bounded source scopes and acceptance contracts. Keegan
implements each item, runs behavior tests, addresses independent review
findings, and commits only after the acceptance gates pass.

## Review checklist

- Keep every Rust test body in a separate test file; implementation files may
  contain only conditional module declarations pointing to those test files.
- Each component knows only what it needs; state/lifetime is explicit.
- Real parser/store/renderer composition is tested, not replaced by canned mocks.
- Functional fakes model remote behavior; handwritten spies only check adapter
  contracts. No mock frameworks, monkeypatching, inheritance, or registries.
- A display row cannot become an unchecked review source anchor.
- Missing/partial data, stale results, old heads, and unknown send outcomes remain
  explicit. No silent empty-success fallback.
- Navigating, typing Enter, or leaving an editor never publishes.
- Independent drafts survive refresh/restart; a send clears only confirmed sent
  content. Save failure is visible and does not permit false "saved" claims.
- A crash between send intent and response is conservative; no exactly-once
  guarantee or unsafe automatic retry.
- Network work does not block input; owned subprocesses/workers terminate safely.
- Installation and supported limitations match executable evidence.

## Measurements

Record actual cold build and warm demo/viewport timings with fixture size and
environment. These qualify only the measured prototype path. No synthetic
million-line, Linux-repository, browser, or cross-platform claims without the
corresponding evidence.
