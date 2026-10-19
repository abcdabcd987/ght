# Consent-gated runtime job summaries

## User flow

Open CI and select a **run Summary**, then press/click **s**. The dialog explains
why the web session is needed, what local data may be accessed, the account-wide
credential risk, the exact repository/run/attempt/account, OS permissions, the
environment alternative, and the GET-only use. The disclosure fits on one page,
with bold/background section labels. All detected browser sources are visible;
Left/Right or a click selects a highlighted source. Optionally press **p** to edit
the Chromium **directory name** (`Default`, `Profile 1`, etc.). **y** authorizes
on-demand summary reads for **this ght session**; **Y** also authorizes prefetch
as runs are visited, including while reading job logs.
Enter never authorizes; Escape declines. Environment input does **not** bypass
the initial dialog. Subsequent **s** reads/retries reuse permission for the same
repository/account/source/profile, across selected runs and attempts. No automatic
summary polling. **S** opens cookie-access settings; **x** there revokes permission
and cancels any active read. A different source/profile/account needs approval.
Permission is memory-only and disappears when ght exits.

Prefetch is opt-in, not an implicit consequence of session permission.
It reads once per visited run/attempt/head/account, up to 64 distinct visits per
grant, with eight in-memory content snapshots. Failed/cancelled visits stay
suppressed even after content eviction; `s` explicitly retries. `S` then `y`
downgrades to on-demand; `S` then `Y` renews the prefetch budget. No other-run
crawl, timer, live-log permission or persisted credential is introduced.
See [prefetch design and acceptance](040-summary-prefetch.md).

This session-scoped policy supersedes the original per-read approval requirement,
at the user's explicit request. It remembers permission, **not imported cookies**:
each read still has an isolated reader, and OS Keychain/keyring prompts remain
under the operating system's control. Very small terminals or unusually long
identities require resizing; hidden disclosure cannot be approved by scrolling
past it. No scroll-to-end ritual is needed.

The existing summary page renders a bounded Markdown snapshot below Checks
output. This is the job-level `GITHUB_STEP_SUMMARY` source, not Checks output and
not independently attributed step summaries. **Ctrl+g** cancels the approved
read; navigating to another run/attempt/PR also cancels it. Old target responses
cannot update the new view. Successful content remains readable if a retry fails.

## Browser/platform scope

| Source | macOS | Linux |
| --- | --- | --- |
| Chrome, Chromium, Brave, Edge, Vivaldi, Opera | Native store + Keychain | Native store + Secret Service/KWallet |
| Comet | Explicit Comet adapter, Keychain | Explicit `.config/comet` adapter, keyring; only if such an installation exists |
| Arc | Native store + Keychain | Not offered |
| Safari | Default-profile binarycookies only | Not offered; Safari has no Linux implementation |
| Environment | Supported, initial approval | Supported, initial approval |

On macOS the selector checks installed application bundles in `/Applications`,
`/System/Applications`, and `~/Applications`, including supported channel names
and symlinked bundles. It stats the bundle's `Contents/Info.plist` and
`Contents/MacOS`; it does not read their contents. Browser-data directories alone
are insufficient: they may remain after uninstall, and must not advertise an
absent app. Renamed apps or installations outside these folders may need the
environment fallback.

On Linux inventory still checks browser-data roots using the pinned library's
embedded definitions, including supported channels/Snap/Flatpak roots and its
nonempty XDG/Chrome config overrides. The environment alternative is always
offered. Both inventories use filesystem metadata only: no profile enumeration,
cookie database reads, or key access. Detection is not proof of a usable login.

Approved profile discovery/decryption uses pinned **rookie-cookies 0.6.0** (MIT), with
default/app-bound features disabled. Registry adapters select the named profile,
not all profiles. Comet's explicit adapter uses:

- macOS root `~/Library/Application Support/Comet`;
- Linux root `${XDG_CONFIG_HOME:-~/.config}/comet`;
- selected profile's `Network/Cookies`, otherwise `Cookies`;
- macOS Keychain service `Comet Safe Storage`, account `Comet`;
- Linux cryptographic identity `comet`, without probing Chrome's keys.

The user confirmed that native Comet summary reading works on their macOS
installation after revision `a5ba202` (2026-10-18 Pacific). This is a user-reported
live result; exact macOS/Comet versions were not supplied, and it does not qualify
other installations. Selecting Comet on Linux does not establish that a Linux
Comet release exists. Custom/nonstandard installations can use the environment
fallback; this increment has no arbitrary cookie-file picker.

Safari uses the first accessible default file at
`~/Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies`,
otherwise `~/Library/Cookies/Cookies.binarycookies`. This avoids reading
`SafariTabs.db` to enumerate profiles. Named Safari profiles use the manual
environment path in this increment. Full Disk Access may be required by macOS:
ght does not grant/change it or silently switch sources.

## Manual environment alternative

1. Sign in to **github.com** in the same account used by `gh`.
2. Chrome/Comet: DevTools → **Application → Cookies → https://github.com**.
   Safari: enable developer features, open **Web Inspector → Storage → Cookies**.
3. Select exactly **user_session**, copy its **raw value** with URL-decoding off.
   It is HttpOnly, so `document.cookie` is not a reliable extraction method.
4. Supply only that value to `GHT_GITHUB_USER_SESSION` for this launch.
   Do not put the literal secret in command history, config, `.env`, logs, or chat.

macOS, after copying and with shell tracing disabled:

```sh
GHT_GITHUB_USER_SESSION="$(pbpaste)" ght OWNER/REPO
```

Bash on Linux (or macOS), using a hidden prompt rather than a literal command:

```bash
set +x
IFS= read -r -s -p 'GitHub user_session: ' GHT_GITHUB_USER_SESSION
printf '\n'
export GHT_GITHUB_USER_SESSION
ght OWNER/REPO
unset GHT_GITHUB_USER_SESSION
```

Clear the clipboard after use. Clipboard managers may retain earlier contents.
Environment variables are still process credentials, not secure credential
storage. ght removes this variable at single-threaded native startup, before
launching any workers or children, and keeps its value in a private in-memory
owner until exit. A confirmed environment read passes it over a private stdin
pipe to the reader. The shared command boundary also strips it defensively.

## Component and security boundaries

- `web_summary::State`: session grant, consent intent, exact identity, pending/error
  and Markdown results; never credentials. No persisted opt-in.
- `web_summary::detection`: metadata-only inventory and shared Comet root resolution.
- `app/web_summary`: modal input, explicit approval, stale-target gate.
- `web_summary::Worker`: owns the captured environment value, starts a single
  one-shot child only under a matching session grant, handles cancellation/stale
  replies. It rechecks repository/account/source/profile before every launch.
- `web_summary::child`: hidden piped protocol, refuses terminal stdin/stdout,
  caps input at 1 MiB, never returns imported credentials.
- `web_summary::browser`: selected browser only, native decryption or environment.
  It retains only root-path, secure, unexpired `user_session` for exact
  `github.com`/`.github.com`; conflicting values fail closed.
- `web_summary::reader`: private HTTPS GET-only client for `github.com`, redirects
  disabled, in-memory cookie jar honoring response cookie updates, no telemetry,
  no arbitrary URL method and no subprocess cookie argv.
- `ui/web_summary`: one-page disclosure and normal Markdown display. Untrusted
  Markdown never becomes an executable command or an authored mouse shortcut.

Native browser extraction can inspect profile metadata and read/copy a whole
cookie database, although output is filtered. The dialog discloses this. Every
read gets a parent-owned **0700 temporary root**; the child inherits it through
TMPDIR/TMP/TEMP. Normal completion, cancellation, and the 90-second overall
deadline reap the entire child process group before removing the root, including
snapshots. A parent/system crash can leave private temporary files behind; this
is explicitly disclosed. The environment value is not written to these files.
The cookie jar and imported credentials are dropped after the read. This is not
a claim that every allocator/library buffer is cryptographically erased.

The login preflight recognizes the observed signed-in `/login` redirect without
following it. The exact `/actions/runs/{run}/attempts/{n}` page must identify the
same account as `gh`. HTML parsing maps `job-summary#summary-{check_run_id}` to
its emitted raw-summary URL; check IDs must belong to the API-confirmed job list.
Raw links must match the same HTTPS origin, repository and run, numeric opaque
web-job ID, and `/summary_raw` suffix, with no userinfo/query/fragment. No ID
arithmetic or name/order matching. Unrecognized layout/authentication/links are
errors, not proof of an absent summary.

Bounds: 4 MiB discovery page; 1 MiB per raw Markdown body; 4 MiB total Markdown;
32 summaries; 20-second HTTP request timeout; 90-second overall child deadline.
Overflow fails explicitly rather than claiming complete content. The reader is
currently **github.com-only**, not GitHub Enterprise.

## Qualification

Independent source reviews cover safety and UX, followed by fixture/component,
real binary-pipe, renderer, PTY and build checks. This implementation does not
turn the previous account-specific HTTP investigation into universal browser or
long-term cookie-lifetime qualification.

macOS CI compiles the native backend and runs the synthetic summary/worker
tests; it does not read real browser stores or query a real Keychain.

Initial implementation baseline `a829132` (before the session-policy/UI revision):
local Linux validation (2026-10-19 UTC) passed `cargo fmt --check`,
`cargo clippy --locked --all-targets -- -D warnings`,
`cargo test --locked --all-targets` (**369 passed, 2 ignored, zero failures**),
`cargo build --release --locked`, and all four `tests/pty_smoke.py` groups passed.
The release build took 2m31s after the dependency changes; this is a build
observation, not an application-performance benchmark.

Independent offline PTY review exercised 55×12, 86×29 and 160×48, including
synthetic supplied environment input, non-approving Enter, explicit/repeated
consent, mouse profile editing, demo effect blocking and terminal restoration.
Renderer tests also preserve a visible sentinel when a refreshed snapshot
inserts content above it. Native dark/light consent screenshots were inspected
for wrapping, overflow, reachability and contrast.

The agent's tests have **not** exercised a signed-in personal browser store or
OS keys. The user subsequently confirmed a successful native Comet/macOS read
as noted above; other browsers and Linux imports remain unqualified. The earlier
HTTP investigation used a separately exported cookie, not this Rust importer.
The initial implementation's [hosted Linux and macOS checks](https://github.com/abcdabcd987/ght/actions/runs/39202278442)
also passed.

### Session-permission and compact-consent revision

Local Linux validation (2026-10-19 UTC) passed formatting, strict all-target
Clippy, all-target tests (**377 passed, 2 ignored, zero failures**), the locked
release build, and all four release-binary PTY smoke groups. The summary-specific
suite has 17 tests, including metadata-only detection with synthetic filesystem
roots, config-root equivalence, scoped grants, rejection before effects, styled
mouse shortcuts, and all ten possible source choices fitting at **80×24**.

Independent offline PTY review additionally verified:

- 80×24: all seven Linux browser sources plus Environment, one-page disclosure,
  styled labels, arrows/mouse, distinct selection/hover, session reuse,
  revocation and fresh approval after restart;
- 86×29: only synthetic Chrome/Comet detected, and the missing-environment error
  leaves the explanation and source selector reachable;
- 55×12 → 80×24: hidden disclosure cannot be approved, resizing restores approval;
- 160×48: the summary body's `s` keycap has bold/background styling and opens the
  same dialog by mouse.

Every tested normal exit restored terminal settings. These checks used empty
browser-directory fixtures and synthetic environment input, never personal
cookies or OS keys. Native dark/light screenshots were visually inspected.
The byte-stream smoke's revoke assertion explicitly repaints before matching
the full status; unchanged terminal cells are not required to be re-emitted.
Hosted results for this revision are recorded separately in the evidence bundle;
the earlier green workflow is not evidence for these newer changes.
The revision's own [hosted workflow](https://github.com/abcdabcd987/ght/actions/runs/39205135137)
subsequently completed successfully.

### Installed-macOS-app detection correction

The user reported Edge, Vivaldi and Arc in the selector despite not having those
apps. The previous directory-presence predicate could accept retained or
placeholder data; the user's exact data directories were not inspected. macOS
now uses public app-bundle metadata rather than private data-root presence.
Linux detection and consent/import boundaries are unchanged.

A hermetic fixture retains data for absent browsers, rejects an empty `.app`,
detects installed Chrome Beta/Comet/Safari across the three application-folder
classes, removes Arc while retaining its data, and verifies the actual 80×24
consent renderer excludes Edge/Vivaldi/Arc. Local formatting, strict Clippy,
all-target tests (**378 passed, 2 ignored, zero failures**), locked release build
and all four PTY groups passed. Independent source review found no material
issue. This is a standard-location/name installation heuristic, not bundle
identity/signature verification or universal discovery of renamed applications.

### Comet macOS acceptance

1. Build this revision with `cargo build --release --locked`.
2. Run `target/release/ght OWNER/REPO` and open a completed CI run with a known
   runtime summary. Select the run Summary, then **s**.
3. Choose Comet, profile `Default` (or the directory named in `comet://version`'s
   Profile Path), read the one-page disclosure, then **y**.
4. Approve the **Comet Safe Storage** Keychain request only when it was triggered
   by the ght build you intended; macOS may name its `security` helper in the
   prompt. Prefer a one-time approval rather than “Always Allow” for testing.
   A denial should produce a readable error, not switch to Chrome or another profile.
5. Check the expected Markdown and exact attempt. Try Escape before consent,
   a second read (no new ght popup), Ctrl+g during a read, **S** then **x** to
   revoke, and **S** to choose a different GitHub profile (new approval).
6. If import fails, report the **non-secret error**, macOS/Comet version and
   profile directory. Do not send a cookie or keychain password. The manual
   environment alternative can separate importer issues from HTTP-reader issues.
