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
