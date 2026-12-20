import { useEffect, useState, useRef } from "react"
import { z } from "zod"
import { Dialog, Fault } from "./common"
import { useGitHub, type GitHub } from "./github"
import { openRecords, read } from "./storage"
import { message, type PR } from "./types"

const intent = z.strictObject({
  v: z.literal(1),
  id: z.uuid(),
  head: z.string(),
  draft: z.boolean(),
})
const uncertain =
  "GitHub did not confirm the change. Check GitHub before making another change. Nothing will be retried."

async function live(github: GitHub, pr: PR, signal: AbortSignal) {
  const p = await github.get(pr.repo, "pulls/" + pr.number, signal)
  if (
    !pr.node ||
    p?.node_id !== pr.node ||
    p?.base?.repo?.full_name?.toLowerCase() !== pr.repo ||
    p.number !== pr.number ||
    p.head?.sha !== pr.head ||
    p.base.sha !== pr.base ||
    p.state !== "open" ||
    p.merged_at ||
    typeof p.draft !== "boolean"
  )
    throw Error("The PR or comparison changed. Refresh before changing its status.")
  return p.draft as boolean
}

// Caller holds the per-PR browser lock across preflight, commit and receipt.
// An interrupted write leaves a durable, non-replayable marker, not a queue.
function persist(db: IDBDatabase, key: string, value?: z.infer<typeof intent>) {
  return new Promise<void>((resolve, reject) => {
    const tx = db.transaction("records", "readwrite", { durability: "strict" })
    const store = tx.objectStore("records")
    if (value) store.add(value, key)
    else store.delete(key)
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(Error("Could not update the local status journal. Check GitHub."))
  })
}

type Check = { id: string; acknowledge?: boolean }
async function change(github: GitHub, pr: PR, check: Check | undefined, signal: AbortSignal) {
  const key = github.id + ":" + pr.node
  if (!navigator.locks || !github.id || !pr.node)
    throw Error("A live PR, GitHub access and browser storage are required.")
  return navigator.locks.request("ght-status:" + key, { ifAvailable: true }, async (lock) => {
    if (!lock) throw Error("A status change is in progress in another tab.")
    const db = await openRecords("ght-readiness")
    try {
      const raw = await read(db, key)
      const parsed = intent.optional().safeParse(raw)
      if (!parsed.success)
        throw Error("Unreadable status journal. No change sent. Check this PR on GitHub.")
      const prior = parsed.data
      if (prior && prior.id !== check?.id) return { id: prior.id }
      const draft = await live(github, pr, signal)
      signal.throwIfAborted()
      if (check || draft !== (pr.state === "Draft")) {
        if (prior && (prior.draft !== draft || prior.head !== pr.head) && !check?.acknowledge)
          return { id: prior.id, acknowledge: true, current: draft ? "draft" : "ready for review" }
        if (prior) await persist(db, key)
        return draft ? "Draft" : "Open"
      }
      const id = crypto.randomUUID()
      await persist(db, key, { v: 1, id, head: pr.head, draft: !draft })
      try {
        signal.throwIfAborted()
        const result = await github.setDraft(pr.node!, !draft, id, signal)
        await persist(db, key)
        if (result === "denied") return "denied"
        return draft ? "Open" : "Draft"
      } catch {
        return { id }
      }
    } finally {
      db.close()
    }
  })
}

export function readinessLabel(pr: PR) {
  return pr.state === "Draft" ? "Mark ready for review" : "Convert to draft"
}

export function Readiness({
  pr,
  demo,
  close,
  settings,
  done,
}: {
  pr: PR
  demo: boolean
  close: () => void
  settings: () => void
  done: (state: string, checked: boolean) => void
}) {
  const github = useGitHub()
  const [busy, wait] = useState(false)
  const [error, fail] = useState("")
  const [check, verify] = useState<Check>()
  const checkOnly = !!check
  const pending = useRef<AbortController | null>(null)
  useEffect(() => () => pending.current?.abort(), [])
  const action = readinessLabel(pr)
  async function confirm() {
    if (pending.current) return
    if (demo) return done(pr.state === "Draft" ? "Open" : "Draft", false)
    const controller = new AbortController()
    pending.current = controller
    wait(true)
    fail("")
    try {
      const result = await change(github, pr, check, controller.signal)
      if (controller.signal.aborted) return
      if (typeof result === "object") {
        verify(result)
        fail(
          "current" in result
            ? "GitHub now shows " +
                result.current +
                ". The earlier change is still uncertain. Acknowledge to clear the local warning without retrying."
            : uncertain,
        )
      } else if (result === "denied") {
        fail("GitHub denied this change. Check your repository role and Pull requests write permission.")
      } else {
        done(result, checkOnly)
      }
    } catch (e) {
      if (!controller.signal.aborted) fail(message(e))
    } finally {
      pending.current = null
      wait(false)
    }
  }
  return (
    <Dialog
      title={checkOnly ? "Check PR status" : action + "?"}
      close={() => {
        if (!busy) close()
      }}
    >
      <strong>
        {pr.repo} #{pr.number} · {pr.title}
      </strong>
      {demo ? (
        <p>Demo only. This changes the example until you reload. Nothing goes to GitHub.</p>
      ) : !github.id ? (
        <p>Connect a GitHub token with Pull requests write access to change this PR.</p>
      ) : (
        <p>
          {checkOnly
            ? "Read the current status from GitHub without sending a change."
            : "Change this PR on GitHub as @" + github.login + " at " + pr.head.slice(0, 7) + "."}{" "}
          Review drafts stay local.
        </p>
      )}
      {error && <Fault error={error} />}
      <div className="row wrap">
        <button data-focus className="bordered" onClick={close} disabled={busy}>
          Cancel <kbd>Esc</kbd>
        </button>
        {!demo && !github.id ? (
          <button
            className="primary push"
            onClick={() => {
              close()
              settings()
            }}
          >
            GitHub settings
          </button>
        ) : (
          <button className="primary push" onClick={confirm} disabled={busy}>
            {busy
              ? "Checking GitHub…"
              : check?.acknowledge
                ? "Acknowledge status"
                : checkOnly
                  ? "Check GitHub"
                  : action}
          </button>
        )}
      </div>
    </Dialog>
  )
}
