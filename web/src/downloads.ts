// Replaceable downloads only. Never clear the settings, credential, intent
// or review stores on eviction. Keys and body sizes are bounded separately.
const lists = "ght-inboxes-v1"
export const pictures = "ght-avatars-v1"
export async function put(
  cacheName: string,
  key: string,
  response: Response,
  limit: number,
  valid: () => boolean,
) {
  await navigator.locks.request(cacheName, async () => {
    if (!valid()) return
    const cache = await caches.open(cacheName)
    await cache.put(key, response)
    const keys = await cache.keys()
    for (const old of keys.slice(0, Math.max(0, keys.length - limit))) await cache.delete(old)
  })
}

type Saved = { key: CryptoKey; scope: string }
export class ListCache {
  version = 0
  private memory = new Map<string, string>()
  constructor(
    private signedIn: boolean,
    private saved?: Saved,
  ) {}
  private async url(key: string) {
    const bytes = new TextEncoder().encode(JSON.stringify([this.saved?.scope ?? "public", key]))
    const digest = await crypto.subtle.digest("SHA-256", bytes)
    return (
      location.origin +
      "/.ght-lists/" +
      Array.from(new Uint8Array(digest), (n) => n.toString(16).padStart(2, "0")).join("")
    )
  }
  async get(key: string) {
    if (this.signedIn && !this.saved) return this.memory.get(key)
    const url = await this.url(key)
    const r = await (await caches.open(lists)).match(url)
    if (!r) return
    const bytes = await r.arrayBuffer()
    if (bytes.byteLength > 1048604) return
    if (!this.saved) return new TextDecoder().decode(bytes)
    const plain = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: bytes.slice(0, 12), additionalData: new TextEncoder().encode(url) },
      this.saved.key,
      bytes.slice(12),
    )
    return new TextDecoder().decode(plain)
  }
  async set(key: string, text: string, signal: AbortSignal, version: number) {
    const bytes = new TextEncoder().encode(text)
    if (bytes.length > 1048576 || signal.aborted || version !== this.version) return
    if (this.signedIn && !this.saved) {
      this.memory.delete(key)
      this.memory.set(key, text)
      if (this.memory.size > 12) this.memory.delete(this.memory.keys().next().value!)
      return
    }
    const url = await this.url(key)
    let body: Blob
    if (this.saved) {
      // Bind ciphertext to its query and saved connection. This domain is
      // distinct from the credential record, which has no additional data.
      const iv = crypto.getRandomValues(new Uint8Array(12))
      const sealed = await crypto.subtle.encrypt(
        { name: "AES-GCM", iv, additionalData: new TextEncoder().encode(url) },
        this.saved.key,
        bytes,
      )
      body = new Blob([iv, sealed])
    } else body = new Blob([bytes])
    if (!signal.aborted)
      await put(lists, url, new Response(body), 12, () => version === this.version && !signal.aborted)
  }
  async clear() {
    this.version++
    this.memory.clear()
    if ("caches" in window) await navigator.locks.request(lists, () => caches.delete(lists))
  }
  async evict(key: string) {
    this.memory.delete(key)
    if ("caches" in window) await (await caches.open(lists)).delete(await this.url(key))
  }
}
