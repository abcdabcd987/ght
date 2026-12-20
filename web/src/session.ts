import { useEffect, useState } from "react"
import { Reader } from "./core"
import { useGitHub } from "./github"
import { cached, details, primary, remember } from "./api"
import { message, type FileInfo, type Route, type PR } from "./types"
export type Session = { pr: PR; files: FileInfo[]; reader: Reader; loading: boolean; generation: number }
export function useSession(route: Route, refresh: number, cache: boolean | undefined) {
  const github = useGitHub()
  const ready = cache !== undefined
  const [session, set] = useState<Session>(),
    [progress, say] = useState("Loading pull request…"),
    [failure, fail] = useState("")
  useEffect(() => {
    if (route.view !== "pr" || !ready) return
    const controller = new AbortController(),
      signal = controller.signal
    const reader = new Reader()
    let installed = false
    say("Loading pull request…")
    fail("")
    async function start() {
      const useCache = cache && route.origin === "github" && !github.id
      let fallback = false
      const pr = {
        ...(await primary(github, route, signal, (s) => {
          if (!signal.aborted) say(s)
        }).catch(async (e) => {
          if (signal.aborted || !useCache || session) throw e
          const prior = await cached(route)
          if (!prior) throw e
          fallback = true
          fail(message(e))
          return prior
        })),
      }
      const files: FileInfo[] = []
      await reader.call("start", { ...pr, images: undefined, files: [], activity: [] })
      for (const file of pr.files) {
        if (signal.aborted) return
        if (files.length % 50 === 0)
          say("Preparing " + (files.length + 1) + " of " + pr.files.length + " files")
        const meta = await reader.call("append", file)
        files.push(meta)
      }
      if (signal.aborted) return
      if (files.length !== pr.total)
        pr.warnings = [
          ...pr.warnings,
          "Partial comparison: " + files.length + " of " + pr.total + " files.",
        ]
      if (useCache && !fallback && files.length === pr.total) void remember(pr, signal).catch(() => {})
      const doc = {
        pr: { ...pr, files: [] },
        files,
        reader,
        loading: route.origin === "github" && !fallback,
        generation: refresh,
      }
      installed = true
      set(doc)
      say("")
      if (doc.loading) {
        const extra = await details(github, pr, signal)
        if (!signal.aborted)
          set((current) =>
            current?.reader !== reader
              ? current
              : {
                  ...current,
                  pr: { ...current.pr, ...extra, warnings: [...pr.warnings, ...extra.warnings] },
                  loading: false,
                },
          )
      }
    }
    start().catch((e) => {
      if (!signal.aborted) {
        if (!installed) reader.close()
        fail(message(e))
        say("")
      }
    })
    return () => {
      controller.abort()
      if (!installed) reader.close()
    }
  }, [route, refresh, ready, github])
  useEffect(() => () => session?.reader.close(), [session?.reader])
  function changeState(state: string) {
    set((current) =>
      current && current.reader === session?.reader
        ? { ...current, pr: { ...current.pr, state } }
        : current,
    )
  }
  return { session, progress, failure, changeState }
}
