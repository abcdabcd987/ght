# Working on ght

## Delivery

- Build small, usable increments. Read `docs/spec/000-first-prototype.md` and
  `docs/design/000-engineering-plan.md` before expanding scope.
- Never open pull requests for this repository. The user authorizes direct pushes
  to the existing default branch, `master`. Do not rename it merely because the
  user calls it "main".
- Keegan owns planning, implementation, and final commits/pushes. The user
  explicitly removed the Andy handoff: use subagents for independent review,
  not implementation. Review tests, limitations, and evidence before landing.
- Existing long-term specs remain direction, not a checklist to complete before
  the first prototype. Mark defaults and deferrals rather than blocking on a
  questionnaire or claiming unimplemented requirements are satisfied.

## UX contract

Read [UX principles and prior corrections](docs/spec/007-ux-principles.md) before
changing interaction design. These are user requirements, not suggestions inferred
from the current implementation. Newer explicit corrections override older designs.

- **Design the user's task, not the transport.** The user reads a diff or log;
  they should not manage API/local/archive modes, byte windows, or manual paging.
  Try appropriate alternative sources automatically (or concurrently when useful).
  One source failing is not a user-facing dead end while another can satisfy the
  task. Keep fallback content accurately scoped; never invent step/source identity.
  A step click must remain a step: opening all-job output is not a per-step
  fallback. Runtime job summaries are not Checks output. Audit original requests
  against end-to-end behavior before calling a related implementation complete.
- **Make reading continuous and anticipatory.** Show useful content promptly,
  reuse cached data, and prefetch likely next content. For logs, preload at least
  the next segment and fetch through ordinary scrolling; do not require `.` or
  another page-management command. Keep work bounded and foreground input responsive.
- **Loading is visible where it matters.** Put a placeholder/status in the affected
  pane or at the reading boundary; use the status bar for background work without
  a natural location. Distinguish loading, refreshing, empty, failed, partial and
  confirmed end. A local buffer boundary is not EOF. Retain readable content.
- **Preserve the reader's context.** Cursor and viewport are independent. Clicking
  visible content must not recenter it; late reads, source handoffs, prefetch,
  theme/layout changes and refresh must not steal position, focus, folds or drafts.
  Preserve reading state while its identity remains valid; if the target changes
  or disappears, explain that instead of silently retargeting to unrelated content.
  Explicit file jumps top-align the file; ordinary scrolling does not.
- **Use hierarchy, not unnecessary modes.** Put related navigation in the sidebar
  beside the content. CI runs belong in a sidebar tree, not a separate runs view.
  Keep actual step titles visible when folded. Preserve inline discussion/source
  context; dialogs must be compact and must not obscure content without a reason.
- **Be consistent and selectively discoverable.** Familiar keyboard and mouse
  actions must agree across views; `[`/`]` resize width, not select runs. Show
  available local actions for the **active cursor's context only**, with consistent
  bold/background keycaps, including inline reply and resolve/unresolve. Never
  advertise the same key on every visible comment: its owning target must be clear.
  The bottom key bar is for
  global navigation/actions only, not item-specific commands. Do not put `[ / ] width`
  in CI log chrome or flood it with global controls. Help must never be required
  to discover the ordinary action space; no F-key-only actions.
- **Compose in context.** Inline replies belong below their original comment in
  both Activity and the diff; PR conversation comments are composed in the PR
  reading flow, not a popup. The overall review message and Comment/Approve/Request
  changes decision belong together in a compact "Finish your review" popup.
  Sidebar review previews show their actual message or `(No message)`, never a
  synthetic "N inline comments" replacement.
- **Mouse affordances share action semantics.** Hovering a commentable diff line
  shows a right-edge `[+]`; hovering an enabled menu or button highlights its real
  hit target. Hover alone must not move selection or retarget a comment action.
- **Make visual hierarchy serve reading.** Use strong contrast, clear section
  boundaries, obvious selection/fold controls and readable prose/table widths.
  Keep overflow reachable and metadata compact; omit meaningless zero badges.
  Show useful time context (local timezone for activity, elapsed time for logs).
- **Protect the user's work.** Independent drafts survive navigation and refresh.
  Reading and normal exit never publish. Automatic read fallback is not permission
  to escalate access, change source identity, or retry uncertain writes.
- **Qualify the experience, not just the plumbing.** Before landing, exercise the
  complete task with cold/slow reads, first-source failure, fallback, long content
  and viewport boundaries. Verify visible loading/end cues and ordinary keyboard/
  mouse behavior. Passing transport tests, benchmarks and screenshots alone do not
  establish good UX. Reviewers must check these rules as well as technical safety.

## Design

- Define each component's responsibility, boundary, knowledge, and interface.
- Compose small components with explicit ownership and lifetimes. No global
  application state, mutable singletons, service locators, or plugin registries.
- Prefer composition and static dispatch. Invert dependencies at actual effect
  boundaries, not through speculative general-purpose frameworks.
- Parse external data into meaningful types. Distinguish source coordinates from
  screen rows, missing content from empty content, and uncertain publication from
  success. Make invalid states difficult to construct.
- Keep one semantic path behind adapters. Terminal rendering must not own
  publication policy or draft persistence.
- Prefer mature libraries for terminal/input/editor plumbing. Start with one
  Rust package and ordinary modules; extract crates only for demonstrated needs.

## Testing

- Rust tests belong in separate files, never inline in implementation files.
  Use `tests/` for integration tests and separate unit-test files wired with
  `#[cfg(test)]` module declarations when private component access is needed.
- Write tests with components. Test observable behavior and edge cases rather
  than private implementation details or call-count choreography.
- Test composed components and their interactions, not just isolated helpers.
- Prefer real inexpensive components (parser, filesystem, renderer, tiny Git
  repository where relevant). Next prefer functional fakes. Use handwritten
  spies/stubs only for interface contracts. No mock frameworks or monkeypatches.
- Cover draft recovery, Unicode, unavailable/truncated patches, stale revisions,
  failed saves, late network results, cancellation, and uncertain writes.
- Use Ratatui's real test backend for rendering and a real PTY for terminal
  lifecycle checks. Never publish test reviews to unrelated live PRs.
- Before landing: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, a release build, and a usable launch/smoke test. Record exact
  evidence and remaining limits, not unsupported scale or platform claims.

## Safety

- No checkout/reset/stash/clean of a repository being reviewed. No repository
  source execution, hooks, or shell interpolation from remote content.
- Keep credentials out of configuration, fixtures, drafts, and logs.
- No publication on navigation, Enter in text, Escape, or normal exit.
- Save drafts independently; never silently replace corrupt or unknown state.
- Persist send intent before publishing; preserve drafts after failure or
  uncertainty, and never automatically retry an uncertain write.
- Use `apply_patch` for manual code edits. Keep build outputs and local credentials
  out of Git. Deliberately vendored runtime data (such as bundled theme palettes)
  must include pinned provenance, its license, and a reproducible import.
