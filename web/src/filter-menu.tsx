import { useId, useRef, useState } from "react"
import { Check, ChevronDown, Tag, UserRound } from "lucide-react"
import { Avatar } from "./common"
import type { Item } from "./types"

export const facets = { author: "Author", label: "Label" } as const
type Field = keyof typeof facets
type Viewer = { login: string; avatar?: string }
type Choice = { value: string; text: string; hint?: string; avatar?: string }
export type Suggestion = Pick<Item, "author" | "avatar" | "labels">

function normalize(field: Field, raw: string) {
  const value = raw.trim()
  if (field === "label") return value
  return value.toLowerCase() === "@me" ? "@me" : value.replace(/^@/, "")
}

// Suggest values from the list we already have. Searching outside this set
// is always possible, with no extra GitHub request for each keystroke.
function choices(field: Field, rows: Suggestion[], current: string, input: string, viewer?: Viewer) {
  const people = field === "author"
  const query = normalize(field, input)
  const term = query.toLowerCase()
  const known = new Map<string, Choice>()
  function add(value: string, avatar?: string) {
    const name = normalize(field, value)
    if (!name || name.length > 64 || (people && name === "@me")) return
    const id = name.toLowerCase()
    if (!known.has(id) || avatar) known.set(id, { value: name, text: name, avatar })
  }
  add(current)
  for (const row of rows) {
    if (field === "author") add(row.author, row.avatar)
    else for (const value of row.labels ?? []) add(value)
  }
  const list: Choice[] = []
  // Enter always uses the exact text, never an earlier substring match.
  const mine = people && (term === "me" || term === "@me")
  if (!term) list.push({ value: "", text: "Any " + facets[field].toLowerCase() })
  else if (!mine) {
    list.push(
      known.get(term) ?? { value: query, text: query, hint: "Use exact " + (people ? "login" : "label") },
    )
    known.delete(term)
  }
  if (people && (!term || mine)) {
    list.push({
      value: "@me",
      text: "Me",
      hint: viewer ? "@" + viewer.login : "Connect GitHub…",
      avatar: viewer?.avatar ?? known.get(viewer?.login.toLowerCase() ?? "")?.avatar,
    })
    if (viewer && current.toLowerCase() !== viewer.login.toLowerCase())
      known.delete(viewer.login.toLowerCase())
  }
  for (const [name, entry] of known) {
    if (name.includes(term)) list.push(entry)
    if (list.length >= 60) break
  }
  return list
}

export function FilterMenu({
  field,
  rows,
  value,
  viewer,
  apply,
  connect,
  disabled,
}: {
  field: Field
  rows: Suggestion[]
  value: string
  viewer?: Viewer
  apply: (next: string) => void
  connect: () => void
  disabled: boolean
}) {
  const id = useId()
  const title = facets[field]
  const menu = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const [open, show] = useState(false)
  const [text, type] = useState("")
  // A refresh can reorder suggestions while the menu is open.
  const [cursor, move] = useState<string>()
  const current = normalize(field, value)
  const options = open ? choices(field, rows, current, text, viewer) : []
  const active =
    cursor !== undefined
      ? options.findIndex((o) => o.value === cursor)
      : normalize(field, text) && options.length
        ? 0
        : -1
  function choose(next: string) {
    menu.current?.hidePopover()
    if (field === "author" && next === "@me" && !viewer) connect()
    else if (next !== value) apply(next)
  }
  return (
    <>
      <button
        className="bordered facet"
        popoverTarget={id}
        aria-expanded={open}
        disabled={disabled}
        data-active={!!value}
      >
        {title} <ChevronDown />
      </button>
      <div
        id={id}
        popover="auto"
        ref={menu}
        className="facetMenu"
        onBeforeToggle={(e) => {
          // The later toggle event can arrive after the first keystroke.
          show(e.newState === "open")
          type("")
          move(undefined)
        }}
        onToggle={(e) => {
          if (e.newState === "open") input.current?.focus({ preventScroll: true })
        }}
        onKeyDown={(e) => {
          e.stopPropagation()
          if (e.nativeEvent.isComposing) return
          if (e.key === "Enter" && active >= 0) {
            e.preventDefault()
            choose(options[active].value)
          } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && options.length) {
            e.preventDefault()
            const next =
              e.key === "ArrowDown"
                ? (active + 1) % options.length
                : active <= 0
                  ? options.length - 1
                  : active - 1
            move(options[next].value)
            document.getElementById(id + "-" + next)?.scrollIntoView({ block: "nearest" })
          } else if (e.key === "Tab") menu.current?.hidePopover()
        }}
      >
        <input
          ref={input}
          role="combobox"
          aria-label={title}
          aria-autocomplete="list"
          aria-expanded={open}
          aria-controls={id + "-list"}
          aria-activedescendant={active >= 0 ? id + "-" + active : undefined}
          maxLength={64}
          autoComplete="off"
          spellCheck={false}
          placeholder={field === "label" ? "Find or enter a label" : "Find or enter a GitHub login"}
          value={text}
          onChange={(e) => {
            type(e.target.value)
            move(undefined)
            menu.current?.querySelector("[role=listbox]")?.scrollTo(0, 0)
          }}
        />
        <div id={id + "-list"} role="listbox" aria-label={title + " choices"}>
          {options.map((o, i) => (
            <button
              role="option"
              key={o.value}
              id={id + "-" + i}
              aria-selected={current.toLowerCase() === o.value.toLowerCase()}
              tabIndex={-1}
              data-cursor={active === i}
              onClick={() => choose(o.value)}
            >
              {field === "label" ? (
                <Tag />
              ) : o.value && (o.value !== "@me" || viewer) ? (
                <Avatar login={o.value === "@me" ? viewer!.login : o.value} url={o.avatar} />
              ) : (
                <UserRound />
              )}
              <span>{o.text}</span>
              {o.hint && <small className="muted ellipsis">{o.hint}</small>}
              {current.toLowerCase() === o.value.toLowerCase() && <Check className="push" />}
            </button>
          ))}
        </div>
      </div>
    </>
  )
}
