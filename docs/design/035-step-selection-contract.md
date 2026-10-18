# A step selection never widens its source scope

Status: implemented and qualified for the selection/scope contract.
Baseline `149d37f`; exact owned-job source availability remains open.

Historical boundary: the later user correction and
[036](036-reconstructed-steps-and-progress.md) supersede the prohibition on using
combined logs internally. They allow explicitly labeled reconstructed spans,
without restoring the all-job card or accepting a broader response for a step.

The latest user correction requires per-step-only reading. Slice 034 improved
cache reuse but deliberately left the broad fallback open; this increment removes
that incorrect interaction independently of the still-unqualified web reader.

## Boundaries

- Acquisition may try the identity-qualified selective endpoint and a unique
  member of the frozen attempt archive. Both must return the exact requested step.
- An absent or ambiguous member is a local read failure, not authorization to
  download or display the combined job stream.
- App admission rejects a response of a different scope without replacing any
  retained bytes, changing the selected step, folding it, or revealing another group.
- The job page contains actual step headers, not an all-job card. Folding,
  continuous reading, pause/follow, cached reentry and stale-result rejection retain
  their shared implementation.
- Errors are local to the requested step and retry that exact step. Missing output
  is neither a successful empty log nor proof that the execution produced no output.

The whole-job decoder remains an independently tested transport primitive; it is
not a user-facing fallback. Renderer tests previously using that card migrate to
actual metadata-backed step outputs without dropping their continuity assertions.

## Acceptance

Use the real renderer and archive components to exercise: endpoint failure plus a
job-only archive; rejection of a broader response; retry and a later exact result;
folding/navigation before a late reply; reuse of a valid archive for another exact
step; and absence of an all-job card at wide and narrow widths. Run the complete
format/test/Clippy/release/PTY gates and inspect the native result before landing.

This does not claim that the supplied GitHub job's missing step boundaries have
been recovered. Runtime summaries, active console streaming, and identity-bearing
failed-test counts remain separate open requirements.

## Evidence

- 324 tests passed: 314 library, 4 CLI, 2 coverage, 4 contract. Two release-only
  measurements remain intentionally ignored. Formatting, all-target Clippy with
  `-D warnings`, diff check, release build and four PTY smoke groups passed.
- The 93-file source/test manifest was unchanged during the final serial gate:
  `7c4ca436407115e1256f8c7d8485d0fc9a27fee962696b470afeea7d7695c4e7`.
- Independent source reviewers approved scope enforcement, retry ownership and
  cache refresh. The parent executed runtime gates; source review is not a second
  independent runtime certification.
- Native terminal demo inspection confirmed the real footer hover/click,
  step-local fold/reopen and absence of an all-job card.
- A real Worker/App/TestBackend mouse journey for run `39100012199`, attempt 1,
  job `117594181688`, head `6955dcd04a4125349dba1031f424a983dd9e3924` returned
  unavailable for step 8 in 1,808.8 ms and step 6 in 659.0 ms. Both preserved the
  selected/open step and admitted no Job bytes. These are single observations of
  error presentation, not successful retrieval benchmarks.
- During the 034 hosted run `39108264130`, job `117618698733`, completed steps at
  positions 3 and 5 also returned HTTP 404 while the job remained in progress
  before and after the reads. This qualifies failure in this transport, not a
  universal GitHub limitation or a working active-console source.

At the 035 gate, signed-in web inspection was pending permission. The user later
authorized read-only Comet inspection: all eleven step bodies were captured as
the independent 036 oracle. No browser credentials, cookies or signed URLs were
exported; no runner credentials were accessed.
