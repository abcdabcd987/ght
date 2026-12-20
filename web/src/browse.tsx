import { useState, useEffect, useRef } from "react"
import {
  Folder,
  ArrowUp,
  ArrowRight,
  ChevronRight,
  FileText,
  GitPullRequest,
  CircleDot,
  X,
} from "lucide-react"
import { z } from "zod"
import { age, Avatar, Busy, Fault, MarkdownText, State, useKey } from "./common"
import { type Library, useRecord } from "./storage"
import { fetchResults, forViewer, initial, matches, results, type Results, type Filter } from "./filters"
import { FilterMenu, facets, type Suggestion } from "./filter-menu"
import { AccessDenied, useGitHub } from "./github"
import { demoPulls, demoIssues, demoPR } from "./demo"
import { message, type Route, type Item } from "./types"
import { blob, pathOf } from "./objects"
type Props = {
  route: Route
  refresh: number
  settings: () => void
  go: (r: Route) => void
  select: (r: Route) => void
  cache: boolean
  lib: Library
}
export function Browser(props: Props) {
  if (props.route.view === "code") return <Code {...props} />
  return <Inbox {...props} />
}

function Inbox({ route, go, select, lib, cache, refresh, settings }: Props) {
  const github = useGitHub()
  const [inbox] = useState(route)
  const issue = inbox.view === "issues"
  const direct = !!inbox.issue
  const scope = [
    inbox.origin,
    inbox.origin === "github" ? (github.id ?? "public") : "",
    inbox.repo,
    inbox.view,
  ].join(":")
  const doc = lib.filter(scope)
  const { value: saved, status } = useRecord(doc)
  const f = direct ? initial : saved
  const ready = direct || status !== "Opening"
  const [data, set] = useState<Results>()
  const [selected, pick] = useState<number>()
  const [suggestions, remember] = useState<Suggestion[]>([])
  const rows = [...(data?.items ?? []), ...suggestions]
  const viewer =
    inbox.origin === "demo"
      ? { login: demoPR.author }
      : github.login
        ? { login: github.login, avatar: github.avatar }
        : undefined
  const [error, fail] = useState("")
  const [busy, wait] = useState(true)
  const [cached, flag] = useState(false)
  const edited = useRef(false)
  const search = useRef<HTMLInputElement>(null)
  const active = f.author || f.label
  const changed = active || f.review || f.text || f.state !== "Open"
  const index = selected === undefined ? 0 : (data?.items.findIndex((p) => p.number === selected) ?? -1)
  const item: Item | undefined = data?.items[index]
  function update(change: Partial<Filter>) {
    if (direct || !ready) return
    if (!active && data)
      remember(data.items.map(({ author, avatar, labels }) => ({ author, avatar, labels })))
    edited.current = true
    doc.edit(change)
    if (route.issue) select(inbox)
    set(undefined)
    fail("")
    wait(true)
    pick(undefined)
  }
  function choose(i: number) {
    pick(data?.items[i]?.number)
    if (issue && data?.items[i]) select({ ...route, issue: data.items[i].number })
  }
  const open = (p: Item) => go({ origin: route.origin, repo: route.repo, view: "pr", pr: p.number })
  const Icon = issue ? CircleDot : GitPullRequest
  useEffect(() => {
    if (!ready) return
    const c = new AbortController()
    const { signal } = c
    const key = JSON.stringify([scope, inbox.issue, f])
    const demo = inbox.origin === "demo"
    const version = github.inboxes.version
    const debounce = edited.current && changed
    edited.current = false
    let finished = false
    wait(true)
    fail("")
    flag(!!data)
    if (!direct && f.text.trim().startsWith("@") && f.author.trim()) {
      fail("Use either @author or the Author filter, not both.")
      wait(false)
      return
    }
    if (demo) {
      const rows = issue
        ? demoIssues
        : demoPulls.map((p) => ({ ...p, state: lib.demoStates.get(p.number) ?? p.state }))
      const filters = forViewer(f, demoPR.author)
      const items = rows.filter((p) => (direct ? p.number === inbox.issue : matches(p, filters)))
      set({ items, time: Date.now(), total: items.length })
      flag(false)
      wait(false)
      return
    }
    // A manual refresh must not replace the currently displayed list with
    // an older cached copy or discard the reader's selection.
    if (cache && !direct && !data)
      void github.inboxes
        .get(key)
        .then((raw) => {
          if (!raw || signal.aborted || finished) return
          const prior = results.parse(JSON.parse(raw))
          if (Date.now() - prior.time > 7 * 86400000) return
          set(prior)
          pick((current) => current ?? prior.items[0]?.number)
          flag(true)
        })
        .catch(() => {})
    const timer = window.setTimeout(
      async () => {
        try {
          const fresh = await fetchResults(github, inbox, f, signal)
          if (signal.aborted) return
          finished = true
          set(fresh)
          pick((current) => current ?? fresh.items[0]?.number)
          flag(false)
          if (cache && !direct)
            void github.inboxes.set(key, JSON.stringify(fresh), signal, version).catch(() => {})
        } catch (e) {
          if (signal.aborted) return
          if (e instanceof AccessDenied) {
            finished = true
            remember([])
            set(undefined)
            flag(false)
            void github.inboxes.evict(key).catch(() => {})
          }
          fail(message(e))
        } finally {
          if (!signal.aborted) wait(false)
        }
      },
      debounce ? 400 : 0,
    )
    return () => {
      c.abort()
      clearTimeout(timer)
    }
  }, [inbox, ready, f, refresh, lib, github, cache, scope, direct, issue, changed])
  useKey((e) => {
    if (e.key === "f" && !direct) {
      e.preventDefault()
      search.current?.focus()
      return
    }
    if (!data?.items.length) return
    if (["j", "k", "ArrowUp", "ArrowDown"].includes(e.key)) {
      e.preventDefault()
      const next = Math.max(
        0,
        Math.min(data.items.length - 1, index + ("j ArrowDown".includes(e.key) ? 1 : -1)),
      )
      choose(next)
      document.querySelector('[data-item="' + next + '"]')?.scrollIntoView({ block: "nearest" })
    } else if (e.key === "Enter" && item && !issue && !(e.target instanceof HTMLButtonElement)) open(item)
  })
  return (
    <div className="browse">
      <aside className="inbox">
        <div className="row inboxTitle">
          <h2>{issue ? "Issues" : "Pull requests"}</h2>
          {data && (
            <span className="muted">
              {data.items.length}
              {data.total !== undefined && data.total > data.items.length ? " of " + data.total : ""}
            </span>
          )}
          {direct ? (
            <button
              className="push"
              onClick={() => go({ origin: inbox.origin, repo: inbox.repo, view: "issues" })}
            >
              All issues
            </button>
          ) : (
            changed && (
              <button className="push" onClick={() => update(initial)}>
                Reset
              </button>
            )
          )}
        </div>
        {!direct && (
          <>
            <div className="row inboxSearch" title="Search titles, @author or #number">
              <input
                ref={search}
                className="searchBox"
                type="search"
                aria-label="Filter by title, @author or number"
                placeholder="Filter by title, @author or #number…"
                maxLength={120}
                value={f.text}
                disabled={!ready}
                onChange={(e) => update({ text: e.target.value })}
              />
              <kbd>f</kbd>
            </div>
            <div className="inboxControls">
              <select
                aria-label="State"
                disabled={!ready}
                value={f.state}
                onChange={(e) => update({ state: e.target.value as Filter["state"] })}
              >
                {["Open", "Closed", "All", ...(issue ? [] : ["Draft", "Ready", "Merged"])].map((s) => (
                  <option key={s} value={s}>
                    {s}
                  </option>
                ))}
              </select>
              {(["author", "label"] as const).map((field) => (
                <FilterMenu
                  key={field}
                  field={field}
                  value={f[field]}
                  viewer={viewer}
                  disabled={!ready}
                  connect={settings}
                  rows={rows}
                  apply={(value) =>
                    update(
                      field === "author" && value && f.text.trim().startsWith("@")
                        ? { author: value, text: "" }
                        : { [field]: value },
                    )
                  }
                />
              ))}
            </div>
            {!issue && inbox.origin === "github" && github.id && (
              <label className="row reviewFilter">
                <input
                  type="checkbox"
                  checked={f.review}
                  disabled={!ready}
                  onChange={(e) => update({ review: e.target.checked })}
                />
                Review requested from me
              </label>
            )}
            {active && (
              <div className="row wrap filterChips">
                {(["author", "label"] as const).map((k) =>
                  f[k] ? (
                    <button className="bordered" key={k} onClick={() => update({ [k]: "" })}>
                      {facets[k]}: {k !== "label" && f[k] === "@me" ? "Me" : f[k]} <X />
                    </button>
                  ) : null,
                )}
              </div>
            )}
            {status === "Conflict" || status === "Unreadable" || status === "Session only" ? (
              <small>Filters are session only{status === "Session only" ? "" : " · " + status}</small>
            ) : null}
          </>
        )}
        {cached && data && (
          <small>
            Cached {new Date(data.time).toLocaleString()} {busy ? "· Refreshing…" : ""}
          </small>
        )}
        {error && <Fault error={error} />}
        {busy && !data ? (
          <Busy text="Reading GitHub…" />
        ) : data && !data.items.length ? (
          <p className="muted">No matching items in this list.</p>
        ) : (
          data?.items.map((p, i) => (
            <button
              className="item"
              onClick={() => choose(i)}
              data-item={i}
              aria-current={i === index}
              key={p.number}
              onDoubleClick={() => {
                if (!issue) open(p)
              }}
            >
              <Icon className={"statusIcon " + p.state} />
              <div>
                {p.title}
                <small className="row wrap">
                  <Avatar login={p.author} url={p.avatar} />
                  {p.author} · #{p.number} · {p.state} · {age(p.date)}
                </small>
              </div>
            </button>
          ))
        )}
        {data?.partial && <small>GitHub returned incomplete search results.</small>}
        {inbox.origin === "github" && !direct && data && data.total === undefined && (
          <small>First 50 open {issue ? "issue feed entries, PRs excluded" : "PRs"}</small>
        )}
      </aside>
      <article>
        {selected !== undefined && data && !item && (
          <p className="muted">#{selected} is no longer in these results. Choose another item.</p>
        )}
        {item && (
          <>
            <div className="row wrap">
              <State issue={issue} value={item.state} />
              <Avatar login={item.author} url={item.avatar} />
              {item.author}
              <span className="muted">{age(item.date)}</span>
            </div>
            <h1>
              {item.title} <span>#{item.number}</span>
            </h1>
            {!issue && (
              <button className="primary" onClick={() => open(item)}>
                Open pull request <ArrowRight />
              </button>
            )}
            <MarkdownText
              text={item.body || "No description."}
              media={
                issue
                  ? undefined
                  : { origin: route.origin, repo: route.repo, head: item.head, images: item.images }
              }
            />
            {issue && (
              <IssueThread
                key={item.number + ":" + refresh}
                repo={route.repo}
                number={item.number}
                demo={route.origin === "demo"}
              />
            )}
          </>
        )}
      </article>
    </div>
  )
}
function IssueThread({ repo, number, demo }: { repo: string; number: number; demo: boolean }) {
  const { get } = useGitHub()
  const [comments, set] =
      useState<{ user?: { login: string; avatar_url?: string | null } | null; body: string }[]>(),
    [error, fail] = useState("")
  useEffect(() => {
    const ctrl = new AbortController()
    if (demo)
      set([
        {
          user: { login: "maya" },
          body:
            number === 86
              ? "The cache changes in #128 cover this case."
              : "I’ll include a configuration example.",
        },
      ])
    else
      get(repo, "issues/" + number + "/comments?per_page=100", ctrl.signal)
        .then((data) =>
          set(
            z
              .array(
                z.object({
                  user: z.object({ login: z.string(), avatar_url: z.string().nullish() }).nullish(),
                  body: z.string(),
                }),
              )
              .parse(data),
          ),
        )
        .catch((e) => fail(message(e)))
    return () => ctrl.abort()
  }, [repo, number, demo])
  return (
    <section>
      <h3>Discussion</h3>
      {error ? (
        <Fault error={error} />
      ) : !comments ? (
        <Busy text="Reading discussion…" />
      ) : comments.length ? (
        comments.map((p, i) => (
          <div key={i} className="reply">
            <strong className="user">
              <Avatar login={p.user?.login ?? "deleted"} url={p.user?.avatar_url ?? undefined} />
              {p.user?.login ?? "deleted"}
            </strong>
            <MarkdownText text={p.body} />
          </div>
        ))
      ) : (
        "No comments."
      )}
      {comments?.length === 100 && <p>Showing the first 100 comments.</p>}
    </section>
  )
}
const entry = z.object({
  path: z.string(),
  type: z.string(),
  name: z.string(),
  sha: z.string(),
  size: z.number(),
})
type Entry = z.infer<typeof entry>
function Code({ route, cache, go, select }: Props) {
  const github = useGitHub()
  const { get } = github
  const dir = route.code?.dir ?? ""
  const [files, set] = useState<Entry[]>(),
    [text, read] = useState<string>(),
    [error, fail] = useState(""),
    [revision, pin] = useState("")
  const current = files?.find((f) => f.path === route.code?.file && f.type !== "dir")
  const ref = route.code?.ref ?? (route.origin === "demo" ? "main" : revision)
  function cd(dir: string) {
    go({ ...route, code: { ref, dir } })
  }
  const [source] = useState(route)
  useEffect(() => {
    const ctrl = new AbortController()
    fail("")
    set(undefined)
    async function children() {
      if (source.origin === "demo") {
        if (source.code && source.code.ref !== "main") throw Error("Unknown example revision.")
        const result = new Map<string, Entry>()
        for (const f of demoPR.files) {
          if (dir && !f.filename.startsWith(dir + "/")) continue
          const parts = f.filename.slice(dir ? dir.length + 1 : 0).split("/")
          const name = parts[0],
            path = dir ? dir + "/" + name : name
          result.set(name, { path, name, type: parts.length === 1 ? "file" : "dir", sha: "", size: 0 })
        }
        return [...result.values()]
      }
      let sha = source.code?.ref
      if (!sha || !/^[0-9a-f]{40}$/.test(sha)) {
        const res = await get(
          source.repo,
          "commits?per_page=1" + (sha ? "&sha=" + encodeURIComponent(sha) : ""),
          ctrl.signal,
        )
        sha = z
          .string()
          .regex(/^[0-9a-f]{40}$/)
          .parse(res[0]?.sha)
      }
      if (!ctrl.signal.aborted) pin(sha)
      return z
        .array(entry)
        .parse(
          await get(source.repo, "contents" + (dir ? "/" + pathOf(dir) : "") + "?ref=" + sha, ctrl.signal),
        )
    }
    children()
      .then((a) => {
        if (!ctrl.signal.aborted) set(a)
      })
      .catch((e) => {
        if (!ctrl.signal.aborted) fail(message(e))
      })
    return () => ctrl.abort()
  }, [dir, source, get])
  useEffect(() => {
    if (!current) return
    const controller = new AbortController()
    read(undefined)
    fail("")
    if (route.origin === "demo")
      read(
        demoPR.files
          .find((f) => f.filename === current.path)
          ?.patch?.split("\n")
          .slice(1)
          .filter((l) => !l.startsWith("-"))
          .map((l) => l.slice(1))
          .join("\n"),
      )
    else if (current.size > 1048576 || current.type !== "file")
      fail("Read-only code browsing supports UTF-8 files up to 1 MiB.")
    else
      blob(github, route.repo, current.sha, controller.signal, cache)
        .then((t) => {
          if (!controller.signal.aborted) read(t)
        })
        .catch((e) => {
          if (!controller.signal.aborted) fail(message(e))
        })
    return () => controller.abort()
  }, [current, route, cache])
  return (
    <div className="browse">
      <aside>
        <h2>Code</h2>
        <div className="row wrap">
          {dir && (
            <button className="bordered" onClick={() => cd(dir.split("/").slice(0, -1).join("/"))}>
              <ArrowUp />
              Up
            </button>
          )}
          <code>/{dir}</code>
        </div>
        {!files && !error && <Busy text="Reading directory…" />}
        {files?.map((f) => (
          <button
            className="listOption"
            aria-current={current?.path === f.path}
            key={f.name}
            onClick={() =>
              f.type === "dir" ? cd(f.path) : select({ ...route, code: { ref, dir, file: f.path } })
            }
          >
            {f.type === "dir" ? <Folder /> : <FileText />}
            {f.name}
            {f.type === "dir" && <ChevronRight className="push" />}
          </button>
        ))}
        {files?.length === 1000 && <p>Directory may be truncated at 1,000 entries.</p>}
      </aside>
      <article>
        {error ? (
          <Fault error={error} />
        ) : current ? (
          <>
            <strong>{current.path}</strong>
            <small>{route.origin === "demo" ? "Example excerpt" : revision.slice(0, 8)}</small>
            {text === undefined ? (
              <Busy text="Reading Git blob…" />
            ) : (
              <pre className="plain">{text || "Empty file"}</pre>
            )}
          </>
        ) : files && route.code?.file ? (
          <Fault error="Requested file not found in this directory listing." />
        ) : (
          <p>Choose a file to read {revision && "at " + revision.slice(0, 8)}.</p>
        )}
      </article>
    </div>
  )
}
