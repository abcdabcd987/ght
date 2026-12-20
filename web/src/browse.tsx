import { useState, useEffect } from "react"
import {
  Folder,
  ArrowUp,
  ArrowRight,
  ChevronRight,
  FileText,
  GitPullRequest,
  CircleDot,
} from "lucide-react"
import { z } from "zod"
import { age, Avatar, Busy, Fault, MarkdownText, State, useKey } from "./common"
import { list } from "./api"
import { useGitHub } from "./github"
import { demoPulls, demoIssues, demoPR } from "./demo"
import { message, type Route, type Item } from "./types"
import { blob, pathOf } from "./objects"
type Props = { route: Route; go: (r: Route) => void; select: (r: Route) => void; cache: boolean }
export function Browser({ route, go, cache, select }: Props) {
  if (route.view === "code") return <Code {...{ route, cache, go, select }} />
  return <Inbox {...{ route, go, select }} />
}
function Inbox({ route, go, select }: Omit<Props, "cache">) {
  const github = useGitHub()
  // Selecting a row updates the address but keeps the current list and filter.
  const [inbox] = useState(route)
  const issue = route.view === "issues"
  const [items, set] = useState<Item[]>(),
    [index, pick] = useState(0),
    [error, fail] = useState(""),
    [q, search] = useState("")
  const filtered = items?.filter((item) =>
    (item.title + " " + item.number + " " + item.author).toLowerCase().includes(q.toLowerCase()),
  )
  const item = filtered?.[index]
  function choose(i: number) {
    pick(i)
    if (issue && filtered?.[i]) select({ ...route, issue: filtered[i].number })
  }
  const open = (p: Item) => go({ ...route, view: "pr", pr: p.number, issue: undefined })
  const Icon = issue ? CircleDot : GitPullRequest
  useEffect(() => {
    const c = new AbortController()
    const load =
      inbox.origin === "demo"
        ? Promise.resolve(
            issue ? demoIssues.filter((p) => !inbox.issue || p.number === inbox.issue) : demoPulls,
          )
        : list(github, inbox, c.signal)
    load
      .then((items) => {
        if (!c.signal.aborted) set(items)
      })
      .catch((e) => {
        if (!c.signal.aborted) fail(message(e))
      })
    return () => c.abort()
  }, [inbox, issue, github])
  useKey((e) => {
    if (!filtered?.length) return
    if (["j", "k", "ArrowUp", "ArrowDown"].includes(e.key)) {
      e.preventDefault()
      const next = Math.max(
        0,
        Math.min(filtered.length - 1, index + ("j ArrowDown".includes(e.key) ? 1 : -1)),
      )
      choose(next)
      document.querySelector('[data-item="' + next + '"]')?.scrollIntoView({ block: "nearest" })
    } else if (e.key === "Enter" && item && !issue && !(e.target instanceof HTMLButtonElement)) open(item)
  })
  return (
    <div className="browse">
      <aside>
        <h2>{issue ? "Issues" : "Pull requests"}</h2>
        <input
          className="searchBox"
          placeholder="Filter by title, author or number…"
          value={q}
          onChange={(e) => {
            search(e.target.value)
            pick(0)
            if (route.issue && !inbox.issue) select(inbox)
          }}
        />
        {error ? (
          <Fault error={error} />
        ) : !filtered ? (
          <Busy text="Reading GitHub…" />
        ) : !filtered.length ? (
          <p className="muted">No matching items in this list.</p>
        ) : (
          filtered.map((p, i) => (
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
              <Icon />
              <div>
                {p.title}
                <small>
                  #{p.number} · {p.author} · {age(p.date)}
                </small>
              </div>
            </button>
          ))
        )}
        {route.origin === "github" && !inbox.issue && (
          <small>First 50 open {issue ? "issue feed entries, PRs excluded" : "PRs"}</small>
        )}
      </aside>
      <article>
        {item && (
          <>
            <div className="row wrap">
              <State issue={issue} value={item.state} />
              <Avatar login={item.author} />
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
                key={item.number}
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
  const [comments, set] = useState<{ user?: { login: string } | null; body: string }[]>(),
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
              .array(z.object({ user: z.object({ login: z.string() }).nullish(), body: z.string() }))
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
            <strong>{p.user?.login ?? "deleted"}</strong>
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
