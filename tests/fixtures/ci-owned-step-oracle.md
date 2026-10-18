# Owned GitHub Actions step reconstruction oracle

`ci-owned-step-oracle.zip` contains the combined `0_rust.txt` job member as
`whole.txt`, and eleven independently fetched, authenticated GitHub web step
outputs with their displayed metadata as `steps.json`.

- Repository: abcdabcd987/ght
- Run: 39100012199, attempt 1, job/check: 117594181688
- Head: 6955dcd04a4125349dba1031f424a983dd9e3924
- Captured read-only on 2026-10-18; no browser cookies, signed URLs, or credentials.
- Source: https://github.com/abcdabcd987/ght/actions/runs/39100012199/job/117594181688
- Step routes were emitted by that authenticated page:
  `/abcdabcd987/ght/commit/{head}/checks/{job}/logs/{actualStepNumber}`.

All 1,425 text lines agree in step order after removing validated timestamp
prefixes; the two sources' timestamps differ slightly. Preserve that distinction:
this is a content oracle, not timestamp-inclusive identity. The scanner receives
only the combined content and metadata, never these independently observed ranges:

| Step | Whole-job lines |
|---|---|
| 1 | 1–33 |
| 2 | 34–106 |
| 3 | 107–296 |
| 4 | 297–304 |
| 5 | 305–686 |
| 6 | 687–1198 |
| 7 | 1199–1390 |
| 8 | 1391–1402 |
| 9 | 1403–1410 |
| 18 | 1411–1424 |
| 19 | 1425 |

These are output records from this project's own workflow, including runner,
compiler and test messages. They are test data, not bundled runtime dependencies.
