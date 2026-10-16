# Settings and first-run setup

> Imported from Project Files `spec/requirements.md`, lines 159–182 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

### Settings and configuration files

- **Both interfaces:** Support human-editable configuration files and an in-app settings UI. Users must not need to understand file syntax for ordinary configuration.
- **One effective configuration:** The UI and file represent the same settings, not two competing sets of preferences.
- **Useful controls:** Expose appearance, readable width, layout, interaction preferences, storage locations where available, background-preparation policy and pause controls, storage budgets, and retention/cleanup controls.
- **Discoverability:** Make Settings accessible from the permanent menu, searchable, and operable by keyboard or mouse.
- **Understandable values:** Show current value, default, explanation, and whether a change applies immediately or requires restart.
- **Minimal configuration:** Work with defaults and keep the user's configuration focused on intentional overrides, not a generated catalogue of every default.
- **Reset:** Reset individual settings without disturbing unrelated settings or drafts.
- **Validation and conflicts:** Explain invalid values and conflicting edits without silently overwriting the user's file or dropping to an unrelated default.
- **Portable exchange:** Let browser users import/export a configuration file. Clearly identify settings that apply only to one environment, such as native storage paths.
- **Safe storage changes:** Explain whether a path change moves existing data or only changes future storage. Do not silently delete old data or report a failed move as complete.
- **Separate cleanup:** Clearly distinguish clearing disposable downloads, resetting settings, signing out, and deleting drafts; no combined surprise deletion.

### Minimal first-run setup

- **Recommended path:** Offer a short setup with recommended defaults, not an exhaustive questionnaire.
- **Account context:** Explain the selected account and requested access, with a path to public-repository browsing where available.
- **Native storage choice:** Show where settings, drafts, cache, and managed repository data will live. Let the user keep recommended locations or choose a ght data location, with advanced separation available later.
- **Browser storage choice:** Explain that storage is browser-managed, show persistence availability and the storage budget, and offer a user-selected folder only where that feature is supported. Never imply that a browser-managed location is a freely selectable disk path.
- **No setup wait:** Setup must not require repository preparation to finish. Opening the first repository may start its normal background preparation while reading begins; unrelated repositories are not downloaded just because setup was completed.
- **Short guide:** Introduce menu access, search, opening a repository/PR, source copying, draft saving, and Settings; allow skipping and reopening the guide.
- **Revisit safely:** Changing setup later must not reset the user's reading progress or drafts.
