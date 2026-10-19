# Runtime job summary discovery

Status: cookie-backed retrieval verified outside the browser, October 19, 2026
UTC (October 18 PDT). Investigation only; not yet a `ght` reader.

## Verdict

A one-time, explicitly authorized cookie export is sufficient for a normal HTTP
client to discover and retrieve this private repository's runtime summary.
Importing **`user_session` alone** worked, including when the first request was
discovery or raw Markdown rather than `/login`. Neither an extension nor a
running browser was needed by the HTTP reader.

This retrieves the **job's runtime summary**, not Checks output. It does not
establish an API for recovering each contributing step's separate summary or
attributing arbitrary Markdown ranges to individual steps. Live console streaming
also remains unverified.

The mechanism is an undocumented GitHub web interface, not a supported REST API.
Cookie portability is demonstrated for this account and these runs; long-term
session durability, enterprise SSO/IP policies and other accounts are unqualified.

## Known-positive probe

Commit `9ab6aa1153956be7f81c91dc93f8499b25204b27` adds a separate
`summary-probe` CI job that writes marker `ght-summary-probe-v1`, repository,
run, attempt and SHA to `$GITHUB_STEP_SUMMARY`.

Run [39183185655, attempt 1](https://github.com/abcdabcd987/ght/actions/runs/39183185655)
completed successfully. The signed-in browser displayed the complete marker and
identity table. Success alone was not used as evidence of summary upload.

## Two different identifiers

The user supplied the decisive raw URL. The owned live probe then established:

- REST job ID and CheckRun ID: `117840105434`.
- GraphQL `CheckRun.databaseId`: also `117840105434`.
- `CheckRun.externalId`: `181fe9c8-3cd0-5c73-865b-f3346ae49107`, not the raw route's numeric ID.
- Raw summary's internal web-job ID: `96370143753`.

Fresh **server-rendered HTML** from the run page contains this association:

```html
<job-summary id="summary-117840105434">
  <!-- other markup omitted -->
  <a href="/abcdabcd987/ght/actions/runs/39183185655/jobs/96370143753/summary_raw">
    View raw markdown
  </a>
</job-summary>
```

The job detail page separately emits an `include-fragment` for
`.../jobs/96370143753/downstream_list`. This is corroboration, not the preferred
summary discovery rule.

## Controlled retrieval results

| Request | Authentication | Observed result |
|---|---|---|
| Correct `/jobs/96370143753/summary_raw` | Existing signed-in browser | 200, `text/plain; charset=utf-8`, exact probe Markdown |
| Same path with REST ID `117840105434` substituted | Same signed-in browser | 404 |
| Correct raw URL | Browser fetch with credentials omitted | 404 |
| Correct absolute web URL through configured `gh api` | Session's authorized CLI path | 404 |
| Checks API for the same check run | Authorized CLI | 200; title, summary and text all null |

Thus one 404 is explained by the wrong identifier namespace. These original
observations did not qualify a token-only summary reader. In particular, the
configured CLI uses a Perplexity GitHub proxy credential, not a normal GitHub
token: its web-host 404 is **not a real-token test**. Never treat a 404 or null
Checks output as proof that runtime summary content is absent. The original
probe exported no cookies; the later, explicitly approved portability experiment
is described below.

## Compact discovery and exact attempts

For the latest attempt, request:

```http
GET /{owner}/{repo}/actions/runs/{run}/job_summary_partial
Accept: text/html
X-Requested-With: XMLHttpRequest
```

With a valid session, this returned a 5,695-byte fragment containing the
`job-summary` element and raw Markdown link. Without the XHR header combination
used by the successful probe, an ordinary request returned 404. The combination
is a verified recipe, not proof that each header is individually necessary.

The partial follows the latest attempt. In the rerun experiment,
`?attempt=1` still returned attempt 2. `/attempts/{n}/job_summary_partial`
returned 404. For an exact historical attempt, fetch
`/actions/runs/{run}/attempts/{n}` as an **ordinary HTML page without the XHR
headers**, then parse its `job-summary` elements. Sending the XHR headers to that
full page returned 404 in the browser probe.

| Run | Attempt | Check-run/REST job ID | Discovered web job ID |
|---|---|---|---|
| `39183185655` | 1 | `117840105434` | `96370143753` |
| `39185028326` | 1 | `117845538166` | `96375034313` |
| `39185028326` | 2 | `117852548433` | `96381346678` |

Both old and new attempt raw URLs remained readable after the rerun. Their
Markdown contained the corresponding attempt number. External-client HTML
parsing independently recovered the mappings above, rather than relying only on
previously known URLs.

## Exported-cookie experiment

With the user's explicit approval, native Comet CDP tools exported only cookies
applicable to `https://github.com/`. The first experiment used a mode-0600 tmpfs
file, removed in `finally`; the follow-up passed only `user_session` through an
anonymous stdin pipe to the HTTP client. No cookie values were printed or put
in command-line arguments, repository files or retained evidence. The temporary
cookie file's removal was verified, and the Comet automation connection was
released. The reader issued only HTTPS GETs to `github.com`, with redirects
disabled.

Client: Python `requests/2.34.2`. **36 controlled requests** across the two
experiments, not 36 product tests. Imported subsets below were tested in fresh
client sessions; the client then honored response `Set-Cookie`.

| Imported credential | `/login` | Raw summary |
|---|---|---|
| None | 200 login page | 404 |
| Full exported jar | 302 to `https://github.com/` | 200 |
| `user_session` only | 302 to `https://github.com/` | 200 |
| `__Host-user_session_same_site` only | 200 login page | 404 |
| `_gh_sess` only | 200 login page | 404 |
| `user_session` + same-site cookie | 302 | 200 |
| Session pair + `logged_in` | 302 | 200 |
| Session pair + `_device_id` | 302 | 200 |

The follow-up removed a possible confound: **`user_session` alone → raw URL as
the very first request → 200**, and independently **`user_session` alone →
discovery fragment → parsed raw link → 200**, without visiting `/login`.
Replaying the originally exported `user_session` in another fresh client also
worked after intervening requests.

- All successful raw-summary reads of the first probe returned 296 bytes, SHA-256
  `814903eaf98974054e4173243ae67447e6de20121c8a28553a0aa30c63a26715`,
  containing `ght-summary-probe-v1` and the expected identity table.
- Full-jar requests using default Requests, `curl/8.12.1` and
  `ght-summary-investigation/0.1` User-Agent strings returned the same Markdown.
  These were Requests with different headers, not three HTTP implementations.
- `_gh_sess` changed on three consecutive raw reads. The server did not replace
  `user_session` in this short experiment. This does not measure long-term
  authentication-cookie rotation or guarantee an export's useful lifetime.
- Wrong-namespace and cross-run web-job IDs still returned 404 with valid auth.
- `/login` distinguishes the tested signed-in and signed-out states, but a
  successful session probe does not establish repository access or the correct
  run/job mapping.

Sanitized evidence and reproduction scripts are retained in the Project file
repo under `evidence/039-cookie-summary/`. The result JSON stores statuses,
paths, body hashes, parsed mappings and fixture Markdown; cookie metadata is
limited to names. No response headers containing secrets are retained.

## REST search correction

The earlier checkpoint's “no token route exists” was too strong. The saved
`rest_probe.log` actually has **25 requests: 24 HTTP 404 responses and one
successful Checks-annotations control**. The inspected GraphQL `CheckRun` has
`summary` and `text`, but these are Checks output, not runtime-summary fields.
No runtime-summary REST/GraphQL route was found within that search. This neither
proves that no undocumented route exists nor qualifies genuine GitHub-token
authentication to the working web route.

## Bounded reader design

1. Freeze repository, run, attempt, head and REST/check-run job identity.
2. Use the imported, opt-in web session. Prefer the attempt-qualified run page
   for exact identity. A latest-attempt partial is an optimization only: if the
   expected check-run is missing, read the requested attempt's page before
   classifying absence. A concurrent rerun must never retarget the selection.
3. Require exactly one `job-summary` with ID `summary-<check-run-id>`.
4. Consume its actual raw Markdown href; require the same origin, repository and
   run, the plural `/jobs/` route and the expected `summary_raw` terminal component.
5. Keep the embedded numeric ID opaque (`WebJobId`); do not derive it from REST ID,
   UUID, title, job order, timestamps or arithmetic.
6. Read bounded Markdown, sanitize terminal controls and retain explicit summary
   provenance. Missing element, unavailable transport and absent content differ.
   Require a recognized, complete document/fragment and valid session before
   reporting “no published summary”; an active job may publish one later.
7. On an ambiguous 404, probe session state separately. Report reconnect-required,
   inaccessible target, discovery/layout failure and raw-fetch failure separately.
   Do not label an unqualified 404 “no summary.”

This is discovery from an emitted capability, not a documented stable API.
The reader should fail visibly if GitHub changes its markup or routes rather than
silently substitute Checks output.

### Proposed session boundary (not implemented)

An explicit hidden-prompt import can accept the one-time `user_session` value.
It must never be a CLI argument or pasted into chat. Keep it in memory by
default; any durable OS-keychain storage is a separate opt-in. Use a real cookie
jar honoring updates, expiration and deletion, restrict cookie transmission and
accepted cookie domains to `github.com` over HTTPS, and never forward cookies
through redirects. Provide explicit reconnect and forget controls.

This cookie is an account-session credential, **not a scoped read-only token**,
even if the reader performs only GETs. No automatic browser-profile extraction,
extension, local credential scraping or always-on CDP connection is proposed.
The authorized Comet export establishes the transport, not a portable
standalone export UX for every user's browser. That one-time import workflow
still needs implementation and qualification.

## Source-assisted check and limits

The observed first-party bundle
[`workflow-run-640e9272c98af6de.js`](https://github.githubassets.com/assets/workflow-run-640e9272c98af6de.js)
was statically analyzed with pinned REA 6.5.0, without executing the bundle.
Retrieved input SHA-256:
`b536f0b2b942fa21da25c08924760e7f66b0f4e0735c2b59b25d326f253353a7`.
Complete Evidence:
`ev_1161e5618c061defe476e60c49b6b086a5222af71bf177fc7085aef10d0c8afd`.
This was one selected bundle, not the complete GitHub frontend or backend.
Its `jobId` hover/navigation uses do not establish a numeric conversion.
The successful mapping above rests on observed server HTML and controlled
responses, not static inference. REA did not attach to Comet; authorized native
browser tools performed those observations.

Public corroboration of the namespace mismatch:
[historical report](https://github.com/ipdxco/job-summary-url-action/issues/17).
Current REST/GraphQL documentation inspected during this investigation exposes
no runtime-summary read route; that does not invalidate the working web route.
