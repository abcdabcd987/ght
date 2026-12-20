import { useEffect, useEffectEvent, useState, useRef } from "react"
import { createRoot } from "react-dom/client"
import {
  GitPullRequest,
  CircleDot,
  Code2,
  CirclePlay,
  Search,
  ChevronDown,
  Settings,
  RefreshCw,
  CircleHelp,
  Terminal,
  Menu,
  FolderOpen,
  ArrowRight,
  Database,
  BookOpen,
  Monitor,
  Keyboard,
  Download,
  Upload,
  ShieldCheck,
  KeyRound,
} from "lucide-react"
import { GitHubContext, useGitHub } from "./github"
import { TokenPanel, restoreAccess, useForget, type Access, type AccessProps } from "./access"
import { type Route, type View, sample, defaults, local, message, download } from "./types"
import { config, Library, useRecord } from "./storage"
import { clearBlobs, cacheDir } from "./objects"
import { offline } from "./api"
import { Reader } from "./core"
import { address, currentPath, destination, fromPath } from "./routes"
import { Avatar, Busy, Dialog, Fault, useKey } from "./common"
import { Avatars, useClearPhotos } from "./avatars"
import { Workspace } from "./workspace"
import { useSession } from "./session"
import { Browser } from "./browse"
import { CI } from "./ci"
import "./styles.css"
const tabs = [
  ["pulls", "Pull requests", GitPullRequest],
  ["issues", "Issues", CircleDot],
  ["code", "Code", Code2],
  ["ci", "Actions", CirclePlay],
] as const
function Providers({
  github,
  cache,
  children,
}: {
  github: Access["github"]
  cache: boolean
  children: React.ReactNode
}) {
  return (
    <GitHubContext value={github}>
      <Avatars cache={cache}>{children}</Avatars>
    </GitHubContext>
  )
}
function App({ initial }: { initial: Access }) {
  const [access, setAccess] = useState(initial)
  const { github } = access
  const [lib] = useState(() => new Library())
  const { value: prefs, status: persist } = useRecord(lib.prefs)
  const [route, setRoute] = useState<Route>(sample),
    [view, open] = useState(""),
    [status, report] = useState(""),
    [toast, announce] = useState("")
  const [refresh, reload] = useState(0),
    [revision, remount] = useState(0)
  const [opening, pending] = useState(true)
  const [linkError, linkFailed] = useState("")
  const resolving = useRef<Reader | null>(null)
  const [scope, setScope] = useState(initial.github.id ? initial.saved : undefined)
  const timer = useRef(0)
  function say(text: string) {
    announce(text)
    clearTimeout(timer.current)
    timer.current = window.setTimeout(() => announce(""), 5200)
  }
  function show(next: Route, keepSettings = false) {
    resolving.current?.close()
    resolving.current = null
    pending(false)
    linkFailed("")
    if (!keepSettings || view !== "settings") open("")
    report("")
    announce("")
    setRoute(next)
    remount((n) => n + 1)
  }
  function record(next: Route, replace = false, accessId = scope) {
    // Only the non-secret access generation belongs in state. A stale signed-in
    // entry must never trigger an anonymous read after token removal.
    const state = next.origin === "github" && accessId ? { ghtAccess: accessId } : null
    const url = address(next)
    try {
      if (replace || location.href === location.origin + url) history.replaceState(state, "", url)
      else history.pushState(state, "", url)
    } catch {
      /* embedded frame */
    }
  }
  function go(next: Route) {
    record(next)
    show(next)
  }
  function select(next: Route) {
    record(next)
    setRoute(next)
  }
  function focusFiles(filesOnly: boolean) {
    const next = { ...route, filesOnly }
    record(next, true)
    setRoute(next)
  }
  function changeAccess(next: Access) {
    const nextScope = next.github.id ? (next.saved ?? crypto.randomUUID()) : undefined
    setScope(nextScope)
    setAccess(next)
    if (route.origin !== "github" && !opening) return
    if (github.id) {
      record(sample, true)
      show(sample, true)
    } else {
      record(route, true, nextScope)
      report("")
      remount((n) => n + 1)
    }
  }
  useForget({ access, changeAccess })
  const restore = useEffectEvent(async () => {
    resolving.current?.close()
    open("")
    if (history.state?.ghtAccess && history.state.ghtAccess !== scope) {
      record(sample, true)
      show(sample)
      say("This link belonged to a previous GitHub session. Reopen it with Go to.")
      return
    }
    let reader: Reader | null = null
    resolving.current = null
    try {
      const path = currentPath()
      if (!path) {
        show(sample)
        return
      }
      pending(true)
      reader = new Reader()
      resolving.current = reader
      const next = await fromPath(reader, path)
      if (resolving.current !== reader) return
      record(next, true)
      show(next)
    } catch (e) {
      if (resolving.current !== reader) return
      show(sample)
      linkFailed(message(e))
    }
  })
  useEffect(() => {
    const read = () => void restore()
    read()
    window.addEventListener("popstate", read)
    return () => {
      window.removeEventListener("popstate", read)
      resolving.current?.close()
    }
  }, [])
  function tab(view: View) {
    if (route.origin === "snapshot") {
      open("go")
      return
    }
    go({ view, origin: route.origin, repo: route.repo, ...(view === "ci" ? { pr: route.pr } : {}) })
  }
  function refreshNow() {
    if (route.view === "pr" || route.view === "issues" || route.view === "pulls") reload((n) => n + 1)
    else remount((n) => n + 1)
  }
  useEffect(() => {
    function guard(e: BeforeUnloadEvent) {
      if ([...lib.drafts.values()].some((d) => d.dirty)) {
        e.preventDefault()
        e.returnValue = true
      }
    }
    window.addEventListener("beforeunload", guard)
    return () => window.removeEventListener("beforeunload", guard)
  }, [lib])
  useKey((e) => {
    switch (e.key) {
      case "g":
        open("go")
        break
      case "?":
        open("help")
        break
      case ",":
        open("settings")
        break
      case "R":
        refreshNow()
        break
      default:
        return
    }
    e.preventDefault()
  })
  const close = () => open("")
  const actions = tabs.map(([key, label, Icon]) => (
    <button
      key={key}
      aria-current={route.view === key || (route.view === "pr" && key === "pulls")}
      onClick={() => tab(key)}
    >
      <Icon />
      {label}
    </button>
  ))
  const name = route.repo.split("/")
  return (
    <Providers github={github} cache={persist !== "Opening" && prefs.cache}>
      <div
        className="shell"
        data-theme={prefs.theme}
        style={{ "--size": prefs.size + "px", "--prose": prefs.width + "ch" } as React.CSSProperties}
      >
        <header className="appbar">
          <button className="brand" title="Open a repository" onClick={() => open("go")}>
            <Terminal />
            ght
          </button>
          <span className="rule" />
          <button className="repo" title="Open repository or URL (g)" onClick={() => open("go")}>
            <span>{name[0]}</span>
            <span>/</span>
            <strong>{name[1]}</strong>
            <ChevronDown />
          </button>
          <nav>{actions}</nav>
          <div className="push row tools">
            <button className="goto" title="Go to… (g)" onClick={() => open("go")}>
              <Search />
              <span>Go to…</span>
              <kbd>g</kbd>
            </button>
            <button className="icon compact" title="Refresh (Shift+R)" onClick={refreshNow}>
              <RefreshCw />
            </button>
            <button className="icon compact" title="Settings (,)" onClick={() => open("settings")}>
              <Settings />
            </button>
            <button className="icon compact" title="Help (?)" onClick={() => open("help")}>
              <CircleHelp />
            </button>
            <button className="icon more" title="Menu" onClick={() => open("more")}>
              <Menu />
            </button>
          </div>
        </header>
        <main key={revision}>
          {opening ? (
            <Busy text="Opening link…" />
          ) : linkError ? (
            <Fault error={linkError} />
          ) : route.view === "pr" ? (
            <Pull
              {...{ route, go, lib, say, report, refresh, focusFiles }}
              retry={refreshNow}
              settings={() => open("settings")}
            />
          ) : route.view === "ci" ? (
            <CI route={route} go={go} select={select} />
          ) : (
            <Browser
              route={route}
              go={go}
              select={select}
              settings={() => open("settings")}
              refresh={refresh}
              cache={persist !== "Opening" && prefs.cache}
              lib={lib}
            />
          )}
        </main>
        <footer>
          <button className="origin" onClick={() => open("go")}>
            {route.origin === "github" && github.login && github.avatar ? (
              <Avatar login={github.login} url={github.avatar} />
            ) : (
              <span />
            )}
            {route.origin === "demo"
              ? "Demo"
              : route.origin === "snapshot"
                ? "Snapshot"
                : github.login
                  ? "@" + github.login
                  : "Public"}
          </button>
          <div className="row hints">
            <button onClick={() => open("go")}>
              <kbd>g</kbd>Go to
            </button>
            {route.view === "pr" && (
              <>
                <span>
                  <kbd>j</kbd>
                  <kbd>k</kbd>Navigate
                </span>
                <span>
                  <kbd>PgUp</kbd>
                  <kbd>PgDn</kbd>Scroll
                </span>
              </>
            )}
            <button onClick={() => open("help")}>
              <kbd>?</kbd>Shortcuts
            </button>
          </div>
          <button
            className={
              "receipt push " +
              (["Conflict", "Unreadable", "Session only"].includes(status) ? "yellow" : "")
            }
            onClick={() => open("settings")}
          >
            <Database />
            {status || (["Ready", "Saved"].includes(persist) ? "Local storage" : persist)}
          </button>
        </footer>
        {toast && (
          <div className="toast" role="status">
            {toast}
          </div>
        )}
        {view === "more" && (
          <Dialog title="Menu" close={close}>
            <div className="menu">
              {actions}
              <button
                onClick={() => {
                  close()
                  refreshNow()
                }}
              >
                <RefreshCw />
                Refresh
              </button>
              <button onClick={() => open("settings")}>
                <Settings />
                Settings
              </button>
              <button onClick={() => open("help")}>
                <CircleHelp />
                Help and shortcuts
              </button>
            </div>
          </Dialog>
        )}
        {view === "go" && <Go {...{ route, go, close }} settings={() => open("settings")} />}
        {view === "help" && (
          <Dialog title="Getting started" close={close}>
            <p>
              Press <kbd>g</kbd> to open a GitHub PR, repository or Actions URL. Click a file to jump to its
              diff. Select text to copy, or use the + on a line to draft a comment.
            </p>
            <p>
              Review drafts stay in this browser. Use Review to export a backup or hand staged comments to
              the native app. Only a separately confirmed PR status change writes to GitHub.
            </p>
            <h3 className="row">
              <Keyboard /> Shortcuts
            </h3>
            <div className="keys">
              {[
                ["j k", "Move through lines or items"],
                ["f", "Filter files"],
                ["b", "Show or hide changed files"],
                ["Home", "Go to PR description"],
                ["s", "PR stack"],
                ["[ ]", "Resize files pane"],
                ["1 2", "Unified or split diff"],
                ["d", "Toggle diff focus"],
                ["D", "Change PR draft status…"],
                ["w", "Wrap lines"],
                ["F", "Fold or expand current file"],
                ["Enter", "Reply or edit a focused comment"],
                ["/ n N", "Find text, next or previous match"],
                ["v", "Toggle viewed"],
                ["c", "Comment on selected line"],
                ["r", "Finish your review"],
                ["Shift+R", "Refresh"],
                [",", "Settings"],
                ["Esc", "Dismiss or go back"],
              ].map(([key, text]) => (
                <div key={key}>
                  <kbd>{key}</kbd>
                  {text}
                </div>
              ))}
            </div>
          </Dialog>
        )}
        {view === "settings" && <SettingsPanel {...{ lib, close, access, changeAccess }} />}
      </div>
    </Providers>
  )
}
function Pull({
  settings,
  route,
  go,
  focusFiles,
  lib,
  say,
  report,
  refresh,
  retry,
}: {
  route: Route
  go: (r: Route) => void
  focusFiles: (value: boolean) => void
  lib: Library
  say: (s: string) => void
  report: (s: string) => void
  refresh: number
  retry: () => void
  settings: () => void
}) {
  const { value: prefs, status } = useRecord(lib.prefs)
  // Switching between a PR and its /files view is not a new data source.
  const [source] = useState(route)
  const { session, progress, failure, changeState } = useSession(
    source,
    refresh,
    status === "Opening" ? undefined : prefs.cache,
  )
  useEffect(() => {
    if (progress) report(progress)
    else if (failure) report("Refresh failed")
  }, [progress, report, failure])
  return (
    <>
      {failure && (
        <Fault error={failure + (session ? " Showing the previous comparison." : "")} retry={retry} />
      )}
      {session ? (
        <Workspace
          key={session.pr.head + ":" + session.pr.base}
          refreshing={!!progress || !!failure}
          {...{ session, route, go, lib, prefs, say, report, focusFiles, changeState, settings }}
        />
      ) : progress ? (
        <Busy text={progress} />
      ) : (
        <div className="row blank">
          <button className="bordered" onClick={() => go(sample)}>
            Open example
          </button>
        </div>
      )}
    </>
  )
}
function Go({
  route,
  go,
  close,
  settings,
}: {
  route: Route
  go: (r: Route) => void
  close: () => void
  settings: () => void
}) {
  const github = useGitHub()
  const [error, fail] = useState(""),
    [text, edit] = useState(""),
    [busy, wait] = useState(false)
  const [reader] = useState(() => new Reader())
  useEffect(() => () => reader.close(), [reader])
  async function submit(value: string) {
    wait(true)
    try {
      go(await destination(reader, value, route))
    } catch (e) {
      fail(message(e))
      wait(false)
    }
  }
  return (
    <Dialog title="Go to" close={close}>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault()
          void submit(text.trim())
        }}
      >
        <input
          data-focus
          aria-label="Repository or URL"
          value={text}
          onChange={(e) => edit(e.target.value)}
          placeholder="owner/repo, #123, or GitHub URL"
        />
        <button className="primary" disabled={!text.trim() || busy}>
          Open
          <ArrowRight />
        </button>
      </form>
      {error && <Fault error={error} />}
      <button className="listOption" onClick={settings}>
        <KeyRound />
        {github.login ? "Manage GitHub token" : "Add GitHub token"}
        <span className="push muted">{github.login ? "@" + github.login : "Private access"}</span>
      </button>
      <button className="listOption" onClick={() => go(sample)}>
        <Terminal />
        orbit-labs/relay #128 <span className="push muted">Offline demo</span>
      </button>
      <button className="listOption" onClick={() => submit("rust-lang/rust")}>
        <BookOpen />
        rust-lang/rust<span className="push muted">Public PRs</span>
      </button>
      {local ? (
        <>
          <label className="bordered filePick">
            <FolderOpen />
            Open local snapshot
            <input
              type="file"
              accept=".json"
              onChange={(e) => {
                const f = e.target.files?.[0]
                if (f)
                  offline(f, reader)
                    .then(go)
                    .catch(() => fail("Invalid or oversized ght snapshot."))
              }}
            />
          </label>
          <code className="hint">ght OWNER/REPO --pr 123 --web-snapshot pr.json</code>
        </>
      ) : null}
    </Dialog>
  )
}
function SettingsPanel({ lib, close, ...auth }: { lib: Library; close: () => void } & AccessProps) {
  const clearPhotos = useClearPhotos()
  const { value: p, status } = useRecord(lib.prefs)
  const change = lib.prefs.edit
  const [storage, show] = useState("Checking storage…"),
    [notice, set] = useState("")
  async function probe() {
    try {
      const s = await navigator.storage.estimate()
      await cacheDir()
      show(
        "Browser storage · " +
          ((s.usage ?? 0) / 1048576).toFixed(1) +
          " MiB used · " +
          ((await navigator.storage.persisted()) ? "persistent" : "best effort"),
      )
    } catch {
      show("File cache unavailable in this browser context.")
    }
  }
  useEffect(() => {
    void probe()
  }, [])
  return (
    <Dialog title="Settings" close={close}>
      <TokenPanel {...auth} />
      <div className="row muted">
        <Monitor />
        Appearance<span className="push">{status}</span>
      </div>
      <div className="options">
        <label>
          Theme
          <select value={p.theme} onChange={(e) => change({ theme: e.target.value as "light" | "dark" })}>
            <option value="dark">Graphite</option>
            <option value="light">Paper</option>
          </select>
        </label>
        <label>
          Code size · {p.size}px
          <input
            type="range"
            min={12}
            max={20}
            value={p.size}
            onChange={(e) => change({ size: +e.target.value })}
          />
        </label>
        <label>
          Reading width · {p.width}ch
          <input
            type="range"
            min={45}
            max={140}
            value={p.width}
            onChange={(e) => change({ width: +e.target.value })}
          />
        </label>
        <label>
          Wrap diff lines
          <input type="checkbox" checked={p.wrap} onChange={() => change({ wrap: !p.wrap })} />
        </label>
        <label>
          Cache lists, public files and avatars
          <input type="checkbox" checked={p.cache} onChange={() => change({ cache: !p.cache })} />
        </label>
      </div>
      <div className="row wrap">
        <button className="bordered" onClick={() => change(defaults)}>
          Reset settings
        </button>
        <button onClick={() => download("ght-settings.json", p)}>
          <Download />
          Export
        </button>
        <label className="filePick">
          <Upload />
          Import
          <input
            type="file"
            accept=".json"
            onChange={async (e) => {
              try {
                const f = e.target.files![0]
                if (f.size > 16384) throw Error()
                change(config.parse(JSON.parse(await f.text())))
                set("Settings imported.")
              } catch {
                set("Invalid settings. No changes made.")
              }
            }}
          />
        </label>
      </div>
      <div className="row muted">
        <Database />
        {storage}
      </div>
      <p className="muted">
        Filters, including repository names and search text, are saved locally like drafts. Signed-in lists
        are encrypted with a saved connection or kept in memory for a tab-only connection. Clearing site
        data removes drafts. Export them before leaving if saving fails.
      </p>
      <div className="row wrap">
        <button
          className="bordered"
          onClick={async () => {
            try {
              set(
                (await navigator.storage.persist())
                  ? "Persistent storage granted."
                  : "Persistence not granted.",
              )
              await probe()
            } catch {
              set("Persistence unavailable.")
            }
          }}
        >
          <ShieldCheck />
          Request persistence
        </button>
        <button
          onClick={() =>
            Promise.all([clearBlobs(), clearPhotos(), auth.access.github.inboxes.clear()])
              .then(() => {
                set("Downloads cleared. Filters and drafts kept.")
                void probe()
              })
              .catch(() => set("Cache unavailable."))
          }
        >
          Clear downloads
        </button>
      </div>
      {notice && <div role="status">{notice}</div>}
    </Dialog>
  )
}
const root = createRoot(document.getElementById("root")!)
void restoreAccess().then((initial) => root.render(<App initial={initial} />))
