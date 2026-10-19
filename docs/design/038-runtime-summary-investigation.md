# Runtime job summary discovery

Status: observed retrieval mechanism, October 18, 2026. Not yet a `ght` reader.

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

Thus one 404 is explained by the wrong identifier namespace. A separate
authentication/transport boundary remains: these observations do not qualify a
token-only summary reader. Never treat a 404 or null Checks output as proof that
runtime summary content is absent. No cookies, tokens or signed URLs were exported.

## Bounded reader design

1. Freeze repository, run, attempt, head and REST/check-run job identity.
2. Read the attempt-qualified run page through a qualified authorized transport.
3. Require exactly one `job-summary` with ID `summary-<check-run-id>`.
4. Consume its actual raw Markdown href; require the same origin, repository and
   run, the plural `/jobs/` route and the expected `summary_raw` terminal component.
5. Keep the embedded numeric ID opaque (`WebJobId`); do not derive it from REST ID,
   UUID, title, job order, timestamps or arithmetic.
6. Read bounded Markdown, sanitize terminal controls and retain explicit summary
   provenance. Missing element, unavailable transport and absent content differ.

This is discovery from an emitted capability, not a documented stable API.
Do not automatically extract browser credentials or add cookie storage to `ght`.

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
