import { memo, useEffect, useRef, type ReactNode } from "react"
import Markdown from "react-markdown"
import gfm from "remark-gfm"
import { descriptionImages, DescriptionImage, type Media } from "./description"
import { Photo } from "./avatars"
import { X, CheckCircle2, CircleDashed, XCircle, GitPullRequest, GitMerge, CircleDot } from "lucide-react"
export function age(iso?: string) {
  if (!iso) return ""
  const seconds = Math.max(0, (Date.now() - Date.parse(iso)) / 1000)
  if (!Number.isFinite(seconds)) return ""
  const m = Math.floor(seconds / 60)
  return m < 1
    ? "just now"
    : m < 60
      ? m + "m ago"
      : m < 1440
        ? Math.floor(m / 60) + "h ago"
        : m < 86400
          ? Math.floor(m / 1440) + "d ago"
          : new Date(iso).toLocaleDateString()
}
export function Avatar({ login, url }: { login: string; url?: string }) {
  let n = 0
  for (const c of login) n = (Math.imul(n, 37) + c.charCodeAt(0)) | 0
  const fallback = (
    <svg
      aria-hidden
      width="22"
      height="22"
      viewBox="0 0 22 22"
      className="avatar"
      style={{ background: "hsl(" + ((Math.abs(n) % 300) + 40) + " 66% 78%)" }}
    >
      {Array.from({ length: 25 }, (_, i) => {
        const x = i % 5,
          y = Math.floor(i / 5)
        return (n >> (Math.min(x, 4 - x) + y * 3)) & 1 ? (
          <rect key={i} x={3.5 + x * 3} y={3.5 + y * 3} width="3.15" height="3.15" fill="#25243d" />
        ) : null
      })}
    </svg>
  )
  return url ? (
    <Photo key={url} url={url}>
      {fallback}
    </Photo>
  ) : (
    fallback
  )
}
export const MarkdownText = memo(
  function MarkdownText({ text, media }: { text: string; media?: Media }) {
    return (
      <div className="markdown">
        <Markdown
          remarkPlugins={media ? [gfm, descriptionImages] : [gfm]}
          skipHtml
          components={{
            img: ({ alt, src, width, node }) =>
              media && typeof src === "string" ? (
                <DescriptionImage
                  key={src}
                  src={src}
                  alt={alt || "Image"}
                  media={media}
                  width={width}
                  defer={!!node?.properties["data-defer-image"]}
                />
              ) : (
                <span>{alt || "[image]"}</span>
              ),
            a: ({ href, children, node }) =>
              href?.startsWith("https://") &&
              !(media && node?.children.some((n) => n.type === "element" && n.tagName === "img")) ? (
                <a href={href} rel="noopener noreferrer" target="_blank">
                  {children}
                </a>
              ) : (
                <span>{children}</span>
              ),
          }}
        >
          {text}
        </Markdown>
      </div>
    )
  },
  (a, b) =>
    a.text === b.text &&
    a.media?.origin === b.media?.origin &&
    a.media?.repo === b.media?.repo &&
    a.media?.head === b.media?.head &&
    a.media?.images === b.media?.images,
)
export function Status({ value }: { value: string }) {
  if (["success", "passed", "neutral"].includes(value)) return <CheckCircle2 className="green" />
  if (["failure", "timed_out", "cancelled", "action_required"].includes(value))
    return <XCircle className="red" />
  return <CircleDashed className="yellow" />
}
export function State({ value, issue = false }: { value: string; issue?: boolean }) {
  const Icon = issue ? CircleDot : value === "Merged" ? GitMerge : GitPullRequest
  return (
    <span className={"state " + value}>
      <Icon />
      {value}
    </span>
  )
}
export function Dialog({
  title,
  children,
  close,
}: {
  title: string
  children: ReactNode
  close: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = ref.current!
    el.showModal()
    el.querySelector<HTMLElement>("[data-focus]")?.focus()
    return () => el.close()
  }, [])
  return (
    <dialog
      aria-label={title}
      ref={ref}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
      onClick={(e) => {
        if (e.target === ref.current) close()
      }}
    >
      <div className="dialogInner">
        <div className="row">
          <h2>{title}</h2>
          <button className="icon push" aria-label="Close" onClick={close}>
            <X />
          </button>
        </div>
        {children}
      </div>
    </dialog>
  )
}
export function useKey(fn: (e: KeyboardEvent) => void) {
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (
        e.defaultPrevented ||
        e.metaKey ||
        e.altKey ||
        e.ctrlKey ||
        e.isComposing ||
        document.querySelector("dialog[open]")
      )
        return
      if (e.target instanceof HTMLElement && e.target.matches("textarea,input,select,[contenteditable]")) {
        if (e.key === "Escape") e.target.blur()
        return
      }
      fn(e)
    }
    window.addEventListener("keydown", handler)
    return () => window.removeEventListener("keydown", handler)
  })
}
export function Busy({ text }: { text: string }) {
  return (
    <div className="busy" role="status">
      <span className="pulse" />
      {text}
    </div>
  )
}
export function Fault({ error, retry }: { error: string; retry?: () => void }) {
  return (
    <div className="warning" role="alert">
      {error}
      {retry && (
        <button className="bordered" onClick={retry}>
          Retry
        </button>
      )}
    </div>
  )
}
