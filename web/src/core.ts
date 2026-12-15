import ReaderWorker from "./worker?worker&inline"
import type { Commands } from "./worker"
export class Reader {
  private worker = new ReaderWorker()
  private id = 0
  private failure = ""
  private pending = new Map<number, { resolve: (r: any) => void; reject: (e: Error) => void }>()
  constructor() {
    this.worker.onmessage = ({ data: { id, error, result } }) => {
      const entry = this.pending.get(id)
      this.pending.delete(id)
      if (error) entry?.reject(new Error(error))
      else entry?.resolve(result)
    }
    this.worker.onerror = () =>
      this.close("Could not load the WASM worker. Check browser permissions or reload.")
  }
  call<K extends keyof Commands>(
    op: K,
    ...args: Parameters<Commands[K]>
  ): Promise<ReturnType<Commands[K]>> {
    return new Promise((resolve, reject) => {
      if (this.failure) return reject(new Error(this.failure))
      const id = ++this.id
      this.pending.set(id, { resolve, reject })
      this.worker.postMessage({ id, op, args })
    })
  }
  close(reason = "Reading session closed") {
    this.failure = reason
    this.worker.terminate()
    this.pending.forEach((entry) => entry.reject(new Error(reason)))
    this.pending.clear()
  }
}
