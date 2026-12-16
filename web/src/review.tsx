import { useState } from "react"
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
    <div className="inlineDraft">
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
          <button onClick={onEdit}>Edit</button>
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
              Keep draft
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
export function Conversation({ pr, doc }: { pr: PR; doc: Document<Draft> }) {
  const { value: d } = useRecord(doc)
  return (
    <section className="activity">
      <div>
        {pr.activity
          .filter((a) => !a.parent || !pr.activity.some((t) => t.kind === "inline" && t.id === a.parent))
          .map((a, i) => (
            <div key={a.identity ?? i}>
              <Reply a={a} doc={doc} />
              {a.kind === "inline" &&
                a.id &&
                pr.activity
                  .filter((t) => t.parent === a.id)
                  .map((t) => (
                    <div key={t.identity} style={{ marginLeft: 24 }}>
                      <Reply a={t} doc={doc} />
                    </div>
                  ))}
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
  return (
    <div className="reply">
      <div className="row wrap">
        <Avatar login={a.author} />
        <strong>{a.author}</strong>
        <span className="muted">
          {a.kind} {a.path && a.path + ":" + (a.line ?? "?")} · {age(a.date)}
        </span>
        <button className="push" onClick={() => set(!edit)}>
          <CornerDownRight />
          Reply
        </button>
      </div>
      <MarkdownText text={a.body || "(No message)"} />
      {(edit || d.replies[key]) && (
        <textarea
          rows={2}
          placeholder="Reply draft (local only)…"
          value={d.replies[key] ?? ""}
          onChange={(e) => doc.edit({ replies: { ...d.replies, [key]: e.target.value } })}
        />
      )}
    </div>
  )
}
