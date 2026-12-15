import type { ClipboardEvent } from "react"

// Intersect the user's DOM range with logical source spans in the starting
// file and pane. This deliberately excludes gutters, signs, and prose.
export function copySource(e: ClipboardEvent) {
  const selection = window.getSelection()
  if (!selection?.rangeCount || selection.isCollapsed) return
  const anchor = selection.anchorNode
  const span = (anchor instanceof Element ? anchor : anchor?.parentElement)?.closest(".source")
  const cell = span?.closest<HTMLElement>(".cell")
  if (!cell) return
  const side = cell.closest(".split") ? (cell.matches(":first-child") ? ":first-child" : ":last-child") : ""
  const file = cell.dataset.row?.split("-")[0]
  const range = selection.getRangeAt(0)
  const parts: string[] = []
  for (const el of e.currentTarget.querySelectorAll(".cell" + side + " .source")) {
    if (!range.intersectsNode(el) || el.closest<HTMLElement>(".cell")?.dataset.row?.split("-")[0] !== file)
      continue
    const sub = document.createRange()
    sub.selectNodeContents(el)
    if (el.contains(range.startContainer)) sub.setStart(range.startContainer, range.startOffset)
    if (el.contains(range.endContainer)) sub.setEnd(range.endContainer, range.endOffset)
    parts.push(sub.toString())
  }
  if (parts.length) {
    e.preventDefault()
    e.clipboardData.setData("text/plain", parts.join("\n"))
  }
}
