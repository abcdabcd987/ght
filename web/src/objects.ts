import type { GitHub } from "./github"
import { z } from "zod"
import type { PR, RemoteFile } from "./types"
import type { Reader } from "./core"
// Public Git blobs, never drafts. Verify the Git object identity on both cache
// hits and misses. Only complete files are published by close().
export async function cacheDir() {
  const root = await navigator.storage.getDirectory()
  return root.getDirectoryHandle("ght-public-blobs", { create: true })
}
export async function clearBlobs() {
  const root = await navigator.storage.getDirectory()
  await navigator.locks.request("ght-objects", async () => {
    for (const path of ["ght-public-blobs", "ght-last-public-v1.json"])
      await root.removeEntry(path, { recursive: true }).catch((e) => {
        if (e.name !== "NotFoundError") throw e
      })
  })
}
async function verify(bytes: Uint8Array<ArrayBuffer>, id: string) {
  const header = new TextEncoder().encode("blob " + bytes.length + "\0")
  const data = new Uint8Array(header.length + bytes.length)
  data.set(header)
  data.set(bytes, header.length)
  const hash = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-1", data)), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("")
  if (hash !== id) throw Error("Blob identity mismatch")
  if (bytes.includes(0)) throw Error("Binary content is not displayed.")
  return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes)
}
async function retain(dir: FileSystemDirectoryHandle, id: string, data: Uint8Array<ArrayBuffer>) {
  await navigator.locks.request("ght-objects", async () => {
    let size = 0
    for await (const entry of dir.values()) {
      if (entry.kind === "file") size += (await (entry as FileSystemFileHandle).getFile()).size
      if (size + data.length > 32 * 1024 * 1024) return
    }
    const handle = await dir.getFileHandle(id, { create: true })
    const out = await handle.createWritable()
    await out.write(data)
    await out.close()
  })
}
export async function blob(github: GitHub, repo: string, id: string, signal: AbortSignal, cache: boolean) {
  if (!/^[a-f0-9]{40}$/.test(id)) throw Error("Not a Git object")
  const dir = cache && !github.id ? await cacheDir().catch(() => undefined) : undefined
  if (dir)
    try {
      const f = await (await dir.getFileHandle(id)).getFile()
      if (f.size <= 1048576) return await verify(new Uint8Array(await f.arrayBuffer()), id)
    } catch {
      /* Missing, truncated or evicted. Use the foreground transport. */
    }
  const data = z
    .object({ encoding: z.literal("base64"), size: z.number().max(1048576), content: z.string() })
    .parse(await github.get(repo, "git/blobs/" + id, signal, 1600000))
  const raw = Uint8Array.from(atob(data.content), (c) => c.charCodeAt(0))
  if (raw.length !== data.size) throw Error("Incomplete blob")
  const text = await verify(raw, id)
  if (dir && !signal.aborted) void retain(dir, id, raw).catch(() => {})
  return text
}
export function pathOf(path: string) {
  if (path.split("/").some((x) => x === "." || x === ".." || !x)) throw Error("Invalid file path")
  return path.split("/").map(encodeURIComponent).join("/")
}
export async function recover(
  github: GitHub,
  pr: PR,
  file: RemoteFile,
  reader: Reader,
  signal: AbortSignal,
  cache: boolean,
) {
  const { repo, base, head } = pr
  const { get } = github
  const read = async (ref: string, path: string) => {
    const info = z
      .object({
        type: z.literal("file"),
        path: z.literal(path),
        sha: z.string(),
        size: z.number().max(1048576),
      })
      .parse(await get(repo, "contents/" + pathOf(path) + "?ref=" + ref, signal, 1700000))
    return blob(github, repo, info.sha, signal, cache)
  }
  async function old() {
    if (file.status === "added") return ""
    const compare = await get(repo, "compare/" + base + "..." + head + "?per_page=1", signal)
    const merge = z
      .string()
      .regex(/^[0-9a-f]{40}$/)
      .parse(compare.merge_base_commit.sha)
    return read(merge, file.previous_filename ?? file.filename)
  }
  const [a, b] = await Promise.all([old(), file.status === "removed" ? "" : read(head, file.filename)])
  return reader.call("compare", a, b)
}
