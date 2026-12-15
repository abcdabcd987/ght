import init, { Comparison, destination } from "../pkg/ght_web"
import wasm from "../pkg/ght_web_bg.wasm?url&inline"
import hl from "highlight.js/lib/common"
import type { Line, RemoteFile, PR } from "./types"
import { createTwoFilesPatch } from "diff"

// Only the worker retains parsed comparisons. Navigation terminates its work.
const ready = init({
  module_or_path: wasm.startsWith("data:")
    ? Uint8Array.from(atob(wasm.split(",")[1]), (c) => c.charCodeAt(0))
    : wasm,
})
let doc: Comparison
const paths: string[] = []
const languages: Record<string, string> = {
  rs: "rust",
  ts: "typescript",
  tsx: "typescript",
  js: "javascript",
  jsx: "javascript",
  py: "python",
  md: "markdown",
  toml: "ini",
  sh: "bash",
  yml: "yaml",
  h: "cpp",
  cc: "cpp",
}
function paint(lines: Line[], path: string) {
  const ext = path.split(".").pop()?.toLowerCase() || ""
  const lang = Object.hasOwn(languages, ext) ? languages[ext] : ext
  if (!hl.getLanguage(lang) || lines.some((line) => line.text.length > 4096)) return
  for (const left of [false, true]) {
    const side = lines.filter((line) => (left ? line.old_line : line.new_line))
    const source = side.map((line) => line.text.slice(1)).join("\n")
    if (source.length > 64000) continue
    const html = hl.highlight(source, { language: lang, ignoreIllegals: true }).value
    const tags: string[] = []
    html.split("\n").forEach((value, i) => {
      const prefix = tags.join("")
      for (const tag of value.matchAll(/<span class="[^"]+">|<\/span>/g)) {
        if (tag[0] === "</span>") tags.pop()
        else tags.push(tag[0])
      }
      if (side[i] && (!left || !side[i].new_line))
        side[i].html = prefix + value + "</span>".repeat(tags.length)
    })
  }
}
const commands = {
  target: (text: string) => JSON.parse(destination(text)),
  start: ({ number, head, base }: PR) => {
    doc?.free()
    paths.length = 0
    doc = new Comparison(number, head, base)
  },
  append: (file: RemoteFile) => {
    if (
      typeof file.filename !== "string" ||
      !file.filename ||
      file.filename.length > 4096 ||
      typeof file.status !== "string" ||
      (file.previous_filename != null && typeof file.previous_filename !== "string")
    )
      throw Error("Invalid file metadata")
    if (file.patch != null && typeof file.patch !== "string") throw Error("Invalid patch")
    const meta = JSON.parse(doc.append(JSON.stringify(file)))
    paths.push(file.filename)
    return { ...file, patch: undefined, ...meta }
  },
  rows: (file: number, start: number, count: number, syntax: boolean) => {
    const before = syntax ? Math.min(start, 96) : 0
    const lines: Line[] = JSON.parse(doc.rows(file, start - before, count + before))
    if (syntax) paint(lines, paths[file])
    // Send bounded, prevalidated targets with the viewport. Clicking + must
    // focus the editor in the same key event, even during a long worker search.
    return lines.slice(before).map((line, i) => ({
      ...line,
      index: start + i,
      left: line.old_line ? JSON.parse(doc.anchor(file, start + i, true)) : undefined,
      right: line.new_line ? JSON.parse(doc.anchor(file, start + i, false)) : undefined,
    }))
  },
  find: (query: string, back: boolean, file: number, row: number) =>
    JSON.parse(doc.find(query, back, file, row) ?? "null"),
  check: (proposal: unknown) => doc.check(JSON.stringify(proposal)),
  compare: (a: string, b: string) => {
    const diff = createTwoFilesPatch("base", "head", a, b, undefined, undefined, {
      context: 4,
      timeout: 500,
      maxEditLength: 20000,
    })
    if (!diff) throw Error("Local comparison exceeded its work budget.")
    const at = diff.indexOf("\n@@ ")
    return at < 0 ? "" : diff.slice(at + 1)
  },
}
export type Commands = typeof commands
self.onmessage = async ({ data: { id, op, args } }) => {
  try {
    await ready
    const run = commands[op as keyof Commands] as (...a: unknown[]) => unknown
    self.postMessage({ id, result: run(...args) })
  } catch (e) {
    self.postMessage({ id, error: String(e) })
  }
}
