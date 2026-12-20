import { useState, useMemo, useEffect, useRef, useLayoutEffect, useCallback } from "react"
import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual"
import {
  ArrowLeft,
  CheckCheck,
  ChevronDown,
  ChevronUp,
  Columns2,
  Rows3,
  Copy,
  GitBranch,
  Layers,
  Maximize2,
  Minimize2,
  PanelLeft,
  Search,
  WrapText,
  X,
  MessageSquareText,
  ClipboardCheck,
  ExternalLink,
} from "lucide-react"
import { age, Avatar, Dialog, Fault, MarkdownText, State, Status, useKey, Busy } from "./common"
import { Tree, FileIcon, Toggle, Counts } from "./tree"
import { Lines, Missing, chunk, noteKey, type Cursor } from "./lines"
import { Conversation, discussion, Finish } from "./review"
import { Library, useRecord } from "./storage"
import { download, message, type Route, type Item, type Prefs, type Line } from "./types"
import type { Session } from "./session"
import { demoPulls } from "./demo"
import { list } from "./api"
import { useGitHub } from "./github"
import { copySource } from "./copy"
import { Readiness, readinessLabel } from "./readiness"
type Props = {
  refreshing: boolean
  settings: () => void
  changeState: (state: string) => void
  route: Route
  go: (r: Route) => void
  focusFiles: (value: boolean) => void
  lib: Library
  session: Session
  prefs: Prefs
  say: (text: string) => void
  report: (text: string) => void
}
type Block = { type: "intro" | "header" | "notice" | "lines"; file: number; start: number; header: number }
const headerHeight = 30
export function Workspace({
  route,
  go,
  lib,
  session,
  prefs,
  say,
  report,
  focusFiles,
  settings,
  changeState,
  refreshing,
}: Props) {
  const { reader, files, loading } = session
  const pr = useMemo(
    () =>
      route.origin === "demo"
        ? { ...session.pr, state: lib.demoStates.get(session.pr.number) ?? session.pr.state }
        : session.pr,
    [session.pr, lib, route.origin],
  )
  const canChange =
    !refreshing && route.origin !== "snapshot" && (pr.state === "Draft" || pr.state === "Open")
  const searchId = useRef(0)
  const filesBefore = useRef(files)
  useEffect(() => {
    if (
      filesBefore.current.some(
        (file, i) => file.filename !== files[i]?.filename || file.count !== files[i]?.count,
      )
    ) {
      choose(undefined)
      setJump(undefined)
      fold([])
      setEdit("")
      say("File coverage changed. Check the updated comparison.")
    }
    filesBefore.current = files
    return () => {
      searchId.current++
    }
  }, [files])
  const github = useGitHub()
  const scope = route.origin === "github" ? (github.id ? "github:" + github.id : "public") : route.origin
  const prefix = [scope, pr.repo, pr.number, ""].join(":")
  const key = prefix + pr.head + ":" + pr.base
  const doc = lib.review(key)
  const { value: d, status } = useRecord(doc)
  const saved = lib.resume.get(key)
  const focus = route.filesOnly ?? false
  const [dialog, modal] = useState(""),
    [folds, fold] = useState<number[]>(saved?.folds ?? [])
  useEffect(() => {
    if (refreshing && dialog === "status") modal("")
  }, [refreshing, dialog])
  const [query, search] = useState(""),
    [finding, openSearch] = useState(false)
  const [activity, expand] = useState(saved?.activity ?? false)
  const messages = useMemo(() => discussion(pr.activity), [pr.activity])
  const [destination, visit] = useState<{ index?: number }>()
  const [cursor, choose] = useState<Cursor>(),
    [edit, setEdit] = useState(""),
    [jump, setJump] = useState<Cursor>()
  const [mobile, media] = useState(() => innerWidth <= 850)
  const [sidebar, toggle] = useState(!mobile),
    [width, resize] = useState(288)
  const [stack, setStack] = useState<Item[]>(),
    [stackError, stackFail] = useState("")
  const main = useRef<HTMLDivElement>(null),
    filter = useRef<HTMLInputElement>(null),
    input = useRef<HTMLInputElement>(null)
  const update = lib.prefs.edit
  useLayoutEffect(() => {
    if (!edit) return
    const box = main.current?.querySelector<HTMLTextAreaElement>('[data-editor="' + CSS.escape(edit) + '"]')
    if (box) {
      box.focus({ preventScroll: true })
      box.scrollIntoView({ block: "nearest" })
    }
  }, [edit])
  const changes = useMemo(
    () => files.reduce((a, f) => [a[0] + f.additions, a[1] + f.deletions], [0, 0]),
    [files],
  )
  const blocks = useMemo(() => {
    const out: Block[] = []
    if (!focus) out.push({ type: "intro", file: 0, start: 0, header: -1 })
    files.forEach((file, i) => {
      const header = out.length
      out.push({ type: "header", file: i, start: 0, header })
      if (folds.includes(i)) return
      if (file.notice) out.push({ type: "notice", file: i, start: 0, header })
      for (let j = 0; j < file.count; j += chunk) out.push({ type: "lines", file: i, start: j, header })
    })
    return out
  }, [files, focus, folds])
  const v = useVirtualizer({
    count: blocks.length,
    initialOffset: saved?.focus === focus ? saved.top : 0,
    getScrollElement: () => main.current,
    overscan: 2,
    // Keep only the owning header mounted, not the intervening source chunks.
    rangeExtractor: (range) => {
      const indices = defaultRangeExtractor(range)
      const header = blocks[range.startIndex].header
      if (header >= 0 && header < indices[0]) indices.unshift(header)
      return indices
    },
    paddingEnd: Math.max(0, (main.current?.clientHeight ?? 0) - headerHeight),
    getItemKey: useCallback(
      (i: number) => {
        const b = blocks[i]
        return [b.file, b.type, b.start].join(":")
      },
      [blocks],
    ),
    estimateSize: (i) => {
      const b = blocks[i]
      return b.type === "lines"
        ? Math.min(files[b.file].count - b.start, chunk) * (prefs.size + 5)
        : b.type === "intro"
          ? 150
          : b.type === "notice"
            ? 48
            : headerHeight
    },
  })
  const items = v.getVirtualItems()
  useEffect(() => {
    if (status === "Opening") return
    const remember = () => lib.resume.set(key, { top: v.scrollOffset ?? 0, focus, folds, activity })
    const node = main.current
    node?.addEventListener("scroll", remember)
    remember()
    return () => node?.removeEventListener("scroll", remember)
  }, [key, focus, folds, activity, status, lib, v])
  const top = v.range && blocks[v.range.startIndex]
  const pinned = top?.header ?? -1
  const active = top?.file ?? 0
  const treeActive = pinned < 0 ? -1 : active
  const next = items.find((it) => it.index > pinned && blocks[it.index].type === "header")
  function inView(node?: Element | null, inset = 0) {
    const frame = main.current?.getBoundingClientRect(),
      box = node?.getBoundingClientRect()
    return frame && box && box.bottom > frame.top + inset && box.top < frame.bottom
  }
  // A destination can start outside the virtual window. Focus only once it mounts.
  useLayoutEffect(() => {
    if (destination === undefined || focus || !main.current) return
    const viewport = main.current
    const intro = viewport.querySelector<HTMLElement>(".intro")
    if (!intro) {
      v.scrollToOffset(0)
      return
    }
    // Commit the expanded activity height before scrolling. Otherwise a delayed
    // measurement of this newly mounted block shifts the destination twice.
    v.resizeItem(0, intro.offsetHeight)
    const node = intro.querySelector<HTMLElement>('[data-message="' + destination.index + '"] .reply')
    const y = node ? node.getBoundingClientRect().top - intro.getBoundingClientRect().top : 0
    v.scrollToOffset(Math.max(0, y - 4))
    ;(node ?? viewport).focus({ preventScroll: true })
    visit(undefined)
  }, [destination, focus, items, activity, v])
  function intro(index?: number) {
    searchId.current++
    if (focus) focusFiles(false)
    if (mobile) toggle(false)
    choose(undefined)
    setJump(undefined)
    if (index !== undefined) expand(true)
    visit({ index })
  }
  const viewed = (path: string) =>
    doc.edit({ viewed: d.viewed.includes(path) ? d.viewed.filter((p) => p !== path) : [...d.viewed, path] })
  useEffect(() => {
    const m = matchMedia("(max-width:850px)")
    const on = () => {
      media(m.matches)
      toggle(!m.matches)
    }
    m.addEventListener("change", on)
    return () => m.removeEventListener("change", on)
  }, [])
  // Don't paint the previous decision's "saved" receipt during a new write.
  useLayoutEffect(() => {
    report(status === "Ready" ? "Local drafts" : status === "Saved" ? "Draft saved" : status)
  }, [status, report, session])
  useEffect(() => {
    if (treeActive < 0) return
    const row = document.querySelector<HTMLElement>('[data-file="' + treeActive + '"]')
    row?.scrollIntoView({ block: "nearest" })
  }, [treeActive, sidebar])
  useEffect(() => {
    if (dialog !== "stack" || stack) return
    if (route.origin === "demo") {
      setStack([demoPulls[1], demoPulls[0], demoPulls[2]])
      return
    }
    const c = new AbortController()
    list(github, { ...route, view: "pulls" }, c.signal)
      .then(({ items }) => {
        if (c.signal.aborted) return
        const parents = items.filter((x) => x.branch === pr.target && x.number !== pr.number)
        const next = items.filter((x) => x.target === pr.branch && x.number !== pr.number)
        setStack([...parents, pr, ...next])
      })
      .catch((e) => {
        if (!c.signal.aborted) stackFail(message(e))
      })
    return () => c.abort()
  }, [dialog, route, pr, stack])
  useEffect(() => {
    if (!jump) return
    const target = blocks.findIndex(
      (b) =>
        b.file === jump.file &&
        (jump.row < 0
          ? b.type === "header"
          : b.type === "lines" && b.start === Math.floor(jump.row / chunk) * chunk),
    )
    if (target < 0) return
    if (jump.row < 0) {
      v.scrollToIndex(target, { align: "start" })
      setJump(undefined)
    } else if (!document.querySelector('[data-row="' + jump.file + "-" + jump.row + '"]'))
      v.scrollToIndex(target, { align: "start" })
  }, [jump, blocks, v])
  function select(i: number) {
    if (!files[i]) return
    fold((f) => (f.includes(i) ? f.filter((k) => k !== i) : f))
    if (mobile) toggle(false)
    choose(undefined)
    setJump({ file: i, row: -1, left: false })
  }
  function toggleFile(i: number) {
    fold((f) => (f.includes(i) ? f.filter((k) => k !== i) : [...f, i]))
    if (cursor?.file === i) choose(undefined)
    if (i === active && pinned >= 0) setJump({ file: i, row: -1, left: false })
  }
  function navigate(c: Cursor) {
    choose(c)
    fold((f) => (f.includes(c.file) ? f.filter((k) => k !== c.file) : f))
    setJump(c)
  }
  // Diff focus changes only the intro. Preserve the precise offset into the
  // comparison, including partial lines and threads, not just a nearby row.
  const diffOffset = useRef<number | null>(null)
  function setFocus() {
    const start = focus ? 0 : (v.getOffsetForIndex(1, "start")?.[0] ?? 0)
    diffOffset.current = Math.max(0, main.current!.scrollTop - start)
    focusFiles(!focus)
  }
  useLayoutEffect(() => {
    const offset = diffOffset.current
    if (offset === null) return
    diffOffset.current = null
    const start = focus || !offset ? 0 : (v.getOffsetForIndex(1, "start")?.[0] ?? 0)
    v.scrollToOffset(start + offset)
  }, [focus, v])
  async function find(back = false) {
    if (!query || !files.length) return
    const request = ++searchId.current
    const pos = await reader
      .call("find", query, back, cursor?.file ?? active, cursor?.row ?? 4294967295)
      .catch(() => null)
    if (request !== searchId.current) return
    if (!pos) {
      say("No matches in loaded patches")
      return
    }
    navigate({ file: pos[0], row: pos[1], left: false })
  }
  function comment(c: Cursor, line: Line) {
    const anchor = c.left ? line.left : line.right
    if (!anchor) {
      say("This line has no review anchor.")
      return
    }
    const note = { anchor, body: "", staged: false, source: line.text.slice(1) }
    const current = doc.get().value
    if (!current.notes.some((n) => noteKey(n) === noteKey(note)))
      doc.edit({ notes: [...current.notes, note] })
    choose(c)
    setEdit(noteKey(note))
  }
  function startSearch() {
    openSearch(true)
    requestAnimationFrame(() => input.current?.focus())
  }
  function movement(step: number) {
    if (!files.length) return
    let file = cursor?.file ?? active,
      row = (cursor?.row ?? (step > 0 ? -1 : files[file].count)) + step
    while (row < 0 || row >= files[file].count) {
      file += step
      if (!files[file]) return
      row = step > 0 ? 0 : files[file].count - 1
    }
    navigate({ file, row, left: false })
  }
  useKey((e) => {
    const key = e.key
    if (status === "Opening") return
    switch (key) {
      case "r":
        modal("review")
        break
      case "s":
        if (route.origin !== "snapshot") modal("stack")
        break
      case "w":
        update({ wrap: !prefs.wrap })
        break
      case "F":
        if (inView(main.current?.querySelector(".fileHeader[data-current]"))) toggleFile(active)
        break
      case "c": {
        const plus = main.current?.querySelector<HTMLButtonElement>(".cell.selected .plus")
        if (plus && inView(plus, headerHeight)) plus.click()
        else say("Select a visible source line first.")
        break
      }
      case "d":
        setFocus()
        break
      case "D":
        if (canChange) modal("status")
        break
      case "v":
        if (inView(main.current?.querySelector(".fileHeader[data-current]"))) viewed(files[active].filename)
        break
      case "1":
      case "2":
        update({ layout: key === "1" ? "Unified" : "Split" })
        break
      case "j":
      case "ArrowDown":
        movement(1)
        break
      case "k":
      case "ArrowUp":
        movement(-1)
        break
      case "[":
      case "]":
        resize((w) => Math.max(235, Math.min(480, w + (key === "[" ? -24 : 24))))
        break
      case "b":
        toggle(!sidebar)
        break
      case "f":
        toggle(true)
        requestAnimationFrame(() => filter.current?.focus())
        break
      case "/":
        startSearch()
        break
      case "n":
      case "N":
        void find(key === "N")
        break
      case "Home":
        intro()
        break
      case "End":
        v.scrollToIndex(blocks.length - 1, { align: "end" })
        break
      case "PageDown":
      case "PageUp":
        main.current!.scrollBy(0, (key === "PageDown" ? 1 : -1) * main.current!.clientHeight * 0.88)
        break
      case "Escape":
        if (mobile && sidebar) toggle(false)
        else if (finding) openSearch(false)
        else if (edit) setEdit("")
        else if (cursor) choose(undefined)
        else if (focus) setFocus()
        else if (route.origin !== "snapshot") go({ origin: route.origin, repo: route.repo, view: "pulls" })
        break
      default:
        return
    }
    e.preventDefault()
  })
  async function older() {
    const previous = await lib.prior(prefix, key)
    if (!previous.length) throw Error("No other revisions saved for this PR.")
    const data = []
    for (const k of previous) {
      const record = lib.review(k)
      if (record.get().status === "Opening")
        await new Promise<void>((resolve) => {
          const stop = record.subscribe(() => {
            stop()
            resolve()
          })
        })
      if (record.get().status === "Unreadable")
        throw Error("An older record is unreadable and has been preserved.")
      data.push({ key: k, draft: record.get().value })
    }
    download("ght-pr-" + pr.number + "-history.json", data)
  }
  const successes = pr.checks?.filter((c) => c.status === "success").length
  const review = (
    <button className="primary" aria-label="Review" onClick={() => modal("review")}>
      <ClipboardCheck />
      Review{d.notes.length > 0 ? " (" + d.notes.length + ")" : ""}
      <kbd>r</kbd>
    </button>
  )
  const close = () => modal("")
  if (status === "Opening") return <Busy text="Opening local drafts…" />
  return (
    <div
      className="workspace"
      style={{ "--side": width + "px", "--file-bar": headerHeight + "px" } as React.CSSProperties}
      onCopy={copySource}
      onMouseDown={(e) => {
        if (!(e.target as Element).closest(".cell,textarea,.inlineDraft,button,input")) choose(undefined)
      }}
    >
      {sidebar && (
        <>
          {mobile && <button className="scrim" aria-label="Hide files" onClick={() => toggle(false)} />}
          <Tree
            files={files}
            total={pr.total}
            totals={changes}
            active={treeActive}
            messages={messages}
            intro={intro}
            loading={loading}
            readingIntro={pinned < 0}
            select={select}
            toggle={viewed}
            seen={d.viewed}
            prefs={prefs}
            update={update}
            close={() => toggle(false)}
            filter={filter}
          />
          <div
            className="divider"
            onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
            onPointerMove={(e) => {
              if (e.currentTarget.hasPointerCapture(e.pointerId))
                resize(Math.min(480, Math.max(235, e.clientX)))
            }}
          />
        </>
      )}
      <div className="reading">
        <div className="row toolbar">
          <button
            className="toolKey"
            title="Toggle file tree (b)"
            aria-pressed={sidebar}
            onClick={() => toggle(!sidebar)}
          >
            <PanelLeft />
            <kbd>b</kbd>
          </button>
          <button className="prNumber" title={pr.title} onClick={() => intro()}>
            #{pr.number}
          </button>
          {route.origin !== "snapshot" && (
            <button className="stack toolKey" title="PR stack" onClick={() => modal("stack")}>
              <Layers />
              <span>Stack</span>
              <kbd>s</kbd>
            </button>
          )}
          <div className="row comparison">
            <span className="rule" />
            <strong>{files.length === pr.total ? "Changes" : "Loaded"}</strong>
            <Counts additions={changes[0]} deletions={changes[1]} />
          </div>
          <div className="seg push">
            {(["Unified", "Split"] as const).map((t, j) => (
              <button
                aria-label={t}
                key={t}
                title={t + " (" + (j + 1) + ")"}
                aria-pressed={prefs.layout === t}
                onClick={() => update({ layout: t })}
              >
                {j ? <Columns2 /> : <Rows3 />}
                <span>{t}</span>
                <kbd>{j + 1}</kbd>
              </button>
            ))}
          </div>
          <button
            className="toolKey"
            aria-pressed={prefs.wrap}
            title="Wrap lines"
            onClick={() => update({ wrap: !prefs.wrap })}
          >
            <WrapText />
            <kbd>w</kbd>
          </button>
          <button className="toolKey" title="Search changes (/)" onClick={startSearch}>
            <Search />
            <kbd>/</kbd>
          </button>
          <button className="toolKey" title="Toggle diff focus (d)" aria-pressed={focus} onClick={setFocus}>
            {focus ? <Minimize2 /> : <Maximize2 />}
            <kbd>d</kbd>
          </button>
          {review}
        </div>
        {finding && (
          <form
            className="finder row"
            onSubmit={(e) => {
              e.preventDefault()
              void find()
            }}
          >
            <Search />
            <input
              ref={input}
              aria-label="Find in changes"
              placeholder="Find in loaded changes…"
              value={query}
              onChange={(e) => {
                searchId.current++
                search(e.target.value)
                choose(undefined)
              }}
              onKeyDown={(e) => {
                if (e.key === "Escape") openSearch(false)
                if (e.key === "Enter" && e.shiftKey) {
                  e.preventDefault()
                  void find(true)
                }
              }}
            />
            <button type="button" aria-label="Previous match" onClick={() => find(true)}>
              <ChevronUp />
              <kbd>Shift Enter</kbd>
            </button>
            <button aria-label="Next match">
              <ChevronDown />
              <kbd>Enter</kbd>
            </button>
            <button type="button" aria-label="Close search" onClick={() => openSearch(false)}>
              <X />
            </button>
          </form>
        )}
        <div className="viewport" ref={main} tabIndex={0} aria-label="Pull request and diff">
          <div style={{ height: v.getTotalSize(), position: "relative" }}>
            {items.map((it) => {
              const b = blocks[it.index],
                f = files[b.file],
                i = b.file
              return (
                <div
                  className={it.index === pinned ? "block pinned" : "block"}
                  key={String(it.key)}
                  data-index={it.index}
                  ref={b.type === "header" ? undefined : v.measureElement}
                  style={
                    // Confine native sticky positioning to this file. A boundary can
                    // move between virtualizer renders during continuous scrolling.
                    it.index === pinned
                      ? { top: it.start, height: (next?.start ?? v.getTotalSize()) - it.start }
                      : { top: it.start }
                  }
                >
                  {b.type === "intro" ? (
                    <div className="intro">
                      <h1>
                        {pr.title} <span>#{pr.number}</span>
                      </h1>
                      <div className="row metadata">
                        <State value={pr.state} />
                        {canChange && (
                          <button className="statusAction" onClick={() => modal("status")}>
                            {readinessLabel(pr)} <kbd>D</kbd>
                          </button>
                        )}
                        <span className="user">
                          <Avatar login={pr.author} url={pr.avatar} />
                          {pr.author}
                        </span>
                        <time title={pr.date && new Date(pr.date).toLocaleString()}>{age(pr.date)}</time>
                        <span className="branches">
                          <span>{pr.target}</span>
                          <ArrowLeft />
                          <span>
                            <GitBranch />
                            {pr.branch}
                          </span>
                        </span>
                        {route.origin === "github" && (
                          <a
                            aria-label="View on GitHub"
                            target="_blank"
                            rel="noreferrer"
                            href={"https://github.com/" + pr.repo + "/pull/" + pr.number}
                          >
                            <ExternalLink />
                          </a>
                        )}
                      </div>
                      {pr.body && (
                        <MarkdownText
                          text={pr.body}
                          media={{ origin: route.origin, repo: pr.repo, head: pr.head, images: pr.images }}
                        />
                      )}
                      <div className="row wrap signals">
                        {route.origin !== "snapshot" && (
                          <button
                            className={successes && successes === pr.checks?.length ? "green" : ""}
                            onClick={() => modal("checks")}
                          >
                            <CheckCheck />
                            {loading
                              ? "Loading checks…"
                              : !pr.checks
                                ? "Checks unavailable"
                                : pr.checks.length
                                  ? successes === pr.checks.length
                                    ? successes + " checks passed"
                                    : successes + "/" + pr.checks.length + " passed"
                                  : "No checks"}
                            <ChevronDown />
                          </button>
                        )}
                        <button onClick={() => expand(!activity)} aria-expanded={activity}>
                          <MessageSquareText />
                          {loading
                            ? "Loading activity…"
                            : "Activity" + (pr.activity.length ? " (" + pr.activity.length + ")" : "")}
                          {activity ? <ChevronUp /> : <ChevronDown />}
                        </button>
                        <button
                          className="push sha"
                          title="Copy head SHA"
                          onClick={() =>
                            navigator.clipboard?.writeText(pr.head).then(
                              () => say("Copied commit SHA"),
                              () => say("Clipboard unavailable"),
                            )
                          }
                        >
                          {pr.head.slice(0, 7)} <Copy />
                        </button>
                      </div>
                      {activity && <Conversation messages={messages} doc={doc} />}
                      {pr.warnings.map((w, i) => (
                        <div className="warning" key={i}>
                          {w}
                        </div>
                      ))}
                    </div>
                  ) : b.type === "header" ? (
                    <div className="fileHeader row" data-current={active === i ? "" : undefined}>
                      <button
                        aria-label={"Fold " + f.filename}
                        aria-expanded={!folds.includes(i)}
                        onClick={() => toggleFile(i)}
                      >
                        <ChevronDown className={folds.includes(i) ? "right" : ""} />
                        {active === i && <kbd>F</kbd>}
                        <FileIcon name={f.filename} />
                        <strong title={f.filename}>
                          {f.previous_filename && f.previous_filename + " → "}
                          {f.filename}
                        </strong>
                      </button>
                      <Counts additions={f.additions} deletions={f.deletions} />
                      <div className="row push">
                        <Toggle
                          label={"Viewed " + f.filename}
                          value={d.viewed.includes(f.filename)}
                          toggle={() => viewed(f.filename)}
                        />
                        <button onClick={() => viewed(f.filename)}>
                          Viewed {active === i && <kbd>v</kbd>}
                        </button>
                      </div>
                    </div>
                  ) : b.type === "notice" ? (
                    <Missing
                      file={f}
                      pr={pr}
                      reader={reader}
                      remote={route.origin === "github"}
                      cache={prefs.cache}
                    />
                  ) : (
                    // Reuse measured heights on remount. A shorter placeholder
                    // above the viewport would move the next file off its boundary.
                    <Lines
                      key={session.generation}
                      file={f}
                      idx={i}
                      start={b.start}
                      pendingHeight={it.size}
                      reader={reader}
                      doc={doc}
                      pr={pr}
                      prefs={prefs}
                      cursor={cursor}
                      choose={choose}
                      comment={comment}
                      edit={edit}
                      setEdit={setEdit}
                      jump={jump?.file === i ? jump.row : undefined}
                      arrived={() => setJump(undefined)}
                    />
                  )}
                </div>
              )
            })}
            {!files.length && <p className="blank">No file changes returned.</p>}
          </div>
        </div>
      </div>
      {dialog === "review" && (
        <Finish {...{ pr, doc, reader, close, older }} isDemo={route.origin === "demo"} />
      )}
      {dialog === "status" && canChange && (
        <Readiness
          pr={pr}
          demo={route.origin === "demo"}
          close={close}
          settings={settings}
          done={(state, checked) => {
            if (route.origin === "demo") lib.demoStates.set(pr.number, state)
            else void github.inboxes.clear().catch(() => {})
            changeState(state)
            setStack(undefined)
            close()
            say(
              (route.origin === "demo" ? "Demo · " : checked ? "Checked GitHub · " : "GitHub · ") +
                "#" +
                pr.number +
                (state === "Draft" ? " is a draft." : " is ready for review."),
            )
          }}
        />
      )}
      {dialog === "checks" && (
        <Dialog title="Checks" close={close}>
          {pr.checks?.map((c, i) => (
            <div key={i}>
              <button
                className="listOption"
                disabled={!c.run || !c.job}
                title={c.job ? "View job" : "No verified job URL"}
                onClick={() => go({ ...route, view: "ci", run: c.run, job: c.job })}
              >
                <Status value={c.status} />
                {c.name}
                <span className="muted push">{c.status}</span>
              </button>
              {c.output && (
                <details>
                  <summary>Check output</summary>
                  <MarkdownText text={c.output} />
                </details>
              )}
            </div>
          ))}
          {!pr.checks?.length && <p>{loading ? "Loading…" : "No checks available."}</p>}
          <button className="bordered" onClick={() => go({ ...route, view: "ci" })}>
            Browse Actions
          </button>
        </Dialog>
      )}
      {dialog === "stack" && (
        <Dialog title="PR stack" close={close}>
          {route.origin === "github" && (
            <p className="muted">Branch matches among the first 50 open PRs, not verified dependencies.</p>
          )}
          {stackError ? (
            <Fault error={stackError} />
          ) : stack ? (
            stack.map((item) => (
              <button
                className="listOption"
                key={item.number}
                aria-current={pr.number === item.number}
                onClick={() => {
                  close()
                  if (pr.number !== item.number)
                    go({ origin: route.origin, repo: route.repo, view: "pr", pr: item.number })
                }}
              >
                <State
                  value={
                    route.origin === "demo" ? (lib.demoStates.get(item.number) ?? item.state) : item.state
                  }
                />
                <span className="ellipsis">{item.title}</span>
                <span className="muted push">#{item.number}</span>
              </button>
            ))
          ) : (
            <Busy text="Finding related changes…" />
          )}
        </Dialog>
      )}
    </div>
  )
}
