import { useRef, useState } from "react"
import { Download, Check, X, MessageSquare, CornerDownRight } from "lucide-react"
import { Dialog, Fault, age, Avatar, MarkdownText } from "./common"
import { type Document, useRecord } from "./storage"
import { type Draft, type PR, type Note, type Activity, download, message } from "./types"
import type { Reader } from "./core"
type ReviewProps = {
  doc: Document<Draft>
  pr: PR
  reader: Reader
  close: () => void
  isDemo: boolean
  older: () => Promise<void>
}
export function Finish({ doc, pr, reader, close, isDemo, older }: ReviewProps) {
  const { value: d, status } = useRecord(doc)
  const [error, fail] = useState("")
  const staged = d.notes.filter((n) => n.staged)
  async function prepare() {
    const proposal = {
      head: pr.head,
      base: pr.base,
      decision: d.decision,
      body: d.body,
      comments: staged.map((n) => [n.anchor, n.body]),
    }
    try {
      await reader.call("check", proposal)
      if (doc.get().value !== d) throw Error("The review changed. Inspect it before exporting.")
      const data = { version: 1, repo: pr.repo, number: pr.number, ...proposal }
      if (new Blob([JSON.stringify(data, null, 2)]).size > 2097152)
        throw Error("Review exceeds the native import limit. Export a backup instead.")
      download("review-" + pr.number + ".json", data)
    } catch (e) {
      fail(message(e))
    }
  }
  return (
    <Dialog title="Finish your review" close={close}>
      <div className="muted" role="status">
        {pr.repo} #{pr.number} · {pr.head.slice(0, 8)} · {status}
      </div>
      <textarea
        data-focus
        placeholder="Leave an overall review…"
        value={d.body}
        rows={5}
        onChange={(e) => doc.edit({ body: e.target.value })}
      />
      <div className="decisions">
        {(["Comment", "Approve", "RequestChanges"] as const).map((v) => (
          <label key={v}>
            <input
              type="radio"
              name="review-decision"
              value={v}
              checked={d.decision === v}
              onChange={() => doc.edit({ decision: v })}
            />
            {v === "RequestChanges" ? "Request changes" : v}
          </label>
        ))}
      </div>
      {d.notes.length > 0 && (
        <div className="notes">
          <strong>
            {staged.length} of {d.notes.length} inline comments staged
          </strong>
          {d.notes.map((n, i) => (
            <label key={i}>
              <input
                type="checkbox"
                checked={n.staged}
                disabled={!n.body.trim()}
                onChange={() =>
                  doc.edit({ notes: d.notes.map((a) => (a === n ? { ...a, staged: !a.staged } : a)) })
                }
              />
              <span>
                <code>
                  {n.anchor.path}:{n.anchor.line} · {n.anchor.side}
                </code>
                <br />
                {n.body || "(No message)"}
              </span>
            </label>
          ))}
        </div>
      )}
      <p className="muted">
        {isDemo ? "Example only. " : ""}Export includes the review message, decision and staged lines.
        Replies and unstaged notes stay in your backup. Nothing is posted to GitHub.
      </p>
      {!isDemo && (
        <code className="hint">
          ght {pr.repo} --pr {pr.number} --import-web-review review-{pr.number}.json
        </code>
      )}
      {error && <Fault error={error} />}
      <div className="row wrap">
        <button
          className="bordered"
          onClick={() =>
            download("ght-backup-" + pr.number + ".json", {
              version: 1,
              repo: pr.repo,
              number: pr.number,
              head: pr.head,
              base: pr.base,
              draft: d,
            })
          }
        >
          Save backup
        </button>
        <button onClick={() => older().catch((e) => fail(message(e)))}>Older drafts</button>
        <button className="primary push" onClick={prepare}>
          <Download />
          Export review
        </button>
      </div>
    </Dialog>
  )
}
export function Inline({
  note,
  doc,
  edit,
  done,
  onEdit,
}: {
  note: Note
  doc: Document<Draft>
  edit: boolean
  done: () => void
  onEdit: () => void
}) {
  const { value: d, status } = useRecord(doc)
  function change(p: Partial<Note>) {
    doc.edit({ notes: d.notes.map((n) => (n === note ? { ...n, ...p } : n)) })
  }
  return (
    <div
      className="inlineDraft"
      tabIndex={edit ? undefined : 0}
      onKeyDown={(e) => {
        if (!edit && e.target === e.currentTarget && e.key === "Enter") {
          e.preventDefault()
          onEdit()
        }
      }}
    >
      <div className="row">
        <MessageSquare />
        <strong>{note.staged ? "Staged" : "Draft"}</strong>
        <code>
          {note.anchor.side} · {note.anchor.line}
        </code>
        <span className="muted push">{status}</span>
        {edit ? (
          <button aria-label="Close editor" onClick={done}>
            <X />
          </button>
        ) : (
          <button onClick={onEdit}>
            Edit <kbd className="contextKey">Enter</kbd>
          </button>
        )}
      </div>
      {edit ? (
        <>
          <textarea
            data-editor={JSON.stringify([note.anchor.path, note.anchor.side, note.anchor.line])}
            rows={3}
            placeholder="Write an inline comment…"
            value={note.body}
            onKeyDown={(e) => {
              if (e.key === "Escape" && !e.nativeEvent.isComposing) {
                e.preventDefault()
                done()
              }
            }}
            onChange={(e) => change({ body: e.target.value, staged: false })}
          />
          <div className="row">
            <button
              onClick={() => {
                if (!note.body || confirm("Delete this local comment?")) {
                  doc.edit({ notes: d.notes.filter((n) => n !== note) })
                  done()
                }
              }}
            >
              Delete
            </button>
            <button className="push" onClick={done}>
              Keep draft <kbd>Esc</kbd>
            </button>
            <button
              className="primary"
              disabled={!note.body.trim()}
              onClick={() => {
                change({ staged: !note.staged })
                done()
              }}
            >
              <Check />
              {note.staged ? "Unstage" : "Stage comment"}
            </button>
          </div>
        </>
      ) : (
        <MarkdownText text={note.body || "(No message)"} />
      )}
    </div>
  )
}
// Both outlines must use the same thread order and exact message target.
export function discussion(activity: Activity[]) {
  const roots = new Map(
    activity.flatMap((a, i) => (a.kind === "inline" && a.id && !a.parent ? [[a.id, i] as const] : [])),
  )
  const children = new Map<number, number[]>()
  const top: number[] = []
  activity.forEach((a, i) => {
    const root = a.parent ? roots.get(a.parent) : undefined
    if (root === undefined) top.push(i)
    else {
      const group = children.get(root) ?? []
      group.push(i)
      children.set(root, group)
    }
  })
  return top.flatMap((i) => [
    { item: activity[i], index: i, nested: false },
    ...(children.get(i) ?? []).map((index) => ({ item: activity[index], index, nested: true })),
  ])
}
export type Messages = ReturnType<typeof discussion>
export function Conversation({ messages, doc }: { messages: Messages; doc: Document<Draft> }) {
  const { value: d } = useRecord(doc)
  return (
    <section className="activity">
      <div>
        {messages.map(({ item, index, nested }) => (
          <div key={item.identity ?? index} data-message={index} className={nested ? "nested" : ""}>
            <Reply a={item} doc={doc} />
          </div>
        ))}
      </div>
      <textarea
        rows={3}
        placeholder="Add a conversation note (local only)…"
        value={d.replies.general ?? ""}
        onChange={(e) => doc.edit({ replies: { ...d.replies, general: e.target.value } })}
      />
    </section>
  )
}
export function Reply({ a, doc }: { a: Activity; doc: Document<Draft> }) {
  const { value: d } = useRecord(doc)
  const key = "reply:" + (a.identity ?? JSON.stringify([a.kind, a.author, a.body]))
  const [edit, set] = useState(false)
  const input = useRef<HTMLTextAreaElement>(null)
  function reply() {
    set(true)
    requestAnimationFrame(() => input.current?.focus())
  }
  return (
    <div
      className="reply"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.target === e.currentTarget && e.key === "Enter") {
          e.preventDefault()
          reply()
        }
      }}
    >
      <div className="row wrap">
        <Avatar login={a.author} url={a.avatar} />
        <strong>{a.author}</strong>
        <span className="muted">
          {a.kind} {a.path && a.path + ":" + (a.line ?? "?")} · {age(a.date)}
        </span>
        <button className="push" onClick={reply}>
          <CornerDownRight />
          <span>Reply</span> <kbd className="contextKey">Enter</kbd>
        </button>
      </div>
      <MarkdownText text={a.body || "(No message)"} />
      {(edit || d.replies[key]) && (
        <textarea
          ref={input}
          rows={2}
          onKeyDown={(e) => {
            if (e.key === "Escape" && !e.nativeEvent.isComposing) {
              e.preventDefault()
              e.currentTarget.closest<HTMLElement>(".reply")?.focus({ preventScroll: true })
              set(false)
            }
          }}
          placeholder="Reply draft (local only)…"
          value={d.replies[key] ?? ""}
          onChange={(e) => doc.edit({ replies: { ...d.replies, [key]: e.target.value } })}
        />
      )}
    </div>
  )
}
