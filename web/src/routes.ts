import type { Reader } from "./core"
import { pathOf } from "./objects"
import { sample, type Route } from "./types"

// A relocatable single-file preview has no server fallback. Pages and local
// builds use normal paths relative to their configured mount point.
const base = import.meta.env.BASE_URL
const mount = base === "./" ? location.pathname + "#/" : base
const github = "https://github.com/"

export function address(route: Route) {
  if (route.origin === "snapshot") return mount
  let path = route.repo
  const query = new URLSearchParams()
  if (route.origin === "demo") query.set("demo", "1")
  switch (route.view) {
    case "pulls":
      path += "/pulls"
      break
    case "pr":
      path += "/pull/" + route.pr
      if (route.filesOnly) path += "/files"
      break
    case "issues":
      path += "/issues" + (route.issue ? "/" + route.issue : "")
      break
    case "ci":
      path += "/actions"
      if (route.run) {
        path += "/runs/" + route.run
        if (route.job) path += "/job/" + route.job
        else if (route.attempt) path += "/attempts/" + route.attempt
      }
      if (route.pr) query.set("pr", String(route.pr))
      break
    case "code":
      if (route.code) {
        const { ref, dir, file } = route.code
        path += (file ? "/blob/" : "/tree/") + encodeURIComponent(ref)
        if (file || dir) path += "/" + pathOf(file || dir)
      }
  }
  return mount + path + (query.size ? "?" + query : "")
}

function relative(url: URL) {
  if (base === "./" && url.pathname === location.pathname) return url.hash.slice(2)
  if (url.pathname.startsWith(mount)) return url.pathname.slice(mount.length) + url.search
  throw Error("This link is outside the ght site.")
}

export function currentPath() {
  return relative(new URL(location.href))
}

function segment(raw: string) {
  const name = decodeURIComponent(raw)
  if (!name || name === "." || name === ".." || /[\/\0]/.test(name)) throw Error("Invalid code path.")
  return name
}

function number(value: string) {
  if (!/^[1-9]\d*$/.test(value) || !Number.isSafeInteger(+value)) throw Error("Invalid GitHub number.")
  return +value
}

// Parse both a copied ght path and Go to input through the shared Rust target
// parser. Only web-specific views and the explicitly marked demo are added here.
export async function fromPath(reader: Reader, path: string, appLink = true): Promise<Route> {
  const [raw, query] = path.split("#", 1)[0].split("?", 2)
  const clean = raw.replace(/\/$/, "")
  if ((!clean || clean === "index.html") && appLink) return sample
  const params = new URLSearchParams(query)
  const [owner, name, view, ...rest] = clean.split("/")
  if (!owner || !name) throw Error("Expected a GitHub repository or link.")
  const repoName = owner + "/" + name
  const demo = appLink && repoName === sample.repo && params.get("demo") === "1"
  const origin = demo ? "demo" : "github"
  if (view === "pull") {
    const { repo, pr } = await reader.call("target", github + clean)
    if (!pr) throw Error("Invalid pull request link.")
    return { origin, repo, view: "pr", pr, filesOnly: rest[1] === "files" }
  }
  if (view === "actions") {
    const dest = await reader.call("target", rest.length ? github + clean : repoName)
    if (rest.length && !dest.run) throw Error("Invalid Actions link.")
    const hint = params.get("pr")
    if (params.getAll("pr").length > 1 || (hint && +hint > 0xffffffff)) throw Error("Invalid PR context.")
    return {
      origin,
      repo: dest.repo,
      view: "ci",
      run: dest.run,
      job: dest.job,
      attempt: dest.attempt,
      pr: hint === null ? undefined : number(hint),
    }
  }
  const { repo } = await reader.call("target", repoName)
  if (!view && !rest.length) return { origin, repo, view: "code" }
  if (view === "pulls" && !rest.length) return { origin, repo, view }
  if (view === "issues" && rest.length <= 1)
    return { origin, repo, view, issue: rest.length ? number(rest[0]) : undefined }
  if (view === "tree" || view === "blob") {
    if (!rest.length || (view === "blob" && rest.length < 2)) throw Error("Incomplete GitHub code link.")
    const ref = rest[0].split(/%2f/i).map(segment).join("/")
    const parts = rest.slice(1).map(segment)
    const file = view === "blob" ? parts.join("/") : undefined
    if (file) parts.pop()
    return { origin, repo, view: "code", code: { ref, dir: parts.join("/"), file } }
  }
  throw Error("Unsupported GitHub path. Open a repository, PR, issue, file or Actions link.")
}

export async function destination(reader: Reader, value: string, current: Route): Promise<Route> {
  const short = value.match(/^#?(\d+)$/)
  if (short) {
    if (current.origin === "snapshot") throw Error("Enter a repository or full URL.")
    const { repo, pr } = await reader.call("target", github + current.repo + "/pull/" + short[1])
    return { origin: current.origin, repo, view: "pr", pr }
  }
  const simple = value.match(/^([\w.-]+\/[\w.-]+)#(\d+)$/)
  if (simple) return fromPath(reader, simple[1] + "/pull/" + simple[2], false)
  if (value.includes("://")) {
    const url = new URL(value)
    if (url.username || url.password) throw Error("Do not include credentials in links.")
    if (url.origin === "https://github.com")
      return fromPath(reader, url.pathname.slice(1) + url.search, false)
    if (url.origin === location.origin) return fromPath(reader, relative(url))
    throw Error("Expected a GitHub or ght URL.")
  }
  const { repo } = await reader.call("target", value)
  return { origin: "github", repo, view: "pulls" }
}
