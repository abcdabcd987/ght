import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react"
import { pictures, put } from "./downloads"

// Use only the public GitHub avatar CDN and an opaque numeric identifier.
// No credential, repository, arbitrary URL parameter or referrer goes there.
function thumbnail(raw: string) {
  const match = raw.match(/^https:\/\/avatars\.githubusercontent\.com\/(u|in)\/(\d+)(?:\?[^#]*)?$/)
  if (!match) return
  const version = new URL(raw).searchParams.get("v") ?? ""
  return (
    "https://avatars.githubusercontent.com/" +
    match[1] +
    "/" +
    match[2] +
    "?s=64" +
    (/^\d+$/.test(version) ? "&v=" + version : "")
  )
}
const maxSize = 65536
async function load(url: string, cache: boolean, valid: () => boolean) {
  if (cache && "caches" in window) {
    const hit = await caches
      .open(pictures)
      .then((store) => store.match(url))
      .catch(() => undefined)
    if (hit && Date.now() - Number(hit.headers.get("x-saved")) < 86400000) {
      const blob = await hit.blob()
      if (blob.size <= maxSize && /^image\/(png|jpeg|webp|gif|avif)$/.test(blob.type)) return blob
    }
  }
  const r = await fetch(url, {
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
    cache: cache ? "default" : "no-store",
    signal: AbortSignal.timeout(10000),
  })
  const type = r.headers.get("content-type")?.split(";")[0]
  if (!r.ok || !type || !/^image\/(png|jpeg|webp|gif|avif)$/.test(type) || !r.body) return
  let size = 0
  const chunks: Uint8Array<ArrayBuffer>[] = []
  const reader = r.body.getReader()
  for (;;) {
    const { value, done } = await reader.read()
    if (done) break
    size += value.byteLength
    if (size > maxSize) {
      await reader.cancel()
      return
    }
    chunks.push(value)
  }
  const blob = new Blob(chunks, { type })
  if (cache && "caches" in window && valid())
    await put(
      pictures,
      url,
      new Response(blob, { headers: { "x-saved": String(Date.now()) } }),
      128,
      valid,
    ).catch(() => {})
  return blob
}
type Queue = Map<string, Promise<Blob | undefined>>
const Context = createContext<{ queue: Queue; cache: boolean; version: { current: number } } | null>(null)
export function useClearPhotos() {
  const { version } = useContext(Context)!
  return async () => {
    version.current++
    if ("caches" in window) await navigator.locks.request(pictures, () => caches.delete(pictures))
  }
}
export function Avatars({ children, cache }: { children: ReactNode; cache: boolean }) {
  const [queue] = useState<Queue>(() => new Map())
  const version = useRef(0)
  useEffect(
    () => () => {
      version.current++
    },
    [cache],
  )
  return <Context value={{ queue, cache, version }}>{children}</Context>
}
export function Photo({ url, children }: { url: string; children: ReactNode }) {
  const frame = useRef<HTMLSpanElement>(null)
  const { queue, cache, version } = useContext(Context)!
  const [src, set] = useState("")
  useEffect(() => {
    const key = thumbnail(url)
    if (!key) return
    let active = true,
      object = ""
    const observer = new IntersectionObserver(
      (entries) => {
        if (!active || !entries.some((e) => e.isIntersecting)) return
        observer.disconnect()
        const stamp = version.current
        const id = key + ":" + cache + ":" + stamp
        let request = queue.get(id)
        if (!request) {
          request = load(key, cache, () => stamp === version.current)
            .catch(() => undefined)
            .finally(() => queue.delete(id))
          queue.set(id, request)
        }
        void request.then((blob) => {
          if (active && blob) {
            object = URL.createObjectURL(blob)
            set(object)
          }
        })
      },
      { rootMargin: "80px" },
    )
    observer.observe(frame.current!)
    return () => {
      active = false
      observer.disconnect()
      if (object) URL.revokeObjectURL(object)
    }
  }, [url, cache, queue, version])
  return (
    <span className="avatar photo" ref={frame} aria-hidden>
      {src ? <img className="avatar" alt="" src={src} onError={() => set("")} /> : children}
    </span>
  )
}
