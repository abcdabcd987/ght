import { test, expect, type Page } from "@playwright/test"
import { randomUUID } from "node:crypto"

const repo = "test/inbox"
const actor = { login: "reader", id: 31 }
const meta = {
  number: 43,
  node_id: "PR_test_43",
  title: "Update metadata",
  state: "open",
  draft: true,
  head: { sha: "a".repeat(40), ref: "feature" },
  base: { sha: "b".repeat(40), ref: "main", repo: { full_name: repo } },
  changed_files: 0,
  created_at: "2026-01-01",
  user: { login: "writer" },
  body: "Preview",
}
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true })
const statusButton = (page: Page) => page.locator(".statusAction")
async function enterFilter(page: Page, name: string, text: string) {
  await button(page, name).click()
  const input = page.getByRole("combobox", { name, exact: true })
  await expect(input).toBeFocused()
  await input.fill(text)
  await input.press("Enter")
  await expect(input).not.toBeVisible()
}
async function connect(page: Page) {
  await page.goto("./")
  await page.getByTitle("Settings (,)").click()
  await page.getByLabel("GitHub personal access token").fill(randomUUID())
  await button(page, "Save token").click()
  await expect(page.locator(".tokenPanel")).toContainText("@reader")
  await page.keyboard.press("Escape")
}
async function journal(page: Page) {
  return page.evaluate(async () => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
      const q = indexedDB.open("ght-readiness")
      q.onsuccess = () => resolve(q.result)
      q.onerror = () => reject(q.error)
    })
    try {
      return await new Promise<any[]>((resolve, reject) => {
        const q = db.transaction("records").objectStore("records").getAll()
        q.onsuccess = () => resolve(q.result)
        q.onerror = () => reject(q.error)
      })
    } finally {
      db.close()
    }
  })
}

test("both readiness transitions require confirmation and a durable, revision-bound intent", async ({
  page,
}) => {
  let draft = true,
    stale = false
  const writes: string[] = []
  await page.route("https://api.github.com/**", async (r) => {
    const req = r.request(),
      path = new URL(req.url()).pathname
    if (path === "/user") return r.fulfill({ json: actor })
    if (req.method() === "POST") {
      expect(path).toBe("/graphql")
      expect(Boolean(req.headers().authorization)).toBe(true)
      const { query, variables } = req.postDataJSON()
      expect(variables.id).toBe(meta.node_id)
      expect(query).toContain(draft ? "markPullRequestReadyForReview" : "convertPullRequestToDraft")
      expect(await journal(page)).toEqual([
        { v: 1, id: variables.intent, head: meta.head.sha, draft: !draft },
      ])
      draft = !draft
      writes.push(variables.intent)
      return r.fulfill({
        json: {
          data: {
            change: {
              clientMutationId: variables.intent,
              pullRequest: { id: variables.id, isDraft: draft },
            },
          },
        },
      })
    }
    return r.fulfill({
      json: path.endsWith("pulls/43")
        ? { ...meta, draft, head: stale ? { ref: "feature", sha: "c".repeat(40) } : meta.head }
        : [],
    })
  })
  await connect(page)
  await page.goto("./" + repo + "/pull/43")
  await expect(statusButton(page)).toContainText("Mark ready")
  await button(page, "Review").click()
  const draftText = page.getByPlaceholder("Leave an overall review…")
  await draftText.fill("Only local")
  await expect(page.locator("dialog [role=status]")).toContainText("Saved")
  await page.keyboard.press("Escape")
  await page.keyboard.press("D")
  await expect(page.locator("dialog")).toContainText("test/inbox #43")
  await expect(page.locator("dialog [data-focus]")).toBeFocused()
  await page.keyboard.press("Escape")
  await statusButton(page).click()
  stale = true
  await button(page, "Mark ready for review").click()
  await expect(page.getByRole("alert")).toContainText("comparison changed")
  expect(writes).toEqual([])
  stale = false
  await button(page, "Mark ready for review").click()
  await expect(page.locator(".metadata .state")).toHaveText("Open")
  await expect(page.locator("dialog")).toHaveCount(0)
  await statusButton(page).click()
  await button(page, "Convert to draft").click()
  await expect(page.locator(".metadata .state")).toHaveText("Draft")
  expect(new Set(writes).size).toBe(2)
  expect(await journal(page)).toEqual([])
  await page.reload()
  await button(page, "Review").click()
  await expect(draftText).toHaveValue("Only local")
})

test("public readers can connect, but cannot change status; closed PRs have no action", async ({
  page,
}) => {
  const writes: string[] = []
  let state = "open"
  await page.route("https://api.github.com/**", (r) => {
    if (r.request().method() !== "GET") writes.push(r.request().method())
    return r.fulfill({ json: r.request().url().endsWith("pulls/43") ? { ...meta, state } : [] })
  })
  await page.goto("./" + repo + "/pull/43")
  await statusButton(page).click()
  await expect(page.locator("dialog")).toContainText("write access")
  await button(page, "GitHub settings").click()
  await expect(page.getByLabel("GitHub personal access token")).toBeVisible()
  state = "closed"
  await page.reload()
  await expect(page.locator(".metadata .state")).toHaveText("Closed")
  await expect(statusButton(page)).toHaveCount(0)
  await page.keyboard.press("D")
  await expect(page.locator("dialog")).toHaveCount(0)
  expect(writes).toEqual([])
})

test("uncertain changes survive reload, block replays, and reconcile without writing", async ({ page }) => {
  let writes = 0
  await page.route("https://api.github.com/**", (r) => {
    const path = new URL(r.request().url()).pathname
    if (r.request().method() === "POST") {
      writes++
      if (writes === 1) return r.abort("failed")
      return r.fulfill({ status: 403 })
    }
    return r.fulfill({ json: path === "/user" ? actor : path.endsWith("pulls/43") ? meta : [] })
  })
  await connect(page)
  await page.goto("./" + repo + "/pull/43")
  for (let i = 0; i < 2; i++) {
    await statusButton(page).click()
    await button(page, "Mark ready for review").click()
    await expect(page.getByRole("alert")).toContainText("Nothing will be retried")
    expect(await journal(page)).toHaveLength(1)
    if (i === 0) await page.reload()
  }
  await button(page, "Check GitHub").click()
  await expect(page.getByRole("alert")).toContainText("still uncertain")
  expect(await journal(page)).toHaveLength(1)
  await button(page, "Acknowledge status").click()
  await expect(page.locator("dialog")).toHaveCount(0)
  expect(writes).toBe(1)
  expect(await journal(page)).toEqual([])
  await statusButton(page).click()
  await button(page, "Mark ready for review").click()
  await expect(page.getByRole("alert")).toContainText("denied")
  expect(writes).toBe(2)
  expect(await journal(page)).toEqual([])
})

test("demo status, scoped filters and direct issue links work offline on mobile", async ({ page }) => {
  const outside: string[] = []
  await page.route(/^https:/, (r) => {
    outside.push(new URL(r.request().url()).host)
    return r.abort()
  })
  await page.goto("./")
  await statusButton(page).click()
  await button(page, "Convert to draft").click()
  await button(page, "Pull requests").click()
  await page.getByLabel("State", { exact: true }).selectOption("Draft")
  await expect(page.locator(".item")).toHaveCount(2)
  await page.keyboard.press("Escape")
  await page.keyboard.press("f")
  const text = page.locator(".searchBox")
  await expect(text).toBeFocused()
  await text.fill("metrics")
  await expect(page.locator(".item")).toHaveCount(1)
  await expect(page.locator(".item")).toContainText("#129")
  await button(page, "Issues").click()
  await expect(text).toHaveValue("")
  await button(page, "Label").click()
  await page.getByRole("option", { name: "bug", exact: true }).click()
  await expect(page.locator(".item")).toHaveCount(1)
  await expect(page.locator(".item")).toContainText("#86")
  await page.goto("./orbit-labs/relay/issues/82?demo=1")
  await expect(page.locator("article")).toContainText("eviction")
  await button(page, "All issues").click()
  await expect(page.locator(".item")).toHaveCount(1)
  await expect(page.locator(".item")).toContainText("#86")
  await button(page, "Pull requests").click()
  await page.reload()
  await expect(text).toHaveValue("metrics")
  await expect(page.getByLabel("State", { exact: true })).toHaveValue("Draft")
  await page.setViewportSize({ width: 390, height: 844 })
  await button(page, "Reset").click()
  await expect(text).toHaveValue("")
  await expect(page.locator(".item")).toHaveCount(2)
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390)
  expect(outside).toEqual([])
})

async function size(page: Page, name: string) {
  return page.evaluate(async (n) => (await (await caches.open(n)).keys()).length, name)
}

test("Author and Label stay beside status; Me is scoped and menus support keyboard and click-away", async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 680 })
  await page.goto("./orbit-labs/relay/pulls?demo=1")
  const controls = page.locator(".inboxControls")
  await expect(controls.locator("button.facet")).toHaveText(["Author", "Label"])
  await expect(page.locator(".item")).toHaveCount(2)
  expect(
    await controls
      .locator("select, button.facet")
      .evaluateAll((els) => new Set(els.map((el) => el.getBoundingClientRect().top)).size),
  ).toBe(1)
  const author = button(page, "Author")
  const menu = page.locator(".facetMenu:popover-open")
  await author.click()
  await expect(menu.getByRole("combobox")).toBeFocused()
  await expect(menu.getByRole("option")).toHaveText(["Any author", "Me@maya", "noah"])
  await page.keyboard.press("ArrowDown")
  await page.keyboard.press("ArrowDown")
  await page.keyboard.press("Enter")
  await expect(page.locator(".filterChips")).toContainText("Author: Me")
  await expect(page.locator(".item")).toContainText("#128")
  await button(page, "Label").click()
  const box = await menu.boundingBox()
  expect(box!.x + box!.width).toBeLessThanOrEqual(360)
  await menu.getByRole("combobox").fill("metrics")
  await page.keyboard.press("Escape")
  await expect(menu).toHaveCount(0)
  await expect(page.locator(".item")).toContainText("#128")
  await author.click()
  await menu.getByRole("combobox").fill("noah")
  await page.locator(".inboxTitle h2").click()
  await expect(menu).toHaveCount(0)
  await expect(page.locator(".item")).toContainText("#128")
  await page.reload()
  await expect(page.locator(".item")).toContainText("#128")
  await author.click()
  await expect(menu.getByRole("option", { selected: true })).toContainText("Me")
  await menu.getByRole("option", { name: "Any author" }).click()
  await expect(page.locator(".item")).toHaveCount(2)
  await page.goto("./orbit-labs/relay/issues?demo=1")
  await author.click()
  await menu.getByRole("option", { name: /^Me/ }).click()
  await expect(page.locator(".item")).toContainText("#82")
  await button(page, "Author: Me").click()
  await expect(page.locator(".item")).toHaveCount(2)
})

test("Me uses the connected login for repository search and exact numbers, never partial matches", async ({
  page,
}) => {
  const queries: string[] = []
  const row = { ...meta, user: actor, labels: [{ name: "bugfix" }, { name: "bug" }] }
  await page.route("https://api.github.com/**", (r) => {
    const url = new URL(r.request().url())
    if (url.pathname === "/user") return r.fulfill({ json: actor })
    if (url.pathname === "/search/issues") {
      const q = url.searchParams.get("q")!
      queries.push(q)
      return r.fulfill({
        json: {
          total_count: 1,
          incomplete_results: false,
          items: [
            {
              ...row,
              repository_url: "https://api.github.com/repos/" + repo,
              pull_request: q.includes("is:pr") ? {} : undefined,
              title: q,
            },
          ],
        },
      })
    }
    return r.fulfill({ json: url.pathname.endsWith("/pulls/43") ? row : [row] })
  })
  await connect(page)
  await page.goto("./" + repo + "/pulls")
  await expect(page.locator(".item")).toContainText(meta.title)
  await button(page, "Author").click()
  await page.getByRole("option", { name: /^Me.*reader/ }).click()
  await expect(page.locator(".item")).toContainText("author:reader")
  await page.reload()
  await expect(page.locator(".filterChips")).toContainText("Author: Me")
  await page.locator(".searchBox").fill("#43")
  await expect(page.locator(".item")).toContainText(meta.title)
  await button(page, "Reset").click()
  await expect(page.locator(".item")).toContainText(meta.title)
  await enterFilter(page, "Author", "read")
  await expect(page.locator("article h1")).toHaveText("repo:test/inbox is:pr is:open author:read #43")
  await enterFilter(page, "Label", "bug")
  await expect(page.locator(".item")).toContainText('label:"bug"')
  expect(queries.at(-1)).toBe('repo:test/inbox is:pr is:open author:read label:"bug"')
  await page.goto("./" + repo + "/issues")
  await expect(page.locator(".item")).toContainText(meta.title)
  await enterFilter(page, "Author", "@me")
  await expect(page.locator(".item")).toContainText("is:issue is:open author:reader")
})

test("old saved filters keep the author selection without applying a hidden assignee", async ({ page }) => {
  await page.goto("./orbit-labs/relay/pulls?demo=1")
  await expect(page.locator(".item")).toHaveCount(2)
  await page.evaluate(async () => {
    const saved = {
      state: "Open",
      text: "",
      author: "@noah",
      label: "",
      review: false,
      assignee: "someone-else",
    }
    await new Promise<void>((resolve, reject) => {
      const req = indexedDB.open("ght-user")
      req.onsuccess = () => {
        const tx = req.result.transaction("records", "readwrite")
        tx.objectStore("records").put(
          JSON.stringify({ v: 1, data: saved }),
          "filter:demo::orbit-labs/relay:pulls",
        )
        tx.oncomplete = () => {
          req.result.close()
          resolve()
        }
        tx.onabort = () => reject(tx.error)
      }
      req.onerror = () => reject(req.error)
    })
  })
  await page.reload()
  await expect(page.locator(".item")).toContainText("#129")
  await expect(page.locator(".inbox")).not.toContainText(/assignee|someone-else/i)
  await button(page, "Author").click()
  await expect(
    page.locator(".facetMenu:popover-open").getByRole("option", { selected: true }),
  ).toContainText("noah")
  await page.keyboard.press("Escape")
  await button(page, "Reset").click()
  await expect(page.locator(".item")).toHaveCount(2)
})

test("a long menu scrolls within short screens and Enter honors the keyboard selection", async ({
  page,
}) => {
  await page.setViewportSize({ width: 340, height: 355 })
  const labels = Array.from({ length: 35 }, (_, i) => ({ name: "area-" + i }))
  await page.route("https://api.github.com/**", (r) =>
    r.fulfill({
      json: r.request().url().includes("/search/issues")
        ? { total_count: 0, incomplete_results: false, items: [] }
        : [{ ...meta, labels }],
    }),
  )
  await page.goto("./" + repo + "/pulls")
  await expect(page.locator(".item")).toContainText(meta.title)
  await button(page, "Label").click()
  const menu = page.locator(".facetMenu:popover-open")
  await menu.getByRole("combobox").fill("area")
  await page.keyboard.press("ArrowUp")
  const last = menu.getByRole("option", { name: "area-34", exact: true })
  await expect(last).toBeInViewport({ ratio: 0.99 })
  await expect(menu).toBeInViewport({ ratio: 0.99 })
  await page.keyboard.press("Enter")
  await expect(page.locator(".filterChips")).toContainText("Label: area-34")
})

test("signed-out Me offers GitHub settings without issuing a search for a user named me", async ({
  page,
}) => {
  const paths: string[] = []
  await page.route("https://api.github.com/**", (r) => {
    paths.push(new URL(r.request().url()).pathname)
    return r.fulfill({ json: [] })
  })
  await page.goto("./" + repo + "/pulls")
  await expect(page.locator(".inbox")).toContainText("No matching items")
  await button(page, "Author").click()
  await page.getByRole("option", { name: /Me.*Connect GitHub/ }).click()
  await expect(page.getByLabel("GitHub personal access token")).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.locator(".filterChips")).toHaveCount(0)
  expect(paths).toEqual(["/repos/test/inbox/pulls"])
  await enterFilter(page, "Author", "m")
  await expect(page.locator(".filterChips")).toContainText("Author: m")
  await expect(page.getByLabel("GitHub personal access token")).not.toBeVisible()
})

test("search spans the repository and reuses encrypted results offline", async ({ page }) => {
  let mode = "ok"
  const calls: string[] = []
  const entry = {
    ...meta,
    title: "Sensitive title",
    repository_url: "https://api.github.com/repos/" + repo,
    pull_request: { merged_at: null },
  }
  await page.route("https://api.github.com/**", (r) => {
    const url = new URL(r.request().url())
    if (url.pathname === "/user") return r.fulfill({ json: actor })
    if (url.pathname === "/search/issues") {
      calls.push(url.searchParams.get("q")!)
      if (mode === "offline") return r.abort()
      if (mode === "denied") return r.fulfill({ status: 403 })
      return r.fulfill({ json: { total_count: 1, incomplete_results: false, items: [entry] } })
    }
    return r.fulfill({ json: [] })
  })
  await connect(page)
  await page.goto("./" + repo + "/pulls")
  await expect(page.locator(".inbox")).toContainText("No matching items")
  await page.getByLabel("State", { exact: true }).selectOption("Draft")
  await enterFilter(page, "Author", "writer")
  await enterFilter(page, "Label", "needs triage")
  await page.getByLabel("Review requested from me").check()
  await expect(page.locator(".item")).toContainText(entry.title)
  expect(calls.at(-1)).toBe(
    'repo:test/inbox is:pr is:open draft:true author:writer label:"needs triage" review-requested:@me',
  )
  await expect.poll(() => size(page, "ght-inboxes-v1")).toBeGreaterThanOrEqual(2)
  const plain = await page.evaluate(async () => {
    const cache = await caches.open("ght-inboxes-v1")
    return Promise.all(
      (await cache.keys()).map(async (k) => k.url + (await (await cache.match(k))!.text())),
    )
  })
  expect(plain.join("")).not.toContain(entry.title)
  expect(plain.join("")).not.toContain(repo)
  mode = "offline"
  await page.reload()
  await expect(page.locator(".inbox")).toContainText("Cached")
  await expect(page.getByRole("alert")).toContainText("did not respond")
  await expect(page.locator(".item")).toContainText(entry.title)
  const cachedCount = await size(page, "ght-inboxes-v1")
  mode = "denied"
  await page.reload()
  await expect(page.getByRole("alert")).toContainText("denied")
  await expect(page.locator(".item")).toHaveCount(0)
  await expect.poll(() => size(page, "ght-inboxes-v1")).toBe(cachedCount - 1)
})

test("refresh and late search results preserve the selected PR, including when it disappears", async ({
  page,
}) => {
  const first = { ...meta, title: "First" }
  const other = { ...meta, number: 44, title: "Other" }
  let entries = [first, other]
  let release!: () => void
  const slow = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route("https://api.github.com/**", async (r) => {
    const url = new URL(r.request().url())
    if (url.pathname === "/search/issues") {
      await slow
      return r.fulfill({ json: { total_count: 0, incomplete_results: false, items: [] } })
    }
    if (url.pathname.endsWith("/pulls/43")) return r.fulfill({ json: first })
    return r.fulfill({ json: entries })
  })
  await page.goto("./" + repo + "/pulls")
  await page.locator(".item").last().click()
  entries = [other, first]
  await page.getByTitle("Refresh (Shift+R)").click()
  await expect(page.locator(".item").first()).toContainText("Other")
  await expect(page.locator("article h1")).toContainText("Other")
  entries = [first]
  await page.keyboard.press("R")
  await expect(page.locator("article")).toContainText("#44 is no longer")
  const started = page.waitForRequest("https://api.github.com/search/issues?*")
  await page.locator(".searchBox").fill("@writer")
  await started
  await page.locator(".searchBox").fill("#43")
  await expect(page.locator("article h1")).toContainText("First")
  release()
  await expect(page.locator(".item")).toHaveCount(1)
  await expect(page.locator("article h1")).toContainText("#43")
})

test("an all-PR issue feed falls back to issue search; filters apply beyond that page", async ({
  page,
}) => {
  const query: string[] = []
  await page.route("https://api.github.com/**", (r) => {
    const url = new URL(r.request().url())
    if (url.pathname.endsWith("/comments")) return r.fulfill({ json: [] })
    if (url.pathname === "/search/issues") {
      const q = url.searchParams.get("q")!
      query.push(q)
      const row = {
        ...meta,
        draft: false,
        repository_url: "https://api.github.com/repos/" + repo,
        number: q.includes("author:") ? 702 : 701,
      }
      return r.fulfill({ json: { total_count: 1, incomplete_results: false, items: [row] } })
    }
    return r.fulfill({
      json: Array.from({ length: 50 }, (_, i) => ({ ...meta, number: i + 1, pull_request: {} })),
    })
  })
  await page.goto("./" + repo + "/issues")
  await expect(page.locator(".item")).toContainText("#701")
  await enterFilter(page, "Author", "reader")
  await expect(page.locator(".item")).toContainText("#702")
  expect(query).toEqual([
    "repo:test/inbox is:issue is:open",
    "repo:test/inbox is:issue is:open author:reader",
  ])
})

test("tab-only lists stay in memory and filters never cross accounts or repositories", async ({ page }) => {
  let id = 0
  await page.route("https://api.github.com/**", (r) => {
    const path = new URL(r.request().url()).pathname
    return r.fulfill({
      json: path === "/user" ? { ...actor, id: ++id } : path.endsWith("/pulls/43") ? meta : [],
    })
  })
  const settings = page.getByTitle("Settings (,)")
  const search = page.locator(".searchBox")
  await page.goto("./")
  await settings.click()
  for (let i = 0; i < 2; i++) {
    await page.getByLabel("Save in this browser").uncheck()
    await page.getByLabel("GitHub personal access token").fill(randomUUID())
    await button(page, "Use token").click()
    await expect(page.locator(".tokenPanel")).toContainText("This tab only")
    await page.keyboard.press("Escape")
    async function open(name: string) {
      await page.locator(".goto").click()
      await page.getByLabel("Repository or URL").fill(name)
      await button(page, "Open").click()
    }
    await open(repo)
    await expect(page.locator(".inbox")).toContainText("No matching items")
    await expect(search).toHaveValue("")
    if (i === 0) {
      await search.fill("#43")
      await expect(page.locator(".item")).toContainText(meta.title)
      await open("test/elsewhere")
      await expect(page.locator(".inbox")).toContainText("No matching items")
      await expect(search).toHaveValue("")
      await open(repo)
      await expect(search).toHaveValue("#43")
      await expect(page.locator(".item")).toContainText(meta.title)
      await settings.click()
      await button(page, "Remove token").click()
      await expect(page.getByLabel("GitHub personal access token")).toBeVisible()
    }
  }
  expect(await size(page, "ght-inboxes-v1")).toBe(0)
})

test("GitHub avatars are public, lazy, deduplicated, cached and cleared independently", async ({
  page,
}) => {
  const urls: string[] = []
  const raster = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+sL9sAAAAASUVORK5CYII=",
    "base64",
  )
  const who = { ...meta.user, avatar_url: "https://avatars.githubusercontent.com/u/901?v=4&other=discard" }
  await page.route(/^https:/, (r) => {
    const req = r.request(),
      url = new URL(req.url())
    if (url.host !== "api.github.com") {
      urls.push(req.url())
      expect(req.headers().authorization).toBeUndefined()
      expect(req.headers().referer).toBeUndefined()
      return r.fulfill({ contentType: "image/png", body: raster })
    }
    if (url.pathname === "/user") return r.fulfill({ json: actor })
    if (url.pathname.endsWith("/pulls"))
      return r.fulfill({
        json: Array.from({ length: 50 }, (_, i) => ({
          ...meta,
          number: 43 + i,
          user:
            i === 2
              ? { login: "fake", avatar_url: "https://other.example/bad" }
              : i === 49
                ? { login: "far", avatar_url: "https://avatars.githubusercontent.com/u/999?v=4" }
                : who,
        })),
      })
    if (url.pathname.endsWith("/pulls/43")) return r.fulfill({ json: { ...meta, user: who } })
    if (url.pathname.endsWith("/issues/43/comments"))
      return r.fulfill({ json: [{ id: 9, user: who, body: "Reply" }] })
    return r.fulfill({ json: [] })
  })
  await connect(page)
  await page.goto("./" + repo + "/pulls")
  await expect(page.locator("article .avatar img")).toBeVisible()
  await expect(page.locator(".item").first().locator(".avatar img")).toBeVisible()
  await expect(page.locator(".item").nth(2).locator("svg.avatar")).toBeVisible()
  await page.reload()
  await expect(page.locator("article .avatar img")).toBeVisible()
  await button(page, "Open pull request").click()
  await expect(page.locator(".metadata .avatar img")).toBeVisible()
  await expect(page.locator(".preview .avatar img")).toBeVisible()
  expect(urls).toEqual(["https://avatars.githubusercontent.com/u/901?s=64&v=4"])
  await page.getByTitle("Settings (,)").click()
  await button(page, "Clear downloads").click()
  await expect(page.locator("dialog")).toContainText("Downloads cleared")
  expect(await size(page, "ght-avatars-v1")).toBe(0)
  expect(await size(page, "ght-inboxes-v1")).toBe(0)
})
