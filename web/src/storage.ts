import { useSyncExternalStore } from "react"
import { z } from "zod"
import { defaults, emptyDraft, type Draft, type Prefs } from "./types"
import { form, initial, type Filter } from "./filters"
export const config = z.strictObject({
  theme: z.enum(["dark", "light"]),
  size: z.number().int().min(12).max(20),
  layout: z.enum(["Unified", "Split"]),
  tree: z.boolean(),
  wrap: z.boolean(),
  cache: z.boolean(),
  width: z.number().int().min(45).max(140),
})
const string = z.string()
const draft = z.strictObject({
  body: string,
  decision: z.enum(["Approve", "Comment", "RequestChanges"]),
  viewed: z.array(string),
  replies: z.record(string, string),
  notes: z.array(
    z.strictObject({
      source: string,
      body: string,
      staged: z.boolean(),
      anchor: z.strictObject({
        path: string,
        side: z.enum(["LEFT", "RIGHT"]),
        line: z.number().int().positive(),
        head_sha: string,
        base_sha: string,
      }),
    }),
  ),
})
export function openRecords(name: string): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(name, 1)
    request.onupgradeneeded = () => request.result.createObjectStore("records")
    request.onerror = request.onblocked = () => reject(Error("Browser storage unavailable"))
    request.onsuccess = () => resolve(request.result)
  })
}
export function read(db: IDBDatabase, key: string): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const q = db.transaction("records").objectStore("records").get(key)
    q.onsuccess = () => resolve(q.result)
    q.onerror = () => reject(q.error)
  })
}
// Compare exact bytes inside the write transaction. An unknown record, a racing
// tab, or a blocked upgrade must never silently reset a user's draft.
function write(db: IDBDatabase, key: string, expected: unknown, value: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const tx = db.transaction("records", "readwrite", { durability: "strict" })
    const store = tx.objectStore("records"),
      q = store.get(key)
    q.onsuccess = () => {
      if (q.result !== expected) tx.abort()
      else store.put(value, key)
    }
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(Error("Storage conflict or write failure"))
  })
}
type State<T> = {
  value: T
  status: "Opening" | "Ready" | "Saving" | "Saved" | "Session only" | "Conflict" | "Unreadable"
}
export class Document<T> {
  private state: State<T>
  private listeners = new Set<() => void>()
  private bytes: unknown
  private saving = false
  dirty = false
  private db?: IDBDatabase
  constructor(
    db: Promise<IDBDatabase | undefined>,
    private key: string,
    initial: T,
    schema: z.ZodType<T>,
  ) {
    this.state = { value: initial, status: "Opening" }
    db.then(async (store) => {
      if (!store) {
        this.emit(initial, "Session only")
        return
      }
      try {
        this.bytes = await read(store, key)
        let value = initial
        if (this.bytes !== undefined) {
          if (typeof this.bytes !== "string") throw Error()
          const item = z.strictObject({ v: z.literal(1), data: schema }).parse(JSON.parse(this.bytes))
          value = item.data
        }
        this.db = store
        this.emit(value, "Ready")
      } catch {
        this.emit(initial, "Unreadable")
      }
    })
  }
  get = () => this.state
  subscribe = (notify: () => void) => {
    this.listeners.add(notify)
    return () => {
      this.listeners.delete(notify)
    }
  }
  private emit(value: T, status: State<T>["status"]) {
    this.state = { value, status }
    this.listeners.forEach((f) => f())
  }
  edit = (change: Partial<T>) => {
    if (this.state.status === "Opening") return
    this.dirty = true
    this.emit({ ...this.state.value, ...change }, this.db ? "Saving" : this.state.status)
    if (this.db && !this.saving) void this.flush(this.db)
  }
  private async flush(db: IDBDatabase) {
    this.saving = true
    try {
      for (;;) {
        const value = this.state.value
        const bytes = JSON.stringify({ v: 1, data: value })
        await write(db, this.key, this.bytes, bytes)
        this.bytes = bytes
        if (value === this.state.value) {
          this.dirty = false
          this.emit(value, "Saved")
          break
        }
      }
    } catch {
      this.db = undefined
      this.emit(this.state.value, "Conflict")
    }
    this.saving = false
  }
}
export function useRecord<T>(doc: Document<T>) {
  return useSyncExternalStore(doc.subscribe, doc.get)
}
export class Library {
  demoStates = new Map<number, string>()
  resume = new Map<string, { top: number; focus: boolean; folds: number[]; activity: boolean }>()
  private db = openRecords("ght-user").catch(() => undefined)
  prefs = new Document<Prefs>(this.db, "settings", defaults, config)
  private filters = new Map<string, Document<Filter>>()
  filter(key: string) {
    let doc = this.filters.get(key)
    if (!doc) {
      doc = new Document(this.db, "filter:" + key, initial, form)
      this.filters.set(key, doc)
    }
    return doc
  }
  drafts = new Map<string, Document<Draft>>()
  review(key: string) {
    let item = this.drafts.get(key)
    if (!item) {
      item = new Document<Draft>(this.db, key, emptyDraft, draft)
      this.drafts.set(key, item)
    }
    return item
  }
  async prior(prefix: string, active: string): Promise<string[]> {
    const db = await this.db
    const keys = Array.from(this.drafts.keys())
    if (db)
      await new Promise<void>((resolve) => {
        const q = db
          .transaction("records")
          .objectStore("records")
          .getAllKeys(IDBKeyRange.bound(prefix, prefix + "\uffff"))
        q.onsuccess = () => {
          keys.push(...q.result.map(String))
          resolve()
        }
        q.onerror = () => resolve()
      })
    return [...new Set(keys)].filter((key) => key !== active && key.startsWith(prefix))
  }
}
