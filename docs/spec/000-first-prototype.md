# First usable prototype: terminal PR review

Status: current milestone, authorized October 15, 2026. This small delivery slice
supersedes the earlier proposed release sequence, not the longer-term product
requirements. The user wants to learn by using the application, without answering
the open-question register first.

## Done means

1. Install/build one native Rust binary and launch an offline demo or an authorized
   GitHub repository/PR using the user's existing GitHub CLI login.
2. List and open PRs, or open a PR by number. Show useful loading/error feedback;
   waiting on GitHub must not prevent quitting or navigating.
3. Read PR metadata, description, available discussion, a file list, and unified
   diffs with source line numbers. Navigate files and search loaded changes.
   Missing or incomplete content is identified, never rendered as an empty file.
4. Compose an overall review and independent line comments, retain them on the
   local device across navigation and ordinary restarts, and distinguish drafts
   from explicitly staged comments.
5. Prepare an approve/comment/request-changes review, inspect what will be sent,
   and explicitly confirm publication. Reject detected base/head changes. Preserve
   text on failed/uncertain sends and prevent blind duplicate retries.
6. Show useful key cues and help without F-keys. Keep the shell usable in a
   typical terminal; explain narrower-window limitations.
7. Ship behavior tests, composed tests, terminal smoke evidence, installation
   instructions, and honest limitations. No review/comment is posted to a real
   PR as a test without specific authorization.

The initial implementation may make presentation compromises (per-file unified
diffs and a simple PR discussion view rather than all long-term layout controls).
Record them explicitly rather than describing the full product spec as delivered.

## Not in this milestone

Browser/WASM, issues, standalone code browsing, live CI logs, background Git
acquisition, a general cache, split/full-file diffs, source-aware clipboard,
images, configurable themes/settings UI, remote draft synchronization, thread
reply publication, and a million-line performance guarantee.

These are deferred capabilities, not rejected requirements. In particular,
API-only access here does not redefine the agreed long-term automatic background
preparation policy. Review progress/checklists, previews, and richer timelines
should follow actual use rather than delay the first working reviewer.

## Temporary defaults

- Native terminal first; qualify the environments actually tested.
- GitHub.com with authenticated `gh`; no new credential store or hosted service.
- Local durable draft files, not disposable cache; one writer per profile.
- Unified per-file patches; no assumption that GitHub supplies every patch.
- Simple visible keybindings and normal CLI overrides.
- Require an explicit publication confirmation; uncertain outcomes require
  inspection/reconciliation instead of automatic retry.

Source: [prototype kickoff](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5).
