# Large PR coverage and stress qualification

## Scope

Use `flashinfer-ai/flashinfer#6584` as an exact, read-only stress case, not a
synthetic stand-in. Work is implemented here and independently reviewed before a
direct `master` push. No live review writes and no repository source execution.

1. Capture the public PR header and all paginated file responses; verify revision
   identity and retain the full-diff endpoint's error as evidence.
2. Represent missing, invalid and no-text-change patches separately. Preserve
   rename provenance; do not infer binary content from an absent `patch` field.
3. Replace repeated global missing-patch notices with a bounded coverage summary,
   file-local explanations and visible sidebar markers. Keep non-file warnings.
4. Replay the exact responses through the production API parser, application and
   renderer. Measure projection, input/draw, coloring and memory separately from
   network acquisition. Add composed regression tests with small fixtures.
5. Run independent review, format/Clippy/tests/release/PTY and native visual
   checks. Record actual limits and results.

This slice does not introduce background Git acquisition or reconstruct omitted
patches. A readable partial PR is not a claim of complete review coverage.

## Initial evidence

Read-only public GitHub API, October 16, 2026:

- PR head `449979909b17b6c3b1ca82da9ac85ba2f701bd7c`,
  base `8dad2adc7fb11260230ac14795e179350d79a251`.
- 518 files, +109,381 / −8,301.
- Full-diff response: HTTP 406, `too_large`; message specifically says the diff
  exceeds **300 files** and suggests the paginated files API or a local clone.
- Six paginated file responses contain all 518 entries. 491 include `patch`;
  27 omit it. Eight omissions are renames with zero added/deleted lines; 19 have
  actual changes. Returned patch strings total 1,660,942 UTF-8 bytes.

Source: <https://github.com/flashinfer-ai/flashinfer/pull/6584>.

## Implemented boundaries

- `PatchCoverage` distinguishes parsed/count-validated patches, rename metadata,
  absent patches and invalid/incomplete patches. Metadata counts must be unsigned
  integers, never invented zero values. Invalid patches expose no source anchors.
- Zero-text-edit rename metadata is not proof of identical binary bytes, modes
  or file contents. `previous_filename` is presentation-only; source anchors
  continue using the current filename and accepted base/head.
- One compact coverage summary replaces one warning per omitted patch.
  Unavailable files have sidebar `!`, file-header/local explanations, a persistent
  footer count and scrollable diagnostics. General PR warnings remain separate.
- Background syntax completion updates existing rich cells using their accepted
  file's source-line index. It does not rebuild source strings, prose, layout,
  viewport, anchors or drafts. Snapshot/theme invalidation remains unchanged.

## Qualification

All 491 returned patches parsed with matching added/deleted counts; no invalid
patches in this snapshot. The 19 unavailable changed-file patches represent
**+94,807 / −2,219 = 97,026 changed lines**, about **82.45%** of the PR's reported
117,682 changes. Filenames loaded is emphatically not source coverage.

Linux release replay, same captured REST responses, split/all-files/tree,
160×48 real Ratatui TestBackend; source strings checked against styled cells.
Network and discussion acquisition excluded. Original implementation measured
once, final implementation three times:

| Measure | Before | After (three runs) |
| --- | ---: | ---: |
| Accepted snapshot/application projection | 99.91 ms | 73.66–97.82 ms |
| First viewport draw after projection | 1.34 ms | 1.20–1.32 ms |
| Active move/draw p95 during coloring | 1.77 ms | 1.46–7.65 ms |
| Maximum color-completion UI work | 108.55 ms | 5.69–10.39 ms |
| Peak process RSS | 174.6 MiB | 133.4–133.6 MiB |
| Colors settled (including polling cadence) | 1.79 s | 1.57–1.71 s |

After: 30,891 parsed patch rows, 30,644 projected rows (including rename
provenance and prose). Counts differ from the original projection due to the UI
changes. Draw percentiles have only 27–29 active samples per final run, so these
are descriptive fixture measurements, not a general latency guarantee.

The reproducible public capture script checks head/base again after pagination.
The example provides both headless measurements and a temporary-state,
network-disabled native view. No captured source payload is vendored in Git.
Regression tests use small functional API data plus real parser, document,
renderer, syntax worker and draft/publication contracts. No mocks/monkeypatches.

Remaining limits: omitted patches are **not recovered**, initial all-files
projection remains synchronous and memory-resident, syntax queues are not
memory-bounded, and no full-PR/Hunk/network-latency comparison is claimed.

Final gates: **96 passing tests** (87 library, 3 CLI, 2 coverage-composition,
4 review-contract), formatting, warning-free all-target Clippy, release binary
and examples, checked-in PTY smoke, capture-script syntax and whitespace checks.
Both independent reviewers approved; their full-suite runs covered 95 tests,
followed by targeted final-delta checks. Native Alacritty inspection of the
captured PR verified the compact summary, local omission text and visible
footer count. No live GitHub review writes were performed.
