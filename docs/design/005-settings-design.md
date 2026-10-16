# Settings and first-run design

> Imported from Project Files `design/architecture.md`, lines 385–435 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Settings and first-run design

### One schema and two editing surfaces

Define a typed `Config` plus explicit field metadata for labels, help, validation, defaults, visibility, and change effects. Use that model for file parsing, Settings, onboarding, and effective-value reporting; do not introduce reflection, a plugin registry, or separate UI-only preferences.

Proposed precedence is built-in defaults, persisted user overrides, then explicit launch/session overrides. Avoid repository-supplied executable configuration and automatic parent-directory config discovery in a tool that reads untrusted repositories.

- **Native representation:** `config.toml` stores intentional overrides. Keep a stable bootstrap config path; support an explicit `--config` location and a command to print effective paths/configuration.
- **Browser representation:** Store the same editable TOML text and version in IndexedDB. Settings and imports update that document; downloads export it. OPFS and IDB remain implementation details to the user.
- **Environment-specific values:** Separate portable appearance/interaction settings from native paths and browser storage policy. Show inactive settings on import rather than silently applying a native path to a browser.
- **Minimal defaults:** An absent or empty file is valid. Do not generate every default, and do not put setup-completion markers, credentials, or draft text in the configuration.
- **Change safety:** Parse into typed values before applying. Show file location and useful error spans; preserve the last valid effective configuration and do not overwrite an invalid file automatically.
- **UI writes:** Patch only changed fields using a format-preserving editor; recheck file/document version before saving. Surface conflicts and merge only disjoint changes, not last-writer-wins.
- **Durable native update:** Write a temporary file, flush as appropriate, atomically replace on the same filesystem, and retain recoverable prior content according to policy. A cross-filesystem data move is a different operation.
- **Live preview:** Appearance can preview immediately and revert on cancel. Storage migration, budgets causing eviction, and restart-required changes need explicit effect labels.
- **Reset behavior:** Remove an override to return to default; do not write a giant default snapshot or reset unrelated keys.

Illustrative override file, not a finalized schema:

```toml
[storage.native]
root = "/chosen/location/ght"

[appearance]
prose_width = 100
```

Accepting all defaults can leave the file empty. The example's prose width is illustrative, not an approved default.

### First-run flow

| Screen | Native | Browser |
|---|---|---|
| Account | Select/verify available identity or continue to public browsing | Sign in through the approved route or continue to public browsing |
| Storage | Show resolved settings/state/cache/repository paths; choose recommended or custom ght root | Show “Stored in this browser,” estimated usage/budget and persistence outcome; explain site-data clearing |
| Optional advanced storage | Separate roots, budgets, and background-preparation controls; choosing paths alone starts no repository job | Background preparation/persistence policy; external directory only when available and explicitly requested |
| Start | Open a repository/PR, serve content immediately, and start permitted background preparation; show a skippable guide | Same semantic workflow and guide with browser-appropriate keys and qualified preparation capabilities |

Setup writes only chosen overrides after validation. Record guide completion separately from settings, let users reopen the guide, and explain that opening a repository normally starts background preparation within the configured policy; exceeding that policy or downloading unrelated repositories is not implied by completing setup.

### Changing storage roots

Distinguish moving durable state, rebuilding disposable cache, and relocating managed Git data. Show a plan and required free-space estimate before an operation that could affect existing files.

- **Quiesce:** Stop new writes, flush acknowledged drafts, and hold appropriate ownership/leases.
- **Stage:** Copy durable state to a new destination, validate it, and retain the old copy until successful activation.
- **Commit:** Update the bootstrap configuration only after the new location is ready. On failure, keep the old location active.
- **Git/worktree handling:** Recreate or relocate managed resources through the qualified Git lifecycle rather than blindly renaming administrative paths.
- **Cleanup:** Offer old disposable-data removal separately. Never automatically remove an ambiguous or user-owned directory.
