import { createContext, useContext } from "react"
import { z } from "zod"

const identity = z.object({ login: z.string().min(1).max(100), id: z.number().int().positive() })
export const account = identity.extend({ token: z.string().regex(/^[!-~]{1,1024}$/) })
export type Account = z.infer<typeof account>

// The only credential-bearing transport. Neither a Route nor the React context
// value contains the raw token. Never follow a redirect with credentials.
async function read(path: string, signal: AbortSignal, token?: string, full = false) {
  const url = new URL("https://api.github.com/" + path)
  if (url.origin !== "https://api.github.com") throw Error("Invalid API destination")
  const headers = new Headers()
  if (token) headers.set("Authorization", "Bearer " + token)
  if (full) headers.set("Accept", "application/vnd.github.full+json")
  let r: Response
  try {
    r = await fetch(url, {
      headers,
      signal: AbortSignal.any([signal, AbortSignal.timeout(25000)]),
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
      cache: token ? "no-store" : "default",
    })
  } catch {
    throw Error("GitHub did not respond. Check network access or use the example repository.")
  }
  if (r.status === 401) throw Error("GitHub rejected the token. Check it in Settings.")
  if (r.status === 404)
    throw Error(
      token
        ? "Not found or your token lacks access."
        : "Not found or not public. Add a GitHub token in Settings for private repositories.",
    )
  if (r.status === 403 || r.status === 429)
    throw Error("GitHub denied access or the API limit was reached.")
  if (!r.ok) throw Error("GitHub returned HTTP " + r.status)
  return r
}

export async function bytes(r: Response, limit: number, progress?: (text: string) => void) {
  const stream = r.body?.getReader()
  if (!stream) throw Error("No response body")
  let size = 0,
    text = ""
  const decoder = new TextDecoder("utf-8", { fatal: true })
  for (;;) {
    const { done, value } = await stream.read()
    if (done) return text + decoder.decode()
    size += value.length
    if (size > limit) {
      await stream.cancel()
      throw Error("Read stopped at the browser size limit.")
    }
    text += decoder.decode(value, { stream: true })
    progress?.(text)
  }
}

export async function identify(token: string, signal: AbortSignal): Promise<Account> {
  if (!account.shape.token.safeParse(token).success) throw Error("Enter a GitHub personal access token.")
  const data = await bytes(await read("user", signal, token), 65536)
  try {
    return { ...identity.parse(JSON.parse(data)), token }
  } catch {
    throw Error("GitHub did not confirm an account.")
  }
}

export function client(user?: Account) {
  function response(repo: string, path: string, signal: AbortSignal, full = false) {
    if (!/^[\w.-]+\/[\w.-]+$/.test(repo) || repo.split("/").some((p) => p === "." || p === ".."))
      throw Error("Invalid repository")
    return read("repos/" + repo + "/" + path, signal, user?.token, full)
  }
  async function get(repo: string, path: string, signal: AbortSignal, limit = 8388608, full = false) {
    return JSON.parse(await bytes(await response(repo, path, signal, full), limit))
  }
  return { login: user?.login, id: user?.id, get, response }
}
export type GitHub = ReturnType<typeof client>
export const GitHubContext = createContext<GitHub | null>(null)
export function useGitHub() {
  const github = useContext(GitHubContext)
  if (!github) throw Error("Missing GitHub client")
  return github
}
