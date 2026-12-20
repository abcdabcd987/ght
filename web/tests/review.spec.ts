import { test, expect, type Page } from "@playwright/test"
import { readFileSync } from "node:fs"
import { createHash, randomUUID } from "node:crypto"
const snapshot = {
  version: 1,
  repo: "test/fixture",
  number: 21,
  author: "reviewer",
  title: "Unicode review",
  head: "abc",
  base: "def",
  state: "Open",
  body: "Example",
  warnings: [],
  activity: [],
  files: [
    {
      filename: "src/one.rs",
      status: "modified",
      additions: 1,
      deletions: 1,
      patch: "@@ -18 +18 @@\n-old\n+new",
    },
  ],
}
const open = async (page: Page, route: string) => {
  await page.locator(".goto").click()
  await page.getByLabel("Repository or URL").fill(route)
  await page.getByRole("button", { name: "Open", exact: true }).click()
}
async function load(page: Page, doc: unknown) {
  await page.locator(".goto").click()
  await page.locator("dialog input[type=file]").setInputFiles({
    name: "pr.json",
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify(doc)),
  })
}
test.beforeEach(async ({ page }) => {
  await page.goto("./")
  await expect(page.locator(".source").first()).toContainText("pub async")
})
test("compact review pins exactly one live file bar and leaves titles in the document", async ({
  page,
}) => {
  const viewport = page.locator(".viewport")
  const pinned = page.locator(".pinned .fileHeader")
  const delta = async () => (await pinned.boundingBox())!.y - (await viewport.boundingBox())!.y
  expect((await page.locator(".appbar").boundingBox())!.height).toBeLessThanOrEqual(38)
  expect((await page.locator(".fileRow").first().boundingBox())!.height).toBeLessThanOrEqual(25)
  expect((await page.locator(".cell").first().boundingBox())!.height).toBeLessThanOrEqual(20)
  await expect(page.locator(".toolbar kbd")).toHaveText(["b", "s", "1", "2", "w", "/", "d", "r"])
  await expect(pinned).toHaveCount(0)
  await viewport.hover()
  await page.mouse.wheel(0, 360)
  await expect(pinned).toContainText("src/cache/store.rs")
  await expect(page.locator(".intro h1")).not.toBeInViewport()
  await expect.poll(delta).toBe(0)
  await expect(page.locator(".fileHeader kbd")).toHaveText(["F", "v"])
  const line = page.getByTitle("Comment on right 51")
  const lineTop = async () => (await line.boundingBox())!.y
  const original = await lineTop()
  for (const hidden of [true, false]) {
    await page.keyboard.press("d")
    await expect(page.locator(".intro")).toHaveCount(hidden ? 0 : 1)
    await expect.poll(lineTop).toBe(original)
    await expect.poll(delta).toBe(0)
  }
  await page.keyboard.press("v")
  await expect(pinned.getByRole("checkbox")).toBeChecked()
  await page.getByTitle("src/cache/policy.rs", { exact: true }).filter({ visible: true }).first().click()
  await expect(pinned).toContainText("src/cache/policy.rs")
  await expect.poll(delta).toBe(0)
  await viewport.hover()
  await page.mouse.wheel(0, -12)
  await expect(pinned).toContainText("src/cache/store.rs")
  await expect.poll(delta).toBe(-18)
  await page.mouse.wheel(0, 155)
  await expect(pinned).toContainText("src/cache/policy.rs")
  await expect.poll(delta).toBe(0)
  await page.keyboard.press("F")
  await expect(pinned.getByLabel("Fold src/cache/policy.rs")).toHaveAttribute("aria-expanded", "false")
  await expect.poll(delta).toBe(0)
  await pinned.getByLabel("Fold src/cache/policy.rs").click()
  await expect(pinned.getByLabel("Fold src/cache/policy.rs")).toHaveAttribute("aria-expanded", "true")
  await page.keyboard.press("2")
  await expect(page.locator(".split").first()).toBeVisible()
  await page.locator(".tree").getByTitle("src/cache/store.rs", { exact: true }).click()
  await page.getByTitle("Comment on left 44").locator("..").locator(".source").click()
  await expect(page.locator(".plus kbd")).toHaveText(["c"])
  await page.keyboard.press("c")
  await expect(page.locator(".inlineDraft textarea")).toBeFocused()
  await page.keyboard.type("retain me")
  await page.keyboard.press("Escape")
  await page.getByRole("button", { name: "PR description" }).click()
  await expect(page.locator(".intro h1")).toBeInViewport()
  await expect(pinned).toHaveCount(0)
  await expect(page.locator("footer")).toBeInViewport()
})
test("comment outline opens the exact thread, keyboard reply and description from a distant file", async ({
  page,
}) => {
  const messages = [
    { identity: "root", kind: "inline", id: 7, author: "alex", body: "Root" },
    { identity: "empty", kind: "reviewed", id: 8, author: "blair", body: "" },
    { identity: "child", kind: "inline", id: 9, parent: 7, author: "sam", body: "Follow-up" },
  ]
  await load(page, {
    ...snapshot,
    activity: messages,
    files: Array.from({ length: 26 }, (_, i) => ({ ...snapshot.files[0], filename: "file-" + i + ".rs" })),
  })
  await expect(page.locator(".preview strong")).toHaveText(["alex", "sam", "blair"])
  await expect(page.locator(".preview").last()).toContainText("(No message)")
  await page.locator(".tree").getByTitle("file-25.rs", { exact: true }).click()
  await expect(page.locator(".pinned .fileHeader")).toContainText("file-25.rs")
  await page.keyboard.press("d")
  await expect(page.locator(".intro")).toHaveCount(0)
  await page.locator(".preview.nested").click()
  await expect(page.locator(".reply:focus")).toContainText("Follow-up")
  await expect(page.locator(".reply:focus")).toBeInViewport()
  await expect(page.locator(".reply kbd:visible")).toHaveText(["Enter"])
  await page.keyboard.press("Enter")
  const reply = page.locator(".reply textarea")
  await expect(reply).toBeFocused()
  await reply.fill("reply to Sam")
  await page.keyboard.press("Escape")
  await page.keyboard.press("Home")
  await expect(page.locator("h1")).toBeInViewport()
  await page.setViewportSize({ width: 375, height: 680 })
  await page.getByTitle("Toggle file tree (b)").click()
  await page.locator(".preview.nested").click()
  await expect(page.locator(".tree")).toHaveCount(0)
  await expect(page.locator(".reply:focus")).toContainText("Follow-up")
  await expect(reply).toHaveValue("reply to Sam")
  for (const selector of [".toolbar", ".viewport", "footer"]) {
    expect(await page.locator(selector).evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0)
  }
})
test("tree aligns siblings and indents each visible level even at minimum width", async ({ page }) => {
  const paths = [
    "root.md",
    "src/lib.rs",
    "src/a/mod.rs",
    "src/a/b/api.rs",
    "src/a/b/c/run.rs",
    "src/a/b/c/d/run.rs",
  ]
  await load(page, { ...snapshot, files: paths.map((filename) => ({ ...snapshot.files[0], filename })) })
  const tree = page.locator(".treeList")
  const names = tree.locator(".filename, .folder span")
  const positions = (selector = ".filename, .folder span") =>
    tree.locator(selector).evaluateAll((items) => items.map((item) => item.getBoundingClientRect().left))
  async function checkLevels() {
    await expect(names).toHaveText([
      "src",
      "a",
      "b",
      "c",
      "d",
      "run.rs",
      "run.rs",
      "api.rs",
      "mod.rs",
      "lib.rs",
      "root.md",
    ])
    // Each directory aligns with its file sibling on the way back out.
    for (const x of [
      await positions(),
      await positions(".fileRow button:first-child svg, .folder svg + svg"),
    ]) {
      expect(x.slice(0, 5)).toEqual(x.slice(6).reverse())
      for (let i = 1; i <= 5; i++) expect(x[i] - x[i - 1]).toBeGreaterThanOrEqual(10)
    }
    expect(new Set(await positions(".fileRow .tick")).size).toBe(1)
    expect(await tree.evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0)
  }
  await checkLevels()
  for (let i = 0; i < 3; i++) await page.keyboard.press("[")
  await checkLevels()
  await page.getByTitle("Flat list").click()
  await expect(names).toHaveText(paths)
  expect(new Set(await positions()).size).toBe(1)
  await page.getByTitle("File tree", { exact: true }).click()
  await checkLevels()
  await page.setViewportSize({ width: 390, height: 844 })
  await page.getByTitle("Toggle file tree (b)").click()
  await checkLevels()
  await tree.getByTitle(paths[5], { exact: true }).click()
  await expect(tree).toHaveCount(0)
  await expect(page.locator(".pinned .fileHeader strong")).toHaveText(paths[5])
})
test("an oversized branch leaves shallow counts visible and its own controls reachable", async ({
  page,
}) => {
  const files = Array.from({ length: 9 }, (_, depth) => ({
    ...snapshot.files[0],
    filename: "dir/".repeat(depth) + "index.ts",
  }))
  const deep = files.at(-1)!
  deep.additions = 1234567
  deep.deletions = 8765432
  await load(page, { ...snapshot, files })
  const tree = page.locator(".treeList")
  const check = tree.getByLabel("Mark " + deep.filename + " viewed")
  await expect(check).toBeAttached()
  for (let i = 0; i < 3; i++) await page.keyboard.press("[")
  await expect(tree.getByTitle("index.ts", { exact: true }).locator(".stats")).toBeInViewport({ ratio: 1 })
  await expect(tree.getByLabel("Mark index.ts viewed")).toBeInViewport({ ratio: 1 })
  await check.click()
  await expect(check).toBeChecked()
  await expect(check).toBeInViewport({ ratio: 1 })
  await expect(tree.getByTitle(deep.filename, { exact: true }).locator(".stats")).toBeInViewport({
    ratio: 1,
  })
})
test("compact folders collapse by their displayed paths and filtering preserves folds", async ({
  page,
}) => {
  const paths = ["src/cache/index.rs", "tests/unit/cache/index.rs", "README.md"]
  await load(page, { ...snapshot, files: paths.map((filename) => ({ ...snapshot.files[0], filename })) })
  const tree = page.locator(".treeList")
  const files = tree.locator(".filename")
  const tests = tree.getByRole("button", { name: "tests/unit/cache", exact: true })
  await expect(tests).toBeVisible()
  await page.getByTitle("Collapse directories").click()
  await expect(files).toHaveText(["README.md"])
  await tests.click()
  await expect(tree.getByTitle(paths[1], { exact: true })).toBeVisible()
  await page.getByLabel("Filter files").fill("index")
  await expect(files).toHaveCount(2)
  await tests.click()
  await expect(tests).toHaveAttribute("aria-expanded", "false")
  await expect(tree.getByTitle(paths[0], { exact: true })).toBeVisible()
  await page.getByLabel("Clear filter").click()
  await expect(tests).toHaveAttribute("aria-expanded", "true")
  await expect(tree.getByTitle(paths[0], { exact: true })).toHaveCount(0)
  await page.getByTitle("Expand directories").click()
  await expect(files).toHaveCount(3)
})
test("sidebar keeps per-file and total counts readable in tree and flat views", async ({ page }) => {
  const path = "nested/chunk/" + "extra-long-name-".repeat(8) + ".rs"
  await load(page, {
    ...snapshot,
    total: 20,
    files: [
      ...snapshot.files,
      { filename: path, status: "modified", additions: 1234567, deletions: 8765432 },
    ],
  })
  const row = page.locator(".tree").getByTitle(path, { exact: true })
  await expect(row.locator(".stats b")).toHaveText(["+1234567", "−8765432"])
  await expect(page.locator(".treeTotals .stats b")).toHaveText(["+1234568", "−8765433"])
  await expect(page.locator(".treeTotals")).toContainText("2 of 20 files")
  await expect(page.locator(".tree").getByTitle("src/one.rs").locator(".stats b")).toHaveText(["+1", "−1"])
  for (let i = 0; i < 3; i++) await page.keyboard.press("[")
  for (const mode of ["Flat list", "File tree"]) {
    await page.getByTitle(mode, { exact: true }).click()
    await expect(row.locator(".stats")).toBeInViewport({ ratio: 1 })
    expect(
      await row.evaluate((b) => {
        const a = b.querySelector(".filename")!.getBoundingClientRect()
        const n = b.querySelector(".stats")!.getBoundingClientRect()
        return a.width > 15 && a.right <= n.left && n.right <= b.getBoundingClientRect().right
      }),
    ).toBe(true)
  }
  await page.getByLabel("Mark " + path + " viewed").click()
  await expect(page.getByLabel("Mark " + path + " viewed")).toBeChecked()
})
test("review keeps line side, staged text, decision, and viewed progress across reload", async ({
  page,
}) => {
  await page.getByTitle("Comment on left 44").click()
  await expect(page.getByPlaceholder("Write an inline comment…")).toBeFocused()
  await page.keyboard.type("Boundary?")
  await expect(page.getByPlaceholder("Write an inline comment…")).toHaveValue("Boundary?")
  await page.getByPlaceholder("Write an inline comment…").fill("检查缓存\nsecond line")
  await page.getByText("Stage comment").click()
  await page.getByLabel("Mark src/cache/store.rs viewed").click()
  await page.keyboard.press("r")
  await page.locator("dialog textarea").fill("Please check the boundary.")
  const changes = page.getByRole("radio", { name: "Request changes" })
  await changes.check()
  await expect(changes).toBeChecked()
  await expect(page.getByRole("dialog").getByRole("status")).toContainText("Saved")
  await expect(page.locator(".receipt")).toHaveText("Draft saved")
  await page.keyboard.press("Escape")
  await page.reload()
  await expect(page.getByLabel("Mark src/cache/store.rs viewed")).toBeChecked()
  await page.keyboard.press("r")
  await expect(page.locator("dialog textarea")).toHaveValue("Please check the boundary.")
  await expect(changes).toBeChecked()
  const downloaded = page.waitForEvent("download")
  await page.getByText("Export review").click()
  const data = JSON.parse(readFileSync(await (await downloaded).path(), "utf8"))
  expect(data.decision).toBe("RequestChanges")
  expect(data.comments).toEqual([
    [
      { head_sha: data.head, base_sha: data.base, side: "LEFT", line: 44, path: "src/cache/store.rs" },
      "检查缓存\nsecond line",
    ],
  ])
})
test("same profile write conflict does not overwrite or hide either writer", async ({ context, page }) => {
  const b = await context.newPage()
  await b.goto("./")
  await b.waitForSelector(".source")
  await page.keyboard.press("r")
  await b.keyboard.press("r")
  await page.locator("dialog textarea").fill("first")
  await expect(page.locator(".receipt")).toHaveText("Draft saved")
  await b.locator("dialog textarea").fill("second")
  await expect(b.locator(".receipt")).toContainText("Conflict")
  await expect(b.locator("dialog textarea")).toHaveValue("second")
  await page.reload()
  await page.waitForSelector(".source")
  await page.keyboard.press("r")
  await expect(page.locator("dialog textarea")).toHaveValue("first")
})
test("file jump, search, focus, stack, split and narrow layout", async ({ page }) => {
  await page.getByTitle("README.md", { exact: true }).click()
  await expect(page.locator(".fileRow.active")).toContainText("README.md")
  await page.keyboard.press("v")
  await expect(page.getByLabel("Mark README.md viewed")).toBeChecked()
  await page.keyboard.press("Home")
  await page.keyboard.press("2")
  await expect(page.locator(".split").first()).toBeVisible()
  await page.keyboard.press("/")
  await page.getByLabel("Find in changes").fill("entries.remove")
  await page.keyboard.press("Enter")
  await expect(page.locator(".cell.selected")).toContainText("entries.remove")
  await page.keyboard.press("Escape")
  await page.keyboard.press("d")
  await expect(page.locator(".metadata")).toHaveCount(0)
  await page.getByTitle("PR stack").click()
  await page.locator("dialog").getByText("Expose cache hit metrics").click()
  await expect(page.locator("h1")).toContainText("#129")
  await expect(page).toHaveURL(/\/orbit-labs\/relay\/pull\/129\?demo=1$/)
  await page.setViewportSize({ width: 390, height: 844 })
  await page.getByTitle("Toggle file tree (b)").click()
  await expect(page.locator(".tree")).toBeVisible()
  await page.locator(".tree").getByTitle("src/metrics.rs", { exact: true }).click()
  await expect(page.locator(".tree")).toHaveCount(0)
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390)
  await expect(page.locator("footer")).toBeInViewport()
})
test("read-only example routes show real selectable content", async ({ page }) => {
  await page.getByText("Activity (3)").click()
  await page.getByText("Reply", { exact: true }).first().click()
  await page.getByPlaceholder("Reply draft (local only)…").fill("draft")
  await page.getByText("6 checks passed").click()
  await page.locator("dialog").getByText("Clippy").click()
  await expect(page.locator(".plain")).toContainText("Running Clippy")
  await page.getByRole("button", { name: "Issues", exact: true }).click()
  await page.locator(".item").last().click()
  await expect(page.locator("article")).toContainText("configuration example")
  await page.getByRole("button", { name: "Code", exact: true }).click()
  await page.getByText("README.md").click()
  await expect(page.locator("pre")).toContainText("Expired entries")
})
test("snapshot loading never fetches a private repository and binds drafts to revisions", async ({
  page,
}) => {
  const api: string[] = []
  page.on("request", (req) => {
    if (req.url().includes("api.github.com")) api.push(req.url())
  })
  await load(page, snapshot)
  await expect(page.locator("h1")).toContainText("Unicode review")
  await expect(page.locator(".statusAction")).toHaveCount(0)
  await page.keyboard.press("D")
  await expect(page.locator("dialog")).toHaveCount(0)
  expect(page.url()).not.toContain(snapshot.repo)
  await page.getByTitle("Comment on right 18").click()
  await page.locator(".inlineDraft textarea").fill("Private text")
  await page.getByText("Stage comment").click()
  await expect(page.locator(".receipt")).toContainText("saved")
  await load(page, { ...snapshot, head: "changed" })
  await expect(page.locator(".sha")).toContainText("changed")
  await expect(page.locator(".inlineDraft")).toHaveCount(0)
  await load(page, snapshot)
  await expect(page.locator(".inlineDraft")).toContainText("Private text")
  expect(api).toEqual([])
})
test("million-row comparison mounts a bounded window and finds the final source line", async ({ page }) => {
  test.setTimeout(60000)
  const N = 1000000
  const patch = "@@ -0,0 +1," + N + " @@\n" + "+a\n".repeat(N - 1) + "+last needle"
  await load(page, {
    ...snapshot,
    files: [{ filename: "large.txt", status: "added", additions: N, deletions: 0, patch }],
  })
  await expect(page.locator("h1")).toContainText("Unicode review", { timeout: 30000 })
  await page.keyboard.press("/")
  await page.getByLabel("Find in changes").fill("last needle")
  await page.keyboard.press("Enter")
  await expect(page.locator(".cell.selected")).toContainText("1000000", { timeout: 15000 })
  await expect(page.locator(".cell.selected")).toBeInViewport()
  expect(await page.locator(".source").count()).toBeLessThan(600)
  await expect(page.locator(".pinned .fileHeader")).toContainText("large.txt")
  await expect(page.locator(".fileHeader")).toHaveCount(1)
  await page.locator(".pinned .fileHeader").getByLabel("Fold large.txt").click()
  await expect(page.locator(".source")).toHaveCount(0)
  await expect(page.locator(".fileHeader")).toBeInViewport()
})

const upload = "https://github.com/user-attachments/assets/e41b8450-b627-4ba7-a6bc-f1e18762600f"
const diagram = readFileSync("src/cache-read.svg")
test("saved GitHub access survives reload, isolates reviews and never reaches downloads or images", async ({
  page,
  context,
}) => {
  const token = randomUUID()
  const cdn =
    "https://private-user-images.githubusercontent.com/123/45-" +
    upload.split("/").pop() +
    ".svg?temporary=1"
  const meta = {
    number: 21,
    title: "Private comparison",
    user: { login: "author" },
    state: "open",
    created_at: "2026-01-01",
    head: { ref: "topic", sha: "1".repeat(40) },
    base: { ref: "main", sha: "2".repeat(40), repo: { full_name: "test/fixture" } },
    changed_files: 1,
    body: "![Diagram](" + upload + ")\n\n![Logo](https://example.org/logo.svg)",
  }
  const media: string[] = []
  let exposed = false,
    privateReads = 0,
    publicReads = 0
  await context.route(/^https:/, async (r) => {
    const req = r.request(),
      url = new URL(req.url())
    const auth = req.headers().authorization
    if (req.method() !== "GET" || req.url().includes(token)) exposed = true
    if (url.origin !== "https://api.github.com") {
      if (auth || req.headers().referer) exposed = true
      media.push(url.href)
      return r.fulfill({ contentType: "image/svg+xml", body: diagram })
    }
    if (url.pathname === "/user")
      return auth === "Bearer " + token
        ? r.fulfill({ json: { login: "reader", id: 123 } })
        : r.fulfill({ status: 401 })
    if (auth === "Bearer " + token) privateReads++
    else if (!auth) publicReads++
    else exposed = true
    const full = req.headers().accept === "application/vnd.github.full+json"
    const json = url.pathname.endsWith("pulls/21")
      ? {
          ...meta,
          title: auth ? meta.title : "Public comparison",
          body: auth ? meta.body : "",
          body_html: auth && full ? '<img src="' + cdn + '">' : null,
        }
      : url.pathname.endsWith("/files")
        ? snapshot.files
        : url.pathname.endsWith("/check-runs")
          ? { total_count: 0, check_runs: [] }
          : []
    return r.fulfill({ json })
  })
  await page.locator(".goto").click()
  await page.getByText("Add GitHub token").click()
  const field = page.getByLabel("GitHub personal access token")
  await expect(field).toHaveAttribute("type", "password")
  await field.fill(randomUUID())
  await page.getByText("Save token", { exact: true }).click()
  await expect(page.getByRole("alert")).toContainText("rejected")
  await expect(field).toHaveValue("")
  await field.fill(token)
  await page.getByText("Save token", { exact: true }).click()
  await expect(page.locator(".tokenPanel")).toContainText("@reader · Saved locally")
  const download = page.waitForEvent("download")
  await page.getByRole("button", { name: "Export", exact: true }).click()
  expect(readFileSync(await (await download).path(), "utf8").includes(token)).toBe(false)
  await page.reload()
  await open(page, "test/fixture#21")
  await expect(page.locator("h1")).toContainText(meta.title)
  await expect(page.getByAltText("Diagram")).toBeVisible()
  await page.getByRole("button", { name: "Load Logo from example.org" }).click()
  await expect(page.getByAltText("Logo")).toBeVisible()
  expect(media).toEqual([cdn, "https://example.org/logo.svg"])
  expect(privateReads).toBeGreaterThan(2)
  expect(publicReads).toBe(0)
  await page.getByLabel("Mark src/one.rs viewed").click()
  await expect(page.locator(".receipt")).toContainText("saved")
  expect(new URL(page.url()).pathname).toMatch(/\/test\/fixture\/pull\/21$/)
  expect(page.url().includes(token)).toBe(false)
  await page.reload()
  await expect(page.locator("h1")).toContainText(meta.title)
  await expect(page.getByLabel("Mark src/one.rs viewed")).toBeChecked()
  expect(publicReads).toBe(0)
  const stored = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    const downloads: string[] = []
    for await (const path of root.keys()) if (path.includes("last-public")) downloads.push(path)
    async function records(name: string) {
      const db = await new Promise<IDBDatabase>((resolve) => {
        const q = indexedDB.open(name)
        q.onsuccess = () => resolve(q.result)
      })
      const values = await new Promise<any[]>((resolve) => {
        const q = db.transaction("records").objectStore("records").getAll()
        q.onsuccess = () => resolve(q.result)
      })
      db.close()
      return values
    }
    const [saved] = await records("ght-github")
    return {
      downloads,
      key: saved.key.extractable,
      encrypted: saved.data instanceof ArrayBuffer,
      history: JSON.stringify(history.state),
      text: JSON.stringify([localStorage, sessionStorage, await records("ght-user"), saved]),
    }
  })
  expect(stored.downloads).toEqual([])
  expect(stored.key).toBe(false)
  expect(stored.encrypted).toBe(true)
  expect(stored.history).not.toContain("test/fixture")
  expect(stored.text.includes(token) || stored.text.includes(cdn)).toBe(false)
  await page.getByRole("button", { name: "Pull requests", exact: true }).click()
  await expect(page.getByPlaceholder("Filter by title, @author or #number…")).toBeVisible()
  await page.goBack()
  await expect(page.locator("h1")).toContainText(meta.title)
  await expect(page.getByLabel("Mark src/one.rs viewed")).toBeChecked()
  const second = await context.newPage()
  await second.goto("./")
  await second.getByTitle("Settings (,)").click()
  await second.getByText("Remove token").click()
  await expect(page.locator(".origin")).toContainText("Demo")
  await expect(second.getByLabel("GitHub personal access token")).toBeVisible()
  expect(page.url()).not.toContain("test/fixture")
  await page.goForward()
  await expect(page.getByText(/previous GitHub session/)).toBeVisible()
  expect(publicReads).toBe(0)
  await page.reload()
  await open(page, "test/fixture#21")
  await expect(page.locator("h1")).toContainText("Public comparison")
  await expect(page.getByLabel("Mark src/one.rs viewed")).not.toBeChecked()
  expect(publicReads).toBeGreaterThan(2)
  expect(exposed).toBe(false)
})
test("tab-only access is not restored and an API redirect is never followed", async ({ page }) => {
  let redirected = false,
    deny = true
  await page.route(/^https:/, async (r) => {
    if (r.request().url() !== "https://api.github.com/user") {
      redirected = true
      return r.abort()
    }
    if (deny) return r.fulfill({ status: 302, headers: { location: "https://example.org/redirect" } })
    return r.fulfill({ json: { login: "reader", id: 123 } })
  })
  await page.getByTitle("Settings (,)").click()
  await page.getByLabel("Save in this browser").uncheck()
  const field = page.getByLabel("GitHub personal access token")
  await field.fill(randomUUID())
  await page.getByText("Use token", { exact: true }).click()
  await expect(page.getByRole("alert")).toBeVisible()
  expect(redirected).toBe(false)
  deny = false
  await field.fill(randomUUID())
  await page.getByText("Use token", { exact: true }).click()
  await expect(page.locator(".tokenPanel")).toContainText("This tab only")
  await page.reload()
  await page.getByTitle("Settings (,)").click()
  await expect(field).toBeVisible()
})
test("offline GitHub attachments work in Markdown and HTML without external reads or active markup", async ({
  page,
}) => {
  const requested: string[] = []
  await page.route(/^https:/, (route) => {
    requested.push(route.request().url())
    return route.abort()
  })
  const svg = diagram
    .toString()
    .replace("</svg>", '<image href="https://example.org/secret"/><script>parent.alert(1)</script></svg>')
  const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="
  await load(page, {
    ...snapshot,
    body:
      "![Age diagram](" +
      upload +
      ")\n\n<p align='center'><img width='56' alt='Dots' onload='alert(1)' src='dots.png'></p>\n\n![Missing](https://example.org/missing)\n\n~~~\n<img src='dots.png'>\n~~~",
    images: {
      [upload]: "data:image/svg+xml;base64," + Buffer.from(svg).toString("base64"),
      "dots.png": "data:image/png;base64," + png,
    },
  })
  await expect(page.locator(".prImage img")).toHaveCount(2)
  await expect
    .poll(() =>
      page
        .locator(".prImage img")
        .evaluateAll((els) => els.map((e) => (e as HTMLImageElement).naturalWidth)),
    )
    .toEqual([720, 1])
  await expect(page.locator(".unavailable")).toContainText("Missing")
  await expect(page.locator(".intro script,.intro img[onload]")).toHaveCount(0)
  await page.getByRole("button", { name: "Enlarge Age diagram" }).click()
  await expect(page.locator("dialog.imageZoom")).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.locator("dialog.imageZoom")).toHaveCount(0)
  await page.setViewportSize({ width: 390, height: 844 })
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth)).toBe(390)
  expect(requested).toEqual([])
})
test("public PR renders uploads and revision-pinned SVGs; off-site images require a click", async ({
  page,
}) => {
  const head = "1".repeat(40),
    raw = "https://raw.githubusercontent.com/test/fixture/" + head + "/doc/read.svg"
  const info = {
    number: 21,
    user: { login: "x" },
    title: "Pictures",
    state: "open",
    created_at: "2026-01-01",
    changed_files: 1,
    head: { sha: head, ref: "topic" },
    base: { sha: "2".repeat(40), ref: "main", repo: { full_name: "test/fixture" } },
    body:
      '<img alt="Screenshot" src="' +
      upload +
      '">\n\n![Figure](doc/read.svg)\n\n![Badge](https://example.org/figure.svg)',
  }
  const hits: string[] = []
  await page.route(/^https:/, async (r) => {
    const u = new URL(r.request().url())
    if (u.host === "api.github.com")
      return r.fulfill({
        json: u.pathname.endsWith("/pulls/21") ? info : u.pathname.endsWith("/files") ? snapshot.files : [],
      })
    hits.push(u.href)
    return r.fulfill({ contentType: "image/svg+xml", body: diagram })
  })
  await open(page, "test/fixture#21")
  await expect(page.getByAltText("Figure")).toBeVisible()
  await expect(page.getByAltText("Screenshot")).toBeVisible()
  await expect.poll(() => hits.slice().sort()).toEqual([upload, raw])
  await page.getByRole("button", { name: "Load Badge from example.org" }).click()
  await expect(page.getByAltText("Badge")).toBeVisible()
  await page.getByTitle("Toggle file tree (b)").click()
  await expect(page.getByAltText("Badge")).toBeVisible()
  expect(hits).toContain("https://example.org/figure.svg")
})
test("stale and failed REST reads cannot take over; fallback uses exact Git blobs without anchors", async ({
  page,
}) => {
  const head = "1".repeat(40),
    base = "2".repeat(40),
    old = "3".repeat(40)
  const id = (s: string) =>
    createHash("sha1")
      .update("blob " + s.length + "\0" + s)
      .digest("hex")
  const info = {
    number: 21,
    user: { login: "x" },
    title: "Public fixture",
    body: "Hello",
    state: "open",
    created_at: "2026-01-01",
    changed_files: 1,
    head: { sha: head, ref: "topic" },
    base: { sha: base, ref: "main", repo: { full_name: "test/fixture" } },
  }
  let release!: () => void
  const gate = new Promise<void>((resolve) => (release = resolve))
  let fail = false
  await page.route("https://api.github.com/**", async (route) => {
    const url = new URL(route.request().url()),
      path = url.pathname.split("fixture/")[1]
    if (path === "pulls/22") {
      await gate
      await route.fulfill({ json: { ...info, number: 22, title: "Late result" } })
      return
    }
    if (fail) {
      await route.fulfill({ status: 403 })
      return
    }
    const raw = url.searchParams.get("ref") === old ? "before\n" : "after\n"
    const content = path.endsWith(id("before\n")) ? "before\n" : "after\n"
    const json =
      path === "pulls/21"
        ? info
        : path.endsWith("/files")
          ? [{ filename: "file.txt", status: "modified", additions: 1, deletions: 1 }]
          : path.startsWith("compare/")
            ? { merge_base_commit: { sha: old } }
            : path === "contents/file.txt"
              ? { type: "file", path: "file.txt", sha: id(raw), size: raw.length }
              : path.startsWith("git/blobs/")
                ? {
                    size: content.length,
                    content: Buffer.from(content).toString("base64"),
                    encoding: "base64",
                  }
                : path.endsWith("check-runs")
                  ? { total_count: 0, check_runs: [] }
                  : []
    await route.fulfill({ json })
  })
  await open(page, "test/fixture#22")
  await expect(page.locator("main")).toContainText("Loading pull request")
  await open(page, "test/fixture#21")
  release()
  await expect(page.locator(".plain")).toContainText("@@ -1")
  await expect(page.locator(".plain")).toContainText("+after")
  await expect(page.locator(".plus")).toHaveCount(0)
  await expect(page.locator("h1")).toContainText("Public fixture")
  fail = true
  await page.getByTitle("Refresh (Shift+R)").click()
  await expect(page.locator("main")).toContainText("previous comparison")
  await expect(page.locator(".plain")).toContainText("+after")
  await page.reload()
  await expect(page.locator("h1")).toContainText("Public fixture")
  await expect(page.locator(".intro")).toContainText("Cached comparison")
  await expect(page.locator(".receipt")).not.toContainText("Loading")
})
test("unknown storage survives editing without an overwrite", async ({ page }) => {
  await page.evaluate(async () => {
    const db = await new Promise<IDBDatabase>((resolve) => {
      const q = indexedDB.open("ght-user")
      q.onsuccess = () => resolve(q.result)
    })
    const tx = db.transaction("records", "readwrite")
    tx.objectStore("records").put('{"v":99}', "settings")
    await new Promise<void>((r) => (tx.oncomplete = () => r()))
    db.close()
  })
  await page.reload()
  await page.getByTitle("Settings (,)").click()
  await expect(page.locator("dialog")).toContainText("Unreadable")
  await page.locator("dialog select").selectOption("light")
  await page.reload()
  await page.getByTitle("Settings (,)").click()
  await expect(page.locator("dialog")).toContainText("Unreadable")
  await expect(page.locator("dialog select")).toHaveValue("dark")
})
test("moved head while reading is rejected instead of silently mixing patches", async ({ page }) => {
  let head = "1".repeat(40)
  await page.route("https://api.github.com/**", async (route) => {
    const file = route.request().url().includes("/files?")
    const json = file
      ? snapshot.files
      : {
          number: 21,
          user: { login: "x" },
          title: "Never install this",
          state: "open",
          created_at: "2026-01-01",
          changed_files: 1,
          head: { sha: head, ref: "topic" },
          base: { sha: "3".repeat(40), ref: "main", repo: { full_name: "test/fixture" } },
        }
    if (file) head = "2".repeat(40)
    await route.fulfill({ json })
  })
  await open(page, "test/fixture#21")
  await expect(page.getByRole("alert")).toContainText("Comparison changed")
  await expect(page.locator(".source")).toHaveCount(0)
})
