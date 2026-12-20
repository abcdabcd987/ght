import { useEffect, useEffectEvent, useRef, useState } from "react"
import { KeyRound } from "lucide-react"
import { account, client, identify, type Account, type GitHub } from "./github"
import { openRecords, read } from "./storage"
import { Fault } from "./common"
import { message } from "./types"

export type Access = { github: GitHub; saved?: string; unreadable?: boolean }
export type AccessProps = { access: Access; changeAccess: (next: Access) => void }
const vault = "ght-github"
const entry = "account"
function version(record: unknown) {
  if (record && typeof record === "object" && "id" in record && typeof record.id === "string")
    return record.id
}

// Separate from settings, review records and exports. A non-exportable key
// protects against accidental plaintext disclosure, not scripts on this origin.
export async function restoreAccess(): Promise<Access> {
  const db = await openRecords(vault).catch(() => undefined)
  if (!db) return { github: client() }
  let observed: string | undefined
  try {
    const record = await read(db, entry)
    if (record === undefined) return { github: client() }
    observed = version(record)
    const { v, key, iv, data } = record as {
      v: number
      key: CryptoKey
      iv: Uint8Array<ArrayBuffer>
      data: ArrayBuffer
    }
    if (v !== 1 || !observed) throw Error()
    const plain = await crypto.subtle.decrypt({ name: "AES-GCM", iv }, key, data)
    const user = account.parse(JSON.parse(new TextDecoder().decode(plain)))
    return { github: client(user, { key, scope: observed }), saved: observed }
  } catch {
    return { github: client(), unreadable: true, saved: observed }
  } finally {
    db.close()
  }
}

async function save(user: Account, signal: AbortSignal) {
  const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, [
    "encrypt",
    "decrypt",
  ])
  const iv = crypto.getRandomValues(new Uint8Array(12))
  const data = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv },
    key,
    new TextEncoder().encode(JSON.stringify(user)),
  )
  const id = crypto.randomUUID()
  const db = await openRecords(vault)
  try {
    signal.throwIfAborted()
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("records", "readwrite", { durability: "strict" })
      // add, not put: never replace a newer or unreadable credential.
      tx.objectStore("records").add({ v: 1, id, key, iv, data }, entry)
      tx.oncomplete = () => resolve()
      tx.onabort = () => reject(Error())
    })
    return { scope: id, key }
  } finally {
    db.close()
  }
}

async function remove(access: Access) {
  if (!access.saved && !access.unreadable) return
  const db = await openRecords(vault)
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("records", "readwrite", { durability: "strict" })
      const store = tx.objectStore("records")
      const current = store.get(entry)
      current.onsuccess = () => {
        if (current.result === undefined) return
        if (version(current.result) !== access.saved) tx.abort()
        else store.delete(entry)
      }
      tx.oncomplete = () => resolve()
      tx.onabort = () => reject(Error())
    })
  } finally {
    db.close()
  }
  if (typeof BroadcastChannel !== "undefined") {
    const channel = new BroadcastChannel(vault)
    channel.postMessage(access.saved)
    channel.close()
  }
}

export function useForget({ access, changeAccess }: AccessProps) {
  const forget = useEffectEvent(() => changeAccess({ github: client() }))
  useEffect(() => {
    if (!access.saved) return
    let active = true
    const channel = typeof BroadcastChannel !== "undefined" ? new BroadcastChannel(vault) : undefined
    if (channel)
      channel.onmessage = (e) => {
        if (active && e.data === access.saved) forget()
      }
    async function check() {
      if (document.hidden) return
      const db = await openRecords(vault).catch(() => undefined)
      try {
        const current = db && (await read(db, entry).catch(() => undefined))
        if (active && version(current) !== access.saved) forget()
      } finally {
        db?.close()
      }
    }
    void check()
    window.addEventListener("pageshow", check)
    document.addEventListener("visibilitychange", check)
    return () => {
      active = false
      channel?.close()
      window.removeEventListener("pageshow", check)
      document.removeEventListener("visibilitychange", check)
    }
  }, [access.saved])
}

export function TokenPanel({ access, changeAccess }: AccessProps) {
  const [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [remember, keep] = useState(true)
  const input = useRef<HTMLInputElement>(null)
  const [controller] = useState(() => new AbortController())
  useEffect(() => () => controller.abort(), [controller])
  const login = access.github.login
  async function connect() {
    const token = input.current!.value.trim()
    input.current!.value = ""
    wait(true)
    fail("")
    try {
      const user = await identify(token, controller.signal)
      controller.signal.throwIfAborted()
      const saved = remember
        ? await save(user, controller.signal).catch(() => {
            throw Error(
              "Could not save locally. Reload to check for another saved token, or uncheck Save to use this tab only.",
            )
          })
        : undefined
      changeAccess({ github: client(user, saved), saved: saved?.scope })
    } catch (e) {
      if (!controller.signal.aborted) fail(message(e))
    } finally {
      wait(false)
    }
  }
  async function forget() {
    wait(true)
    fail("")
    try {
      await remove(access)
      changeAccess({ github: client() })
    } catch {
      fail("Could not remove the saved token. Reload and try again.")
    } finally {
      wait(false)
    }
  }
  return (
    <section className="tokenPanel" aria-label="GitHub access">
      <div className="row">
        <KeyRound />
        <strong>GitHub token</strong>
        {login && (
          <span className="push muted" role="status">
            @{login} · {access.saved ? "Saved locally" : "This tab only"}
          </span>
        )}
      </div>
      {login || access.unreadable ? (
        <>
          {access.unreadable && (
            <Fault error="Saved token unreadable. Remove it explicitly before saving another." />
          )}
          <div className="row wrap">
            <button className="bordered" disabled={busy} onClick={forget}>
              Remove token
            </button>
            <span className="muted">Keeps local drafts. Does not revoke on GitHub.</span>
          </div>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            void connect()
          }}
        >
          <div className="row">
            <input
              aria-label="GitHub personal access token"
              ref={input}
              type="password"
              placeholder="Personal access token"
              required
              autoComplete="off"
              autoCapitalize="none"
              spellCheck={false}
              disabled={busy}
            />
            <button className="primary" disabled={busy}>
              {busy ? "Checking…" : remember ? "Save token" : "Use token"}
            </button>
          </div>
          <label className="row">
            <input
              type="checkbox"
              checked={remember}
              disabled={busy}
              onChange={(e) => keep(e.target.checked)}
            />
            Save in this browser
          </label>
          <p className="muted">
            Use read-only access for browsing. Changing PR status requires Pull requests write access. Only
            GitHub’s API receives the token.
            {remember &&
              " Scripts on this origin can use a saved token. Trust all sites on this host or use a dedicated local build."}
          </p>
        </form>
      )}
      {error && <Fault error={error} />}
    </section>
  )
}
