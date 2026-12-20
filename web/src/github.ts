import { createContext, useContext } from "react"
import { z } from "zod"
import { ListCache } from "./downloads"

const identity = z.object({
  login: z.string().min(1).max(100),
  id: z.number().int().positive(),
  avatar_url: z.string().optional(),
})
export const account = identity.extend({ token: z.string().regex(/^[!-~]{1,1024}$/) })
export type Account = z.infer<typeof account>
export class AccessDenied extends Error {}

// This module owns the credential. The UI gets only bounded operations, never
// the token or a general-purpose GraphQL transport.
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
  if (r.status === 401) throw new AccessDenied("GitHub rejected the token. Check it in Settings.")
  if (r.status === 404)
    throw new AccessDenied(
      token
        ? "Not found or your token lacks access."
        : "Not found or not public. Add a GitHub token in Settings for private repositories.",
    )
  if (r.status === 403 && r.headers.get("x-ratelimit-remaining") !== "0")
    throw new AccessDenied("GitHub denied access or the API limit was reached.")
  if (r.status === 429 || r.status === 403) throw Error("GitHub API limit reached.")
  if (r.status === 422)
    throw new AccessDenied("GitHub could not search this repository. Check access and filters.")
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

export function client(user?: Account, saved?: { key: CryptoKey; scope: string }) {
  const inboxes = new ListCache(!!user, saved)
  function response(repo: string, path: string, signal: AbortSignal, full = false) {
    if (!/^[\w.-]+\/[\w.-]+$/.test(repo) || repo.split("/").some((p) => p === "." || p === ".."))
      throw Error("Invalid repository")
    return read("repos/" + repo + "/" + path, signal, user?.token, full)
  }
  async function get(repo: string, path: string, signal: AbortSignal, limit = 8388608, full = false) {
    return JSON.parse(await bytes(await response(repo, path, signal, full), limit))
  }
  async function search(query: string, signal: AbortSignal) {
    const params = new URLSearchParams({ q: query, per_page: "50", sort: "updated", order: "desc" })
    const r = await read("search/issues?" + params, signal, user?.token)
    return JSON.parse(await bytes(r, 8388608))
  }
  async function setDraft(node: string, draft: boolean, intent: string, signal: AbortSignal) {
    if (!user) throw Error("Connect a GitHub account first.")
    const action = draft ? "convertPullRequestToDraft" : "markPullRequestReadyForReview"
    const query =
      "mutation Readiness($id: ID!, $intent: String!) { change: " +
      action +
      "(input: {pullRequestId: $id, clientMutationId: $intent}) { clientMutationId pullRequest { id isDraft } } }"
    const r = await fetch("https://api.github.com/graphql", {
      method: "POST",
      headers: { Authorization: "Bearer " + user.token, "Content-Type": "application/json" },
      body: JSON.stringify({ query, variables: { id: node, intent } }),
      signal: AbortSignal.any([signal, AbortSignal.timeout(25000)]),
      cache: "no-store",
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
    })
    if (r.status === 401 || r.status === 403) return "denied"
    if (!r.ok) throw Error()
    const result = JSON.parse(await bytes(r, 65536))
    const change = result?.data?.change
    if (
      change == null &&
      Array.isArray(result?.errors) &&
      result.errors.length === 1 &&
      result.errors[0]?.type === "FORBIDDEN" &&
      result.errors[0]?.path?.length === 1 &&
      result.errors[0].path[0] === "change"
    )
      return "denied"
    if (
      (result?.errors !== undefined && (!Array.isArray(result.errors) || result.errors.length)) ||
      change?.clientMutationId !== intent ||
      change?.pullRequest?.id !== node ||
      change?.pullRequest?.isDraft !== draft
    )
      throw Error()
    return "confirmed"
  }
  return {
    login: user?.login,
    id: user?.id,
    avatar: user?.avatar_url,
    get,
    response,
    search,
    setDraft,
    inboxes,
  }
}
export type GitHub = ReturnType<typeof client>
export const GitHubContext = createContext<GitHub | null>(null)
export function useGitHub() {
  const github = useContext(GitHubContext)
  if (!github) throw Error("Missing GitHub client")
  return github
}
