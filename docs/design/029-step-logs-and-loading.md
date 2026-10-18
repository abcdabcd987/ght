# Step logs, bounded reads, and visible loading

Status: implemented and qualified, October 18, 2026.

**Subsequent UX correction:** the user rejected exposed/manual paging, manual
fallback selection, repeated width hints and the separate runs view. This document
records what shipped, not approval of that interaction model. Follow
[UX principles and prior corrections](../spec/007-ux-principles.md) for the next change.

## User-facing contract

- Actual Actions steps, with names/status and prominent expandable rows, remain
  visible for completed jobs before any output is fetched. Opening a step loads
  its output; nested log markers are not substituted for step identity.
- Large outputs use bounded acquisition and explicit paging, not the generic
  64 MiB all-or-error subprocess collector. Memory, decoded retention and
  projection stay bounded; unavailable/partial/error are not empty success.
- `[` / `]` changes sidebar width in both PR and CI views. Workflow runs are
  chosen explicitly from a labeled current-head picker, not implicit previous/
  next navigation. Attempts show current/latest-known counts with keycaps.
- In-panel placeholders distinguish unrequested, loading, refreshing retained
  data, failed/partial, and confirmed empty results, including PR activity.
- All CI acquisition is read-only and qualified by exact origin, revision,
  run/attempt/job/step. Late responses never reopen a collapsed step or restore
  a previous selection. No publication, draft, or source authority is added.

## Transport qualification

The documented selective step-log route currently returned 404 for the owned
test job and the unauthenticated public example; it must not be assumed usable.
The ordinary owned job-log endpoint supports HTTP byte ranges in the observed
transport (206 with a matching Content-Range and bounded body). Public example
logs remain permission-dependent; no authenticated retry against other public
repositories is authorized in this environment.

Owned whole-job ranges returned exact first/next/tail slices with stable ETags;
an intentionally wrong If-Range still returned 206, so the reader compares
response validators/total/range itself. The frozen-attempt archive varied between
13 members (including real step numbers 1–9,18,19) and only whole-job/system
members. Archive Range was ignored with 200, so it is never treated as random
access. These observations are transport qualification, not universal API promises.

## Components and lifetimes

- `ci::OutputId` separates a whole job from an actual step number plus wire array
  position. Step numbers and nested raw-line groups are different typed namespaces.
- `github::ci_logs` owns bounded spools, range validation, ZIP preflight, exact
  association and sanitized pages. Existing generic JSON/Git capture stays 64 MiB.
- `ci_worker` owns the store through cancellable reads; changing origin/run or
  closing CI joins the reader before dropping files. The store is not draft state.
- App acceptance requires exact context/read serial/run/attempt/job/output.
  Closed outputs reject late data. Page history changes only after successful
  delivery, and explicit user scrolling cancels a pending page-reveal intent.
- The renderer caches a bounded projection and preserves typed raw-line/header
  landmarks across polling; it does not clone a full remote log each frame.

## Step association and defensive limits

The direct step endpoint is preferred. When unavailable, use a frozen completed
attempt archive only with complete job coverage, unique conservative ASCII job
names requiring no server filename transformation, and exactly one matching
`job-name/actual-step-number_*.txt` member. Missing members invalidate the archive
for a later explicit retry. Whole-job output is never attributed by timestamps,
matching step titles or archive ordinal.

Each private disk spool is capped at 480 MiB, including actual writes; aggregate
overlap remains under 2 GiB. The selected archive member is fully decoded and CRC
checked before viewing, with cancellation/deadline checks on compressed and decoded
reads. Output windows are at most 1 MiB/30,000 lines, each line at most 8,192
characters; four parsed windows are retained. Whole-job byte windows are explicit,
not an unlimited download or true live streaming.

Before ZIP library allocation, preflight bounds the central directory to 8 MiB
and 10,000 entries, rejects alternate EOCD/ZIP64 records, multipart/encrypted data,
unsupported methods/path extras and duplicate names, and checks all offsets.
Selected member reads enforce local/central header consistency. Remote paths are
never extracted. Download errors are status-only so signed redirect capabilities
cannot leak into the UI.

Continuous sanitization preserves UTF-8/control parsing across downloaded chunks;
window cuts prefer complete lines. Elapsed timestamps use the first qualified
job-prefix timestamp across steps/pages; if unavailable, absolute text is retained.
Group completeness is local to the retained window, and truncation/partial coverage
is explicit.

## Interaction and loading

Completed jobs show actual named step rows collapsed and immediately selectable.
Prominent `+`/`−` keycaps, click/Space hints and exact per-output loading/error/empty
states replace the hidden outer fold. `End` follows already loaded output only.
`z`/`Z` never downloads all steps implicitly. Whole-job fallback is a separate row.

`[`/`]` shares saved sidebar width with the PR view. `w` opens a modal explicitly
scoped to the loaded commit across workflows/events, not PR history. Typed cursor
and viewport survive reordered results; only Enter commits. At 55×12, at least one
choice and distinguishing run ID remain visible. `{`/`}` has keycap styling and
current/latest-known attempt counts.

CI and Activity have in-panel/sidebar loading placeholders; confirmed empty and
failed/unavailable differ. Activity acquisition follows `DiscussionState`, not the
diff worker's busy flag. A failed initial diff marks discussion unavailable rather
than leaving an eternal loading cue, without clearing the diff publication guard.

## Qualification scope

Functional read-only API fixtures compose real ZIP/filesystem/parser/App/Ratatui
components, including >64 MiB output, range drift, retry, compressed-read
cancellation, malformed ZIP identity/CRC, narrow picker layout, reorder, lazy
loading and late-response viewport preservation. No live publication testing.

The supplied public FlashInfer URL remains unqualified end-to-end because its
unauthenticated log endpoint returned 403; no credentials were retried against
that repository. The reader still requires API permission even when a browser UI
can show a log. Larger-than-spool archives, missing step members, unsupported
filename mappings and servers ignoring Range are explicit limits.

### Final evidence

- Independent `cargo fmt --all --check`, locked/offline all-target tests and
  Clippy with `-D warnings`, plus `git diff --check`: pass.
- 265 tests passed (255 library, 4 CLI, 2 coverage, 4 contract); two intentional
  measurements ignored. Release binaries/examples built locked/offline.
- Independent before/after source manifest fingerprint:
  `a7e90c4314d9c1ad6445511a257c40b15b846b2bae3d73ecd5ec2335a16a832a`.
  Baseline: `de457ee327b30201b30eecd3969bca133e2065df`.
- Real PTY demo and owned Actions URL: visible folded step headers, lazy opening,
  in-flight cancellation on exit, exact terminal restoration and no PR draft files.
- Native light/dark review: actual step rows, nested click folding, timestamp
  backgrounds, current/total attempts and shortcut keycaps.
- Owned run `39088594125` / job `117560274889` read-only CLI smoke: 11 steps,
  whole-job window 1,365 lines/30 groups, untruncated. Step 1 was correctly reported
  unavailable in the returned archive; whole-job fallback remained available.
- Isolated release synthetic 30,000-line window at 120×36, 1,000 cached frames:

  | Window | First projection + draw | p50 scroll + draw | p95 | p99 |
  |---|---:|---:|---:|---:|
  | Ungrouped | 19.80 ms | 229.0 µs | 236.6 µs | 274.1 µs |
  | 10,000 groups | 18.89 ms | 246.6 µs | 260.7 µs | 468.3 µs |

  These are local synthetic viewport measurements, not network latency or a
  claim that the supplied public large-log URL was successfully downloaded.
