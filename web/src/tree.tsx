import { useMemo, useState } from "react"
import {
  Check,
  ChevronsDownUp,
  ChevronsUpDown,
  ChevronDown,
  Folder,
  FolderOpen,
  List,
  ListTree,
  Search,
  X,
  FileCode2,
  FileText,
  MessageSquareText,
  Settings2,
} from "lucide-react"
import type { FileInfo, Prefs } from "./types"
import type { Messages } from "./review"
import { age, Avatar } from "./common"
type FolderNode = { dirs: Map<string, FolderNode>; items: number[] }
const folder = (): FolderNode => ({ dirs: new Map(), items: [] })
export function Counts({ additions, deletions }: Pick<FileInfo, "additions" | "deletions">) {
  return (
    <span className="stats">
      <b>+{additions}</b>
      <b>−{deletions}</b>
    </span>
  )
}
function hierarchy(files: FileInfo[], filter: string, tree: boolean) {
  const root = folder()
  files.forEach((file, i) => {
    if (!file.filename.toLowerCase().includes(filter.toLowerCase())) return
    let parent = root
    if (tree)
      for (const name of file.filename.split("/").slice(0, -1)) {
        if (!parent.dirs.has(name)) parent.dirs.set(name, folder())
        parent = parent.dirs.get(name)!
      }
    parent.items.push(i)
  })
  // Fold and render the same visible paths, including single-child chains.
  function compact(parent: FolderNode) {
    const dirs = new Map<string, FolderNode>()
    for (let [name, node] of parent.dirs) {
      while (node.dirs.size === 1 && !node.items.length) {
        const [child, sub] = node.dirs.entries().next().value!
        name += "/" + child
        node = sub
      }
      dirs.set(name, node)
      compact(node)
    }
    parent.dirs = dirs
  }
  compact(root)
  return root
}
export function FileIcon({ name }: { name: string }) {
  if (name.endsWith(".rs"))
    return (
      <svg viewBox="0 0 24 24" className="rust" fill="none" stroke="currentColor">
        <circle cx="12" cy="12" r="8.5" strokeWidth="2" />
        <circle cx="12" cy="12" r="10" strokeDasharray="2 2" strokeWidth="3" />
        <path d="M9 17V7.8h4.2a2.6 2.6 0 0 1 0 5.2H9m4 0 3 4" strokeWidth="2.2" />
      </svg>
    )
  if (name.endsWith(".toml")) return <Settings2 className="yellow" />
  if (name.endsWith(".md")) return <FileText className="blue" />
  return <FileCode2 className="blue" />
}
export function Toggle({ value, toggle, label }: { value: boolean; toggle: () => void; label: string }) {
  return (
    <button
      title={label}
      role="checkbox"
      aria-label={label}
      aria-checked={value}
      className={"tick " + (value ? "checked" : "")}
      onClick={toggle}
    >
      {value && <Check />}
    </button>
  )
}
type Props = {
  files: FileInfo[]
  total: number
  totals: number[]
  active: number
  select: (i: number) => void
  toggle: (path: string) => void
  seen: string[]
  prefs: Prefs
  update: (p: Partial<Prefs>) => void
  close: () => void
  filter: React.RefObject<HTMLInputElement | null>
  messages: Messages
  loading: boolean
  intro: (index?: number) => void
  readingIntro: boolean
}
export function Tree({
  files,
  total,
  totals,
  active,
  select,
  toggle,
  seen,
  prefs,
  update,
  close,
  filter,
  messages,
  intro,
  readingIntro,
  loading,
}: Props) {
  const [query, setQuery] = useState("")
  const [showMessages, show] = useState(true)
  // Searching reveals matches without changing the unfiltered tree's folds.
  const [saved, setSaved] = useState<string[]>([])
  const [filtered, setFiltered] = useState<string[]>([])
  const folds = query ? filtered : saved
  const fold = query ? setFiltered : setSaved
  function change(value: string) {
    setQuery(value)
    setFiltered([])
  }
  const root = useMemo(() => hierarchy(files, query, prefs.tree), [files, query, prefs.tree])
  function rows(folder: FolderNode, depth = 0, path = ""): React.ReactNode {
    return (
      <div className="treeLevel" style={{ "--depth": depth } as React.CSSProperties}>
        {[...folder.dirs].map(([name, node]) => {
          const key = path ? path + "/" + name : name,
            hidden = folds.includes(key)
          const Icon = hidden ? Folder : FolderOpen
          return (
            <div className="branch" key={key + "/"}>
              <button
                className="folder"
                title={key + "/"}
                aria-expanded={!hidden}
                onClick={() => fold(hidden ? folds.filter((k) => k !== key) : [...folds, key])}
              >
                <ChevronDown className={hidden ? "right" : ""} />
                <Icon />
                <span className="ellipsis">{name}</span>
              </button>
              {!hidden && rows(node, depth + 1, key)}
            </div>
          )
        })}
        {folder.items.map((i) => {
          const f = files[i],
            path = f.filename,
            viewed = seen.includes(path),
            letter =
              (
                { removed: "D", renamed: "R", added: "A", modified: "M", changed: "M" } as Record<
                  string,
                  string
                >
              )[f.status] ?? "?"
          return (
            <div
              key={path}
              className={"fileRow " + (active === i ? "active " : "") + (viewed ? "viewed" : "")}
              data-file={i}
            >
              <button title={path} onClick={() => select(i)}>
                <FileIcon name={path} />
                <span className="filename">{prefs.tree ? path.split("/").pop() : path}</span>
                <Counts additions={f.additions} deletions={f.deletions} />
                <b className={"letter " + letter}>{letter}</b>
              </button>
              <Toggle label={"Mark " + path + " viewed"} value={viewed} toggle={() => toggle(path)} />
            </div>
          )
        })}
      </div>
    )
  }
  const progress = seen.filter((x) => files.some((f) => f.filename === x)).length
  return (
    <aside className="tree">
      <div className="descriptionLink row">
        <button onClick={() => intro()} aria-current={readingIntro} aria-label="PR description">
          <FileText /> PR description <kbd className="push">Home</kbd>
        </button>
        <button className="icon mobile" aria-label="Close files" onClick={close}>
          <X />
        </button>
      </div>
      <div className="treeTitle row">
        <strong>Changed files</strong>
        <button
          className="icon push"
          title={prefs.tree ? "Flat list" : "File tree"}
          onClick={() => update({ tree: !prefs.tree })}
        >
          {prefs.tree ? <List /> : <ListTree />}
        </button>
        {prefs.tree && (
          <button
            className="icon"
            title={folds.length ? "Expand directories" : "Collapse directories"}
            disabled={!root.dirs.size}
            onClick={() => fold(folds.length ? [] : [...root.dirs.keys()])}
          >
            {folds.length ? <ChevronsUpDown /> : <ChevronsDownUp />}
          </button>
        )}
      </div>
      <div className="treeTotals row">
        <span>
          {files.length !== total
            ? files.length + " of " + total + " files"
            : files.length === 1
              ? "1 file"
              : files.length + " files"}
        </span>
        <Counts additions={totals[0]} deletions={totals[1]} />
      </div>
      <div className="field">
        <Search />
        <input
          placeholder="Filter files…"
          aria-label="Filter files"
          value={query}
          ref={filter}
          onChange={(e) => change(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") change("")
          }}
        />
        {query ? (
          <button aria-label="Clear filter" onClick={() => change("")}>
            <X />
          </button>
        ) : (
          <kbd>f</kbd>
        )}
      </div>
      <div className={prefs.tree ? "treeList" : "treeList flat"}>
        {rows(root)}
        {!root.dirs.size && !root.items.length && <p className="muted">No matching files</p>}
      </div>
      <div className="commentNav">
        <button className="commentsTitle" aria-expanded={showMessages} onClick={() => show(!showMessages)}>
          <MessageSquareText /> Comments
          {messages.length > 0 && <span className="muted">{messages.length}</span>}
          <ChevronDown className={showMessages ? "push" : "push right"} />
        </button>
        {showMessages && (
          <div className="previews">
            {messages.map(({ item, index, nested }) => (
              <button
                className={nested ? "preview nested" : "preview"}
                key={item.identity ?? index}
                onClick={() => intro(index)}
              >
                <span className="row">
                  {item.avatar && <Avatar login={item.author} url={item.avatar} />}
                  <strong className="ellipsis">{item.author}</strong>
                  <span className="ellipsis">
                    {item.path ? item.path + ":" + (item.line ?? "?") : item.kind}
                  </span>
                  <time className="push">{age(item.date)}</time>
                </span>
                <span className="ellipsis">{item.body.trim() || "(No message)"}</span>
              </button>
            ))}
            {!messages.length && (
              <p className="muted">{loading ? "Loading comments…" : "No comments loaded"}</p>
            )}
          </div>
        )}
      </div>
      <div className="progress">
        <div className="row">
          <span>Review progress</span>
          <span className="push">
            {progress} / {files.length}
          </span>
        </div>
        <div className="meter">
          <div style={{ width: (files.length ? (progress * 100) / files.length : 0) + "%" }} />
        </div>
      </div>
    </aside>
  )
}
