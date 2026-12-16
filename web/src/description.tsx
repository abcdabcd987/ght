import { useState, useEffect, useRef } from "react"
import { createPortal } from "react-dom"
import { parseFragment, type DefaultTreeAdapterMap } from "parse5"
import type { Root, Image, Text } from "mdast"
import { visit } from "unist-util-visit"
import { Expand, ImageOff, X } from "lucide-react"
import type { Origin, PR } from "./types"

export type Media = {
  origin: Origin
  repo: string
  head?: string
  images?: PR["images"]
}

// Parse raw HTML tokens only, never code fences, comments or literal examples.
// parse5 has no browser side effects. Only image text and dimensions survive.
export function descriptionImages() {
  return (tree: Root) => {
    visit(tree, "html", (node, index, parent) => {
      if (!parent || index === undefined || !/<img\b/i.test(node.value)) return
      const found: (Image | Text)[] = []
      const pending: DefaultTreeAdapterMap["node"][] = [parseFragment(node.value)]
      while (pending.length) {
        const el = pending.pop()!
        if (
          "tagName" in el &&
          ["style", "script", "template", "iframe", "object", "svg"].includes(el.tagName)
        )
          continue
        if ("value" in el && el.nodeName === "#text") found.push({ type: "text", value: el.value })
        if ("childNodes" in el) {
          for (let i = el.childNodes.length - 1; i >= 0; i--) pending.push(el.childNodes[i])
        }
        if (!("tagName" in el) || el.tagName !== "img") continue
        const attr = (name: string) => el.attrs.find((a) => a.name === name)?.value
        const url = attr("src")?.trim(),
          width = Number(attr("width"))
        if (url)
          found.push({
            type: "image",
            url,
            alt: attr("alt") || "Image",
            data:
              Number.isInteger(width) && width > 0 && width <= 4096
                ? { hProperties: { width } }
                : undefined,
          })
      }
      if (found.some((n) => n.type === "image")) parent.children.splice(index, 1, ...found)
    })
    let count = 0
    visit(tree, ["image", "imageReference"], (node) => {
      if (++count > 8) {
        node.data = { ...node.data, hProperties: { "data-defer-image": "yes" } }
      }
    })
  }
}

// GitHub's authenticated HTML can contain short-lived upload URLs. Use the
// UUID, never image order or alt text. Never render the HTML or cache grants.
export function uploads(html: string) {
  const images: Record<string, string> = {}
  if (html.length > 1048576 || !html.includes("user-images.githubusercontent.com")) return images
  const stack: DefaultTreeAdapterMap["node"][] = [parseFragment(html)]
  while (stack.length) {
    const node = stack.pop()!
    if ("childNodes" in node) for (const child of node.childNodes) stack.push(child)
    if (!("tagName" in node) || node.tagName !== "img") continue
    const src = node.attrs.find((a) => a.name === "src")?.value
    if (!src || !URL.canParse(src)) continue
    const url = new URL(src)
    if (
      ![
        "https://private-user-images.githubusercontent.com",
        "https://user-images.githubusercontent.com",
      ].includes(url.origin) ||
      url.protocol !== "https:" ||
      url.username ||
      url.password
    )
      continue
    const id = url.pathname.match(
      /(?:\/|-)([\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12})(?:\.[^/]*)?$/i,
    )?.[1]
    if (id) images[id.toLowerCase()] = url.href
  }
  return images
}

// Snapshot and demo images are always embedded. In particular a missing or
// malformed private image must never fall through to a browser network read.
function resolve(src: string, media: Media) {
  if (media.origin !== "github") {
    const data = media.images?.[src]
    if (
      typeof data === "string" &&
      data.length <= 6_000_000 &&
      /^data:image\/(?:png|jpeg|webp|gif|svg\+xml);base64,[a-z0-9+/]+=*$/i.test(data)
    )
      return { url: data }
    return
  }
  if (!src || src.startsWith("//") || src.includes("\\")) return
  try {
    const base = /^[a-f0-9]{40}$/.test(media.head ?? "")
      ? "https://raw.githubusercontent.com/" + media.repo + "/" + media.head + "/"
      : undefined
    const u = new URL(src.replace(/^\/(?!\/)/, ""), base)
    if (u.protocol !== "https:" || u.username || u.password || u.port) return
    if (u.hostname === "github.com") {
      const upload = u.pathname.match(/^\/user-attachments\/assets\/([\da-f-]{36})$/i)
      if (upload) return { url: media.images?.[upload[1].toLowerCase()] ?? u.origin + u.pathname }
      if (!/^\/[\w.-]+\/[\w.-]+\/(?:blob|raw)\/.+/.test(u.pathname)) return
      u.hostname = "raw.githubusercontent.com"
      u.pathname = u.pathname.replace(/^\/([^/]+\/[^/]+)\/(?:blob|raw)\//, "/$1/")
    }
    if (
      [
        "raw.githubusercontent.com",
        "user-images.githubusercontent.com",
        "camo.githubusercontent.com",
        "private-user-images.githubusercontent.com",
      ].includes(u.hostname)
    )
      return { url: u.href }
    // No passive requests to arbitrary hosts embedded in someone else's PR.
    return { url: u.href, external: u.hostname }
  } catch {
    return
  }
}

function Zoom({ url, alt, close }: { url: string; alt: string; close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return createPortal(
    <dialog ref={ref} className="imageZoom" aria-label={alt} onCancel={close} onClick={close}>
      <button className="icon" aria-label="Close image" onClick={close}>
        <X />
      </button>
      <img src={url} alt={alt} referrerPolicy="no-referrer" />
    </dialog>,
    document.querySelector(".shell") ?? document.body,
  )
}

export function DescriptionImage({
  src,
  alt,
  media,
  width,
  defer,
}: {
  src: string
  alt: string
  media: Media
  width?: number | string
  defer?: boolean
}) {
  const asset = resolve(src, media)
  const [failed, fail] = useState(""),
    [allowed, allow] = useState(""),
    [zoom, expand] = useState(false)
  if (!asset || failed === asset.url)
    return (
      <span className="unavailable">
        <ImageOff /> {alt} · {media.origin === "snapshot" ? "Image not included" : "Image unavailable"}
      </span>
    )
  if ((asset.external || (defer && media.origin === "github")) && allowed !== asset.url)
    return (
      <button
        className="seeImage"
        onClick={(e) => {
          e.preventDefault()
          allow(asset.url)
        }}
      >
        Load {alt} from {asset.external ?? "GitHub"}
      </button>
    )
  return (
    <>
      <button
        className="prImage"
        aria-label={"Enlarge " + alt}
        onClick={(e) => {
          e.preventDefault()
          expand(true)
        }}
      >
        <img
          src={asset.url}
          alt={alt}
          width={width}
          loading="lazy"
          decoding="async"
          referrerPolicy="no-referrer"
          onError={() => fail(asset.url)}
        />
        <Expand aria-hidden />
      </button>
      {zoom && <Zoom url={asset.url} alt={alt} close={() => expand(false)} />}
    </>
  )
}
