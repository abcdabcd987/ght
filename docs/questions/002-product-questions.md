# Open product decisions

> Imported from Project Files `spec/requirements.md`, lines 263–274 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Open product decisions

- **Support matrix, blocking release qualification:** Which current OS, terminal, browser, SSH, and multiplexer combinations are required?
- **Web trust model, blocking authenticated web release:** Is a ght-operated service acceptable for private-repository access, or must the browser deployment be self-hosted/client-only?
- **Performance, blocking scale claims:** Which reference machines, networks, fixtures, and response-time/resource limits define acceptance?
- **Draft policy, blocking durability wording:** Is device-local saving plus export sufficient, or is cross-device backup/synchronization required?
- **CI scope, blocking live-log completion:** Which provider must support running-job logs first?
- **Reading and editing, non-blocking initial prototypes:** Default prose width/alignment, editor height, code-width policy, menu/reply shortcuts, and default layouts.
- **Review details, blocking publication completion:** Thread-reply send/stage behavior, request-changes wording, older-revision submission, and ambiguous-send recovery.
- **Navigation details, non-blocking initial prototypes:** Timeline ordering/filtering, draft entries, long timelines, hidden destinations in diff focus, and resume fallback.
- **Progress and issue scope, milestone decisions:** Remote reviewed-mark synchronization, rename-only reset behavior, and issue actions beyond list/preview.
- **Release sequence, implementation kickoff:** Deliver independent slices without quietly dropping the terminal, browser, large-repository, settings, or onboarding requirements.
