import { useEffect, useState, useRef } from "react"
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
} from "lucide-react"
import { type Route, type View, sample, defaults, local, message, download } from "./types"
import { config, Library, useRecord } from "./storage"
import { clearBlobs, cacheDir } from "./objects"
import { offline } from "./api"
import { Reader } from "./core"
import { Busy, Dialog, Fault, useKey } from "./common"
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
function App() {
  const [lib] = useState(() => new Library())
  const { value: prefs, status: persist } = useRecord(lib.prefs)
  const [route, setRoute] = useState<Route>(sample),
    [view, open] = useState(""),
    [status, report] = useState(""),
    [toast, announce] = useState("")
  const [refresh, reload] = useState(0),
    [revision, remount] = useState(0)
  const timer = useRef(0)
  function say(text: string) {
    announce(text)
    clearTimeout(timer.current)
    timer.current = window.setTimeout(() => announce(""), 5200)
  }
  function show(next: Route) {
    open("")
    report("")
    announce("")
    setRoute(next)
    remount((n) => n + 1)
  }
  function go(next: Route) {
    // History is optional in sandboxed previews. Private content never enters
    // browser history, session restoration or address-bar state.
    try {
      history.pushState({ ght: next.origin === "snapshot" ? sample : next }, "")
    } catch {
      /* embedded frame */
    }
    show(next)
  }
  useEffect(() => {
    function restore() {
      show(history.state?.ght ?? sample)
    }
    if (history.state?.ght) restore()
    window.addEventListener("popstate", restore)
    return () => window.removeEventListener("popstate", restore)
  }, [])
  function tab(view: View) {
    if (route.origin === "snapshot") {
      open("go")
      return
    }
    go({ view, origin: route.origin, repo: route.repo, ...(view === "ci" ? { pr: route.pr } : {}) })
  }
  function refreshNow() {
    if (route.view === "pr") reload((n) => n + 1)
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
        {route.view === "pr" ? (
          <Pull {...{ route, go, lib, say, report, refresh }} retry={refreshNow} />
        ) : route.view === "ci" ? (
          <CI route={route} go={go} />
        ) : (
          <Browser route={route} go={go} cache={prefs.cache} />
        )}
      </main>
      <footer>
        <button className="origin" onClick={() => open("go")}>
          <span />
          {route.origin === "demo" ? "Demo" : route.origin === "snapshot" ? "Snapshot" : "Public"}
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
                <kbd>/</kbd>Search
              </span>
              <span>
                <kbd>d</kbd>Focus diff
              </span>
              <span>
                <kbd>r</kbd>Review
              </span>
            </>
          )}
          <button onClick={() => open("help")}>
            <kbd>?</kbd>Shortcuts
          </button>
        </div>
        <button
          className={
            "receipt push " + (["Conflict", "Unreadable", "Session only"].includes(status) ? "yellow" : "")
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
      {view === "go" && <Go {...{ route, go, close }} />}
      {view === "help" && (
        <Dialog title="Getting started" close={close}>
          <p>
            Press <kbd>g</kbd> to open a public GitHub PR, repository or Actions URL. Click a file to jump
            to its diff. Select text to copy, or use the + on a line to draft a comment.
          </p>
          <p>
            Review drafts stay in this browser. Use Review to export a backup or hand staged comments to the
            native app. The browser never publishes.
          </p>
          <h3 className="row">
            <Keyboard /> Shortcuts
          </h3>
          <div className="keys">
            {[
              ["j k", "Move through lines or items"],
              ["f", "Filter files"],
              ["b", "Show or hide changed files"],
              ["[ ]", "Resize files pane"],
              ["1 2", "Unified or split diff"],
              ["d", "Toggle diff focus"],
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
      {view === "settings" && <SettingsPanel lib={lib} close={close} />}
    </div>
  )
}
function Pull({
  route,
  go,
  lib,
  say,
  report,
  refresh,
  retry,
}: {
  route: Route
  go: (r: Route) => void
  lib: Library
  say: (s: string) => void
  report: (s: string) => void
  refresh: number
  retry: () => void
}) {
  const { value: prefs, status } = useRecord(lib.prefs)
  const { session, progress, failure } = useSession(
    route,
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
          {...{ session, route, go, lib, prefs, say, report }}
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
function Go({ route, go, close }: { route: Route; go: (r: Route) => void; close: () => void }) {
  const [error, fail] = useState(""),
    [text, edit] = useState(""),
    [busy, wait] = useState(false)
  const [reader] = useState(() => new Reader())
  useEffect(() => () => reader.close(), [reader])
  async function submit(value: string) {
    wait(true)
    try {
      const short = value.match(/^#?(\d+)$/)
      if (short && route.origin === "snapshot") throw Error("Enter a public repository or full URL.")
      if (short) value = "https://github.com/" + route.repo + "/pull/" + short[1]
      const simple = value.match(/^([\w.-]+\/[\w.-]+)#(\d+)$/)
      if (simple) value = "https://github.com/" + simple[1] + "/pull/" + simple[2]
      const issue = value.match(
        /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/issues\/([1-9]\d*)\/?(?:#.*)?$/,
      )
      const dest = await reader.call("target", issue ? issue[1] : value)
      if (issue && !Number.isSafeInteger(+issue[2])) throw Error("Invalid issue number")
      go({
        ...dest,
        origin: short && route.origin === "demo" ? "demo" : "public",
        view: issue ? "issues" : dest.pr ? "pr" : dest.run ? "ci" : "pulls",
        issue: issue ? +issue[2] : undefined,
      })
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
      <p className="muted">
        Public GitHub repositories, pull requests, issues and Actions runs. No sign-in or access token.
      </p>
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
      ) : (
        <small>
          Private review: open a snapshot in your own localhost build. Do not upload private code here.
        </small>
      )}
    </Dialog>
  )
}
function SettingsPanel({ lib, close }: { lib: Library; close: () => void }) {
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
          Cache public code and PR · 40 MiB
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
        Drafts and viewed files use IndexedDB, separate from public downloads. If saving is unavailable or
        conflicts with another tab, export your draft before leaving. Clearing site data removes local
        drafts.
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
            clearBlobs()
              .then(() => {
                set("Public downloads cleared. Drafts kept.")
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
createRoot(document.getElementById("root")!).render(<App />)
