# Reconstructed step logs and visible download progress

Status: implemented and locally qualified over `0c557b8`.

The user challenged the assumption that absent per-step ZIP members imply unusable
job content. Independent authenticated web reads now show that all eleven outputs
in the supplied job occur contiguously in the combined log, covering 1,425 lines.
This establishes recoverable content for the fixture, not a universal parser.
The user also explicitly requests downloaded/total size in loading placeholders.

## Contracts

- Keep the actual selected step, without an all-job card or implicit retargeting.
- Prefer native per-step output on initial acquisition and known exact members
  over warm reconstructed spans. When unavailable, index a uniquely associated,
  bounded complete job member once and reuse its inferred spans across selections.
- Recognize runner execution preludes and lifecycle anchors; suppress nested
  composite actions. Align monotonically to frozen metadata, using names and
  timestamps as supporting evidence. A prelude's endgroup does not end stdout.
- Return only independently bracketed, unambiguous spans. Mark them persistently
  **Reconstructed from job log**; uncertainty is not exact source provenance.
- A warm inferred span is reusable without probing the remote endpoint again.
  Missing inferred spans do not suppress native acquisition; explicit initial
  retry resets acquisition so newly available native content can be discovered.
- Bind tokens to source bytes, metadata, method version, and selected span.
  Retain cancellation, bounded spooling, continuity, fold and stale-response gates.
- Count actual downloaded body bytes; show total only from qualified HTTP headers.
  Keep headers/capability URLs out of spools, diagnostics, and progress.
- Use one latest progress slot per exact request, not a growing chunk-event queue.
  Progress is nonterminal, paint-only, visible at the relevant loading boundary,
  independent of log horizontal scrolling. Unknown totals show received bytes.
- If its loading boundary is just offscreen, a visible owning step/seek header
  carries compact progress instead. Progress itself never scrolls the viewport.
- Distinguish connecting, downloading, preparing, and indexing; downloaded bytes
  are not decoded bytes or proof of a successfully reconstructed log.

## Acceptance

The algorithm must recover all eleven independent web outputs without using their
offsets, including twelve nested action scopes, custom naming and gapful step IDs.
Mutation cases cover ambiguity, missing headers, skipped/same-second steps,
cleanup, fragments, cancellation, source/metadata replacement and partial success.
Composed tests must reach readable selected-step output through a missing selective
endpoint and combined-only ZIP, then reuse it offline for another step.

Native transfer tests cover known/unknown totals, partial arrival, short/excess
bodies, bounded headers, encoding, cancellation and redaction. Renderer tests
cover narrow and horizontally scrolled initial/forward/backward loading, exact
request ownership, retained content and terminal cleanup.

Full format/test/Clippy/release/PTY gates plus an actually readable launch of the
supplied job are required before delivery. Runtime summaries, live active-console
streaming and identity-bearing failed-test counts remain separate open requests.

## Qualification evidence

- Frozen serial gates: **340 passing tests** (330 library, 4 CLI, 2 coverage,
  4 contract); two release-only measurements intentionally ignored. Formatting,
  all-target Clippy with `-D warnings`, debug/release builds, diff check and all
  four PTY groups passed.
- The 100-file source/test manifest remained unchanged through those gates and
  live qualification:
  `cb43b60771d28cb9c370501d5410d4851a746933da12db279942108842970493`.
- The first full attempt encountered the existing 512 MiB free-space guard after
  accumulated Cargo incremental artifacts filled the sandbox. Regenerable build
  cache was removed and the full gates rerun; the production guard was not changed.
- Three independent reviewers inspected source/test code for reconstruction,
  transport/cache safety and App/worker/rendering ownership. The parent alone
  executed the runtime checks; source review is not independent runtime evidence.
- Real Worker/App/painted-mouse reads used the supplied run `39100012199`, attempt 1,
  job `117594181688`, head `6955dcd04a4125349dba1031f424a983dd9e3924`.
  **All eleven reconstructed outputs matched the independent authenticated web
  bodies after timestamp-prefix parsing**, totaling 1,425 lines. The scanner
  consumed only ordinary API metadata and the combined archive, not web offsets.
  The harness folded each previously verified step before selecting the next,
  respecting the existing bounded reading-window policy.
- One unthrottled debug Worker/TestBackend observation at 180×50 measured
  **1,829.1 ms** cold step-8 click→readable frame and **37.7 ms** for the next
  cached step, step 6. Remaining cached selections ranged from 23.3–30.6 ms.
  These are individual network/UI observations, not percentile guarantees.
- Native release UI read the actual job through the same configured CLI authority,
  attached to the Desktop via a private PTY bridge. A test-only stdout throttle
  slowed that one archive download for visual inspection; its unknown-size
  response showed `Downloading logs: 3.7 KiB received`, then the selected PTY
  step displayed its four PASS lines and visible reconstructed attribution.
  No fabricated total, all-job card, browser credential export or remote mutation
  was involved. Known-size partial progress is covered by real pipe fixtures.
- Release synthetic cached rendering, 7,998 lines / 2,666 groups at 120×36:
  first projection 4.76 ms; 1,000 scroll/draw samples p50 237.2 µs,
  p95 393.4 µs; 100 warm reopens p95 241.2 µs. This is bounded renderer evidence,
  not remote opening latency or million-line qualification.

Supported completed-job runner framing is now practically readable. Ambiguous or
unsupported reconstruction remains a step-local limitation, and warm inferred
spans do not promise to probe a newly appearing native endpoint on every click.
