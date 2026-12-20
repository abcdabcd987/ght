import { z } from "zod"
import { list, numbered, searchItems } from "./api"
import type { GitHub } from "./github"
import type { Item, Route } from "./types"

export const form = z
  .strictObject({
    state: z.enum(["All", "Open", "Closed", "Merged", "Draft", "Ready"]),
    text: z.string().max(120),
    author: z.string().max(64),
    label: z.string().max(64),
    // Accept the previous saved shape without applying an invisible filter.
    assignee: z.string().max(64).optional(),
    review: z.boolean(),
  })
  .transform(({ assignee: _, ...visible }) => visible)
export type Filter = z.infer<typeof form>
export const initial: Filter = {
  state: "Open",
  text: "",
  author: "",
  label: "",
  review: false,
}
export const results = z.object({
  time: z.number().int().positive(),
  total: z.number().int().nonnegative().optional(),
  partial: z.boolean().optional(),
  items: z
    .array(
      z.object({
        number: z.number().int().positive(),
        title: z.string(),
        author: z.string(),
        avatar: z.string().optional(),
        date: z.string().optional(),
        state: z.string(),
        body: z.string(),
        head: z.string().optional(),
        labels: z.array(z.string()).optional(),
      }),
    )
    .max(50),
})
export type Results = z.infer<typeof results>

function login(value: string) {
  return value.trim().replace(/^@/, "").toLowerCase()
}
function author(f: Filter) {
  return login(f.author || (f.text.trim().startsWith("@") ? f.text : ""))
}
// Keep the shortcut in the saved filter. Resolve it only within the active
// account so direct #number checks and repository searches agree.
export function forViewer(f: Filter, viewer?: string): Filter {
  function resolve(value: string) {
    if (value.trim().toLowerCase() !== "@me") return value
    if (!viewer) throw Error("Connect a GitHub account in Settings to filter by Me.")
    return "@" + viewer
  }
  return { ...f, text: resolve(f.text), author: resolve(f.author) }
}
export function matches(p: Item, f: Filter) {
  const text = f.text.trim().toLowerCase()
  const status =
    f.state === "All" ||
    f.state === p.state ||
    (f.state === "Open" && p.state === "Draft") ||
    (f.state === "Ready" && p.state === "Open") ||
    (f.state === "Closed" && p.state === "Merged")
  return (
    status &&
    (!author(f) || login(p.author) === author(f)) &&
    (!f.label.trim() || p.labels?.some((l) => l.toLowerCase() === f.label.trim().toLowerCase())) &&
    (!text ||
      text.startsWith("@") ||
      (/^#?\d+$/.test(text) ? +text.replace("#", "") === p.number : p.title.toLowerCase().includes(text)))
  )
}
const states = {
  All: "",
  Open: "is:open",
  Closed: "is:closed",
  Merged: "is:merged",
  Draft: "is:open draft:true",
  Ready: "is:open draft:false",
}
function quoted(text: string) {
  return '"' + text.replace(/["\\\n\r]/g, " ").trim() + '"'
}
export async function fetchResults(
  github: GitHub,
  r: Route,
  saved: Filter,
  signal: AbortSignal,
): Promise<Results> {
  const f = forViewer(saved, github.login)
  const simple = !f.text.trim() && !author(f) && !f.label.trim() && !f.review && f.state === "Open"
  if (r.issue || simple) return { ...(await list(github, r, signal)), time: Date.now() }
  const text = f.text.trim()
  if (/^#?\d+$/.test(text)) {
    const n = Number(text.replace("#", ""))
    if (!Number.isSafeInteger(n) || n < 1) throw Error("Enter a valid number.")
    if (f.review) throw Error("Clear the review filter to look up a PR by number.")
    const items = (await numbered(github, r, n, signal)).filter((p) => matches(p, f))
    return { items, total: items.length, time: Date.now() }
  }
  const who = author(f)
  if (who && !/^[\w-]+(?:\[bot\])?$/.test(who)) throw Error("Enter a GitHub username.")
  if (f.review && !github.login) throw Error("Connect a GitHub account to filter review requests.")
  const terms = [
    states[f.state],
    who && "author:" + who,
    f.label.trim() && "label:" + quoted(f.label),
    f.review && "review-requested:@me",
    text && !text.startsWith("@") && "in:title " + quoted(text),
  ]
  const query = terms.filter(Boolean).join(" ")
  if (query.length + r.repo.length > 235) throw Error("Shorten your search for GitHub.")
  return { ...(await searchItems(github, r, query, signal)), time: Date.now() }
}
