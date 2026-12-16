import { Fragment, useEffect, useState } from "react"
import { Plus } from "lucide-react"
import type { Line, Prefs, FileInfo, Draft, Note, PR } from "./types"
import { message } from "./types"
import { Inline, Reply } from "./review"
import { type Document, useRecord } from "./storage"
import { Busy, Fault } from "./common"
import { recover } from "./objects"
import { useGitHub } from "./github"
import type { Reader } from "./core"
export const chunk = 64
export type Cursor = { file: number; row: number; left: boolean }
export const noteKey = (n: Note) => JSON.stringify([n.anchor.path, n.anchor.side, n.anchor.line])
type Props = {
  reader: Reader
  pr: PR
  doc: Document<Draft>
  idx: number
  file: FileInfo
  start: number
  pendingHeight: number
  prefs: Prefs
  cursor?: Cursor
  choose: (c: Cursor) => void
  comment: (c: Cursor, line: Line) => void
  edit: string
  setEdit: (key: string) => void
  jump?: number
  arrived: () => void
}
function pairs(lines: Line[]): [Line | undefined, Line | undefined][] {
  const rows: [Line | undefined, Line | undefined][] = []
  for (let i = 0; i < lines.length;) {
    const line = lines[i]
    if (line.kind === "Removed" || line.kind === "Added") {
      const a: Line[] = [],
        b: Line[] = []
      while (lines[i]?.kind === "Removed") a.push(lines[i++])
      while (lines[i]?.kind === "Added") b.push(lines[i++])
      for (let j = 0; j < Math.max(a.length, b.length); j++) rows.push([a[j], b[j]])
    } else {
      rows.push([line, line])
      i++
    }
  }
  return rows
}
export function Lines({
  reader,
  pr,
  doc,
  idx,
  file,
  start,
  pendingHeight,
  prefs,
  cursor,
  choose,
  comment,
  edit,
  setEdit,
  jump,
  arrived,
}: Props) {
  const { value: d } = useRecord(doc)
  const [lines, put] = useState<Line[]>(),
    [error, fail] = useState("")
  useEffect(() => {
    let live = true
    reader
      .call("rows", idx, start, chunk, false)
      .then((plain) => {
        if (!live) return
        put(plain)
        reader
          .call("rows", idx, start, chunk, true)
          .then((colored) => {
            if (live && !window.getSelection()?.toString()) put(colored)
          })
          .catch(() => {})
      })
      .catch((e) => {
        if (live) fail(message(e))
      })
    return () => {
      live = false
    }
  }, [reader, idx, start])
  useEffect(() => {
    if (lines && jump !== undefined && jump >= start && jump < start + lines.length) {
      const node = document.querySelector('[data-row="' + idx + "-" + jump + '"]')
      if (node) {
        node.scrollIntoView({ block: "nearest" })
        arrived()
      }
    }
  }, [lines, jump, start, idx, arrived])
  if (error) return <Fault error={error} />
  if (!lines)
    return (
      <div style={{ height: pendingHeight }}>
        <Busy text="Reading lines…" />
      </div>
    )
  const split = prefs.layout === "Split"
  const inline = d.notes.filter((n) => n.anchor.path === file.filename)
  const comments = pr.activity.filter((a) => a.path === file.filename && a.commit === pr.head && a.line)
  function cell(line: Line | undefined, left: boolean) {
    if (!line) return <div className="cell void" />
    const side = split ? left : !line.new_line
    const c = { file: idx, row: line.index, left: side }
    const selected =
      cursor?.file === idx &&
      cursor.row === line.index &&
      (!split || line.kind !== "Context" || cursor.left === left)
    return (
      <div
        data-row={idx + "-" + line.index}
        className={"cell " + line.kind + (selected ? " selected" : "")}
        onClick={() => {
          if (!window.getSelection()?.toString()) choose(c)
        }}
      >
        <span className="gutter">
          {(!split || left) && <span>{line.old_line}</span>}
          {(!split || !left) && <span>{line.new_line}</span>}
        </span>
        <span className="sign">{line.text[0]}</span>
        {line.html !== undefined ? (
          <span className="source" dangerouslySetInnerHTML={{ __html: line.html }} />
        ) : (
          <span className="source">{line.text.slice(1)}</span>
        )}
        {(side ? line.left : line.right) && (
          <button
            className="plus"
            title={"Comment on " + (side ? "left " : "right ") + (side ? line.old_line : line.new_line)}
            onClick={(e) => {
              e.stopPropagation()
              comment(c, line)
            }}
          >
            <Plus />
            {selected && <kbd>c</kbd>}
          </button>
        )}
      </div>
    )
  }
  const rows = split ? pairs(lines) : lines.map((l) => [l, undefined] as const)
  return (
    <div className={"lines " + (split ? "split " : "") + (prefs.wrap ? "wrapped" : "")}>
      {rows.map(([a, b]) => {
        const l = a ?? b!
        const has = (side?: string, n?: number) =>
          side === "LEFT" ? n === a?.old_line : n === (split ? b : a)?.new_line
        return (
          <Fragment key={l.index}>
            {l.kind === "Hunk" || l.kind === "Meta" ? (
              <div
                data-row={idx + "-" + l.index}
                className={"hunk " + (cursor?.file === idx && cursor.row === l.index ? "selected" : "")}
              >
                {l.text}
              </div>
            ) : (
              <div className="sourceRow">
                {cell(a, true)}
                {split && cell(b, false)}
              </div>
            )}
            {comments
              .filter((t) => has(t.side, t.line))
              .map((t) => (
                <Reply a={t} doc={doc} key={t.id} />
              ))}
            {inline
              .filter((n) => has(n.anchor.side, n.anchor.line))
              .map((n) => (
                <Inline
                  key={noteKey(n)}
                  note={n}
                  doc={doc}
                  edit={edit === noteKey(n)}
                  onEdit={() => setEdit(noteKey(n))}
                  done={() => setEdit("")}
                />
              ))}
          </Fragment>
        )
      })}
    </div>
  )
}
export function Missing({
  file,
  pr,
  reader,
  cache,
  remote,
}: {
  file: FileInfo
  pr: PR
  reader: Reader
  cache: boolean
  remote: boolean
}) {
  const github = useGitHub()
  const [diff, set] = useState<string>(),
    [reason, fail] = useState("")
  const allowed = remote && (file.status !== "renamed" || !!(file.additions + file.deletions))
  useEffect(() => {
    if (!allowed) return
    set(undefined)
    fail("")
    const ctrl = new AbortController()
    recover(github, pr, file, reader, ctrl.signal, cache)
      .then((value) => {
        if (!ctrl.signal.aborted) set(value)
      })
      .catch((e) => {
        if (!ctrl.signal.aborted) fail(message(e))
      })
    return () => ctrl.abort()
  }, [file, reader, allowed, cache, pr.head, pr.base, github])
  if (diff !== undefined)
    return (
      <>
        <div className="warning">Reconstructed from Git blobs · read-only · not a GitHub review anchor</div>
        <pre className="plain">{diff || "No textual difference in the recovered blobs."}</pre>
      </>
    )
  return (
    <>
      <div className="warning">
        {file.notice} {reason}
      </div>
      {allowed && !reason && <Busy text="Comparing Git objects…" />}
    </>
  )
}
