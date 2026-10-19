# Consent-gated runtime job summaries

## User flow

Open CI and select a **run Summary**, then press/click **s**. The dialog explains
why the web session is needed, what local data may be accessed, the account-wide
credential risk, the exact repository/run/attempt/account, OS permissions, the
environment alternative, and the GET-only use. Read/scroll the explanation, choose
a source with Left/Right, optionally press **p** to edit the Chromium **directory
name** (`Default`, `Profile 1`, etc.), then **y** authorizes **one read**.
Enter never authorizes; Escape declines. Environment input does **not** bypass
the dialog. Each new read/retry asks again. No automatic summary polling.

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
| Environment | Supported, still asks | Supported, still asks |

Browser discovery/decryption uses pinned **rookie-cookies 0.6.0** (MIT), with
default/app-bound features disabled. Registry adapters select the named profile,
not all profiles. Comet's explicit adapter uses:

- macOS root `~/Library/Application Support/Comet`;
- Linux root `${XDG_CONFIG_HOME:-~/.config}/comet`;
- selected profile's `Network/Cookies`, otherwise `Cookies`;
- macOS Keychain service `Comet Safe Storage`, account `Comet`;
- Linux cryptographic identity `comet`, without probing Chrome's keys.

Comet identity/path support is implemented but must be qualified on the user's
actual installation. Selecting Comet on Linux does not establish that a Linux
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

- `web_summary::State`: only consent intent, exact identity, pending/error and
  Markdown results; never credentials. No persisted opt-in.
- `app/web_summary`: modal input, explicit approval, stale-target gate.
- `web_summary::Worker`: owns the captured environment value, starts a single
  one-shot child only after approval, handles cancellation/stale replies.
- `web_summary::child`: hidden piped protocol, refuses terminal stdin/stdout,
  caps input at 1 MiB, never returns imported credentials.
- `web_summary::browser`: selected browser only, native decryption or environment.
  It retains only root-path, secure, unexpired `user_session` for exact
  `github.com`/`.github.com`; conflicting values fail closed.
- `web_summary::reader`: private HTTPS GET-only client for `github.com`, redirects
  disabled, in-memory cookie jar honoring response cookie updates, no telemetry,
  no arbitrary URL method and no subprocess cookie argv.
- `ui/web_summary`: scrollable disclosure and normal Markdown display. Untrusted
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

Local Linux validation (2026-10-19 UTC): `cargo fmt --check`,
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

Real cookie-store/keychain/keyring imports have **not** been exercised against a
signed-in personal browser on either OS in this implementation pass. The earlier
HTTP investigation used a separately exported cookie, not this Rust importer.
The macOS CI job's result is separate from these local results.

### Comet macOS acceptance

1. Build this revision with `cargo build --release --locked`.
2. Run `target/release/ght OWNER/REPO` and open a completed CI run with a known
   runtime summary. Select the run Summary, then **s**.
3. Choose Comet, profile `Default` (or the directory named in `comet://version`'s
   Profile Path), scroll the disclosure, then **y**.
4. Approve the **Comet Safe Storage** Keychain request only when it was triggered
   by the ght build you intended; macOS may name its `security` helper in the
   prompt. Prefer a one-time approval rather than “Always Allow” for testing.
   A denial should produce a readable error, not switch to Chrome or another profile.
5. Check the expected Markdown and exact attempt. Try Escape before consent,
   a second read, Ctrl+g during a read, and a different GitHub profile.
6. If import fails, report the **non-secret error**, macOS/Comet version and
   profile directory. Do not send a cookie or keychain password. The manual
   environment alternative can separate importer issues from HTTP-reader issues.
