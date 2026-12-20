export type Origin = "demo" | "github" | "snapshot"
export type View = "pr" | "pulls" | "issues" | "code" | "ci"
export type Route = {
  origin: Origin
  repo: string
  view: View
  pr?: number
  filesOnly?: boolean
  issue?: number
  run?: number
  job?: number
  attempt?: number
  code?: { ref: string; dir: string; file?: string }
  snapshot?: PR
}
export type RemoteFile = {
  filename: string
  previous_filename?: string
  status: string
  patch?: string
  additions: number
  deletions: number
  sha?: string
}
export type FileInfo = RemoteFile & { count: number; notice: string | null }
export type Activity = {
  avatar?: string
  author: string
  body: string
  kind: string
  date?: string
  id?: number
  identity?: string
  parent?: number
  path?: string
  line?: number
  side?: "RIGHT" | "LEFT"
  commit?: string
}
export type Check = { name: string; status: string; output?: string; run?: number; job?: number }
export type PR = {
  labels?: string[]
  assignees?: string[]
  avatar?: string
  node?: string
  images?: Record<string, string>
  repo: string
  number: number
  author: string
  title: string
  state: string
  total: number
  body: string
  branch: string
  target: string
  head: string
  base: string
  files: RemoteFile[]
  activity: Activity[]
  warnings: string[]
  checks?: Check[]
  date?: string
}
export type Line = {
  old_line: number | null
  new_line: number | null
  kind: "Added" | "Removed" | "Context" | "Hunk" | "Meta"
  text: string
  html?: string
  index: number
  left?: Anchor
  right?: Anchor
}
export type Anchor = {
  path: string
  side: "LEFT" | "RIGHT"
  line: number
  head_sha: string
  base_sha: string
}
export type Note = { anchor: Anchor; body: string; staged: boolean; source: string }
export type Draft = {
  body: string
  decision: "Approve" | "Comment" | "RequestChanges"
  notes: Note[]
  viewed: string[]
  replies: Record<string, string>
}
export type Item = {
  avatar?: string
  labels?: string[]
  assignees?: string[]
  images?: PR["images"]
  head?: string
  number: number
  title: string
  author: string
  body: string
  date?: string
  state: string
  branch?: string
  target?: string
}
export type Prefs = {
  theme: "dark" | "light"
  size: number
  layout: "Unified" | "Split"
  tree: boolean
  wrap: boolean
  cache: boolean
  width: number
}
export const defaults: Prefs = {
  theme: "dark",
  size: 14,
  layout: "Unified",
  tree: true,
  wrap: innerWidth <= 650,
  cache: true,
  width: 82,
}
export const emptyDraft: Draft = { body: "", decision: "Comment", notes: [], viewed: [], replies: {} }
export const sample: Route = { origin: "demo", repo: "orbit-labs/relay", view: "pr", pr: 128 }
export const local = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname)
export function message(e: unknown) {
  return e instanceof Error ? e.message : String(e)
}
export function download(name: string, data: unknown) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }))
  const a = document.createElement("a")
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 30000)
}
