import { z } from "zod"
import type { GitHub } from "./github"
import { uploads } from "./description"
import {
  local,
  message,
  type PR,
  type Item,
  type Route,
  type RemoteFile,
  type Activity,
  type Check,
} from "./types"
import { example } from "./demo"
import type { Reader } from "./core"
const sha = z.string().regex(/^[a-f0-9]{40}$/)
const str = z.string(),
  num = z.number().int().nonnegative(),
  user = z.object({ login: str, avatar_url: str.nullish() }).nullish()
const item = z.object({
  title: str,
  number: num,
  user,
  body: str.nullish(),
  state: str,
  draft: z.boolean().optional(),
  merged_at: str.nullish(),
  created_at: str,
  pull_request: z.object({ merged_at: str.nullish() }).nullish(),
  repository_url: str.optional(),
  labels: z.array(z.object({ name: str })).optional(),
  assignees: z.array(z.object({ login: str })).nullish(),
  head: z.object({ ref: str, sha: sha.optional() }).optional(),
  base: z.object({ ref: str }).optional(),
})
const revision = z.object({ ref: str, sha })
const header = item.extend({
  node_id: str.min(1).max(256).optional(),
  body_html: str.nullish(),
  head: revision,
  base: revision.extend({ repo: z.object({ full_name: str }) }),
  changed_files: num,
})
const file = z.object({
  filename: str,
  status: str,
  previous_filename: str.nullish().transform((s) => s ?? undefined),
  patch: str.nullish().transform((s) => s ?? undefined),
  additions: num,
  deletions: num,
  sha: sha.optional(),
})
const comment = z.object({
  id: num,
  body: str.nullish(),
  user,
  created_at: str.nullish(),
  submitted_at: str.nullish(),
  state: str.optional(),
  path: str.optional(),
  line: num.nullish(),
  side: z.enum(["LEFT", "RIGHT"]).nullish(),
  commit_id: str.nullish(),
  in_reply_to_id: num.nullish(),
})
const activityItem = z.object({
  author: str,
  kind: str,
  body: str,
  date: str.nullish().transform((s) => s ?? undefined),
  id: num.optional(),
  identity: str,
  parent: num.nullish().transform((s) => s ?? undefined),
  path: str.nullish().transform((s) => s ?? undefined),
  line: num.nullish().transform((s) => s ?? undefined),
  side: z
    .enum(["LEFT", "RIGHT"])
    .nullish()
    .transform((s) => s ?? undefined),
  commit: str.optional(),
})
const snapshot = z.object({
  images: z.record(str, str).optional(),
  version: z.literal(1),
  repo: str,
  number: num.positive().max(4294967295),
  title: str,
  body: str,
  author: str,
  state: str,
  head: str.min(1),
  base: str.min(1),
  branch: str.nullish(),
  target: str.nullish(),
  total: num.nullish(),
  files: z.array(file).max(3000),
  activity: z.array(activityItem),
  warnings: z.array(str),
})
const publicCache = snapshot
  .omit({ images: true })
  .extend({ head: sha, base: sha, date: str, stored: num, avatar: str.optional() })
// One replaceable public comparison. This is not the draft store or an
// authorization source. Show its timestamp and re-parse every patch in WASM.
export async function cached(r: Route): Promise<PR | undefined> {
  try {
    const root = await navigator.storage.getDirectory()
    const file = await (await root.getFileHandle("ght-last-public-v1.json")).getFile()
    if (file.size > 8388608) return
    const p = publicCache.parse(JSON.parse(await file.text()))
    if (p.repo !== r.repo || p.number !== r.pr) return
    return {
      ...p,
      branch: p.branch ?? "head",
      target: p.target ?? "base",
      total: p.total ?? p.files.length,
      warnings: [
        "Cached comparison from " +
          new Date(p.stored).toLocaleString() +
          ". Activity and checks are not cached.",
        ...p.warnings,
      ],
    }
  } catch {
    return
  }
}
export async function remember(pr: PR, signal: AbortSignal) {
  if (pr.files.reduce((sum, f) => sum + (f.patch?.length ?? 0), 0) > 8388608) return
  const data = new Blob([JSON.stringify({ ...pr, version: 1, stored: Date.now() })])
  if (data.size > 8388608 || signal.aborted) return
  await navigator.locks.request("ght-objects", { signal }, async () => {
    const root = await navigator.storage.getDirectory()
    const handle = await root.getFileHandle("ght-last-public-v1.json", { create: true })
    const out = await handle.createWritable()
    await out.write(data)
    if (signal.aborted) await out.abort()
    else await out.close()
  })
}
export async function offline(input: File, reader: Reader): Promise<Route> {
  if (!local) throw Error("Use a trusted localhost build for snapshots.")
  if (input.size > 33554432) throw Error("Snapshot exceeds 32 MiB.")
  const p = snapshot.parse(JSON.parse(await input.text()))
  const target = await reader.call("target", p.repo)
  if (target.repo !== p.repo) throw Error("Invalid snapshot repository")
  return {
    repo: p.repo,
    view: "pr",
    pr: p.number,
    origin: "snapshot",
    snapshot: {
      ...p,
      total: p.total ?? p.files.length,
      branch: p.branch ?? "head",
      target: p.target ?? "base",
    },
  }
}
function toItem(p: z.infer<typeof item>): Item {
  return {
    head: p.head?.sha,
    title: p.title,
    number: p.number,
    author: p.user?.login ?? "deleted",
    avatar: p.user?.avatar_url ?? undefined,
    labels: p.labels?.map((l) => l.name),
    assignees: p.assignees?.map((u) => u.login),
    date: p.created_at,
    body: p.body ?? "",
    state:
      p.merged_at || p.pull_request?.merged_at
        ? "Merged"
        : p.state !== "open"
          ? "Closed"
          : p.draft
            ? "Draft"
            : "Open",
    branch: p.head?.ref,
    target: p.base?.ref,
  }
}
export async function list(github: GitHub, route: Route, signal: AbortSignal) {
  const { get } = github
  const issues = route.view === "issues"
  if (route.issue) return { items: await numbered(github, route, route.issue, signal) }
  const entries = z
    .array(item)
    .max(50)
    .parse(await get(route.repo, (issues ? "issues" : "pulls") + "?per_page=50", signal))
  const items = entries.filter((p) => !issues || !p.pull_request).map(toItem)
  // GitHub's issue feed also includes PRs. A full page of PRs alone
  // says nothing about whether there are open issues in this repository.
  if (issues && !items.length && entries.length === 50) return searchItems(github, route, "is:open", signal)
  return { items }
}
export async function searchItems(github: GitHub, r: Route, query: string, signal: AbortSignal) {
  const issues = r.view === "issues"
  const results = z
    .object({ items: z.array(item).max(50), total_count: num, incomplete_results: z.boolean() })
    .parse(await github.search("repo:" + r.repo + " is:" + (issues ? "issue" : "pr") + " " + query, signal))
  if (
    results.items.some(
      (p) =>
        p.repository_url?.toLowerCase() !== "https://api.github.com/repos/" + r.repo ||
        !!p.pull_request === issues,
    )
  )
    throw Error("GitHub returned results outside this list.")
  return {
    items: results.items.map(toItem),
    total: results.total_count,
    partial: results.incomplete_results,
  }
}
export async function numbered(github: GitHub, r: Route, n: number, signal: AbortSignal) {
  const issues = r.view === "issues"
  const p = item.parse(await github.get(r.repo, (issues ? "issues/" : "pulls/") + n, signal))
  return p.number !== n || (issues && p.pull_request) ? [] : [toItem(p)]
}
export async function primary(
  github: GitHub,
  r: Route,
  signal: AbortSignal,
  progress: (state: string) => void,
): Promise<PR> {
  if (r.snapshot) return r.snapshot
  if (r.origin === "demo") return example(r.pr!)
  const route = "pulls/" + r.pr
  const { get } = github
  const load = async (full = false) => header.parse(await get(r.repo, route, signal, 8388608, full))
  const p = await load(!!github.id)
  if (p.number !== r.pr || p.base.repo.full_name.toLowerCase() !== r.repo)
    throw Error("GitHub returned a different PR.")
  const files: RemoteFile[] = [],
    warnings: string[] = []
  let size = 0
  for (let page = 1; files.length < Math.min(p.changed_files, 3000) && page <= 30; page++) {
    progress("Reading changes · " + files.length + " of " + p.changed_files + " files")
    try {
      const batch = z
        .array(file)
        .max(100)
        .parse(await get(r.repo, route + "/files?per_page=100&page=" + page, signal, 16777216))
      size += batch.reduce((sum, f) => sum + (f.patch?.length ?? 0), 0)
      if (size > 33554432) throw Error("Comparison reached its 32 MiB text budget.")
      files.push(...batch)
      if (batch.length < 100) break
    } catch (e) {
      if (!files.length) throw e
      warnings.push(message(e))
      break
    }
  }
  progress("Verifying revisions…")
  const end = await load()
  if (
    end.head.sha !== p.head.sha ||
    end.base.sha !== p.base.sha ||
    end.number !== p.number ||
    end.base.repo.full_name !== p.base.repo.full_name
  )
    throw Error("Comparison changed while reading. Refresh to load the new head.")
  return {
    ...toItem(end),
    node: end.node_id,
    images: github.id && p.body_html ? uploads(p.body_html) : undefined,
    head: p.head.sha,
    base: p.base.sha,
    branch: p.head.ref,
    target: p.base.ref,
    repo: r.repo,
    total: p.changed_files,
    files,
    activity: [],
    warnings,
  }
}
export async function details({ get }: GitHub, pr: PR, signal: AbortSignal) {
  const { repo, number, head } = pr
  const warnings: string[] = [],
    activity: Activity[] = []
  let checks: Check[] | undefined
  await Promise.all(
    [
      ["issues/" + number + "/comments", "commented"],
      ["pulls/" + number + "/reviews", "reviewed"],
      ["pulls/" + number + "/comments", "inline"],
    ]
      .map(async ([path, kind]) => {
        try {
          const a = z.array(comment).parse(await get(repo, path + "?per_page=100", signal))
          if (a.length === 100) warnings.push(kind + " activity may be partial (first 100).")
          for (const c of a)
            activity.push({
              id: c.id,
              identity: kind + ":" + c.id,
              parent: c.in_reply_to_id ?? undefined,
              author: c.user?.login ?? "deleted",
              avatar: c.user?.avatar_url ?? undefined,
              kind: c.state ?? kind,
              date: c.submitted_at ?? c.created_at ?? undefined,
              body: c.body ?? "",
              path: c.path,
              line: c.line ?? undefined,
              side: c.side ?? undefined,
              commit: c.commit_id ?? undefined,
            })
        } catch {
          warnings.push(kind + " activity unavailable.")
        }
      })
      .concat([
        (async () => {
          try {
            const data = z
              .object({
                total_count: num,
                check_runs: z.array(
                  z.object({
                    name: str,
                    head_sha: sha,
                    status: str,
                    conclusion: str.nullable(),
                    details_url: str.nullish(),
                    output: z.object({ summary: str.nullish(), text: str.nullish() }).optional(),
                  }),
                ),
              })
              .parse(await get(repo, "commits/" + head + "/check-runs?per_page=100", signal))
            checks = data.check_runs
              .filter((x) => x.head_sha === head)
              .map((x) => {
                const m = x.details_url?.match(
                  /^https:\/\/github\.com\/([^/]+\/[^/]+)\/actions\/runs\/(\d+)\/job\/(\d+)$/,
                )
                return {
                  name: x.name,
                  status: x.conclusion ?? x.status,
                  output: x.output?.summary ?? x.output?.text ?? undefined,
                  ...(m && m[1].toLowerCase() === repo ? { run: +m[2], job: +m[3] } : {}),
                }
              })
            if (data.total_count !== checks.length) warnings.push("Partial check list.")
          } catch {
            warnings.push("Checks unavailable.")
          }
        })(),
      ]),
  )
  return { activity: activity.sort((a, b) => (a.date ?? "").localeCompare(b.date ?? "")), checks, warnings }
}
