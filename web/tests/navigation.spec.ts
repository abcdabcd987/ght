import { test, expect, type Page } from "@playwright/test"
import { readFileSync } from "node:fs"
import { createHash, randomUUID } from "node:crypto"

async function open(page: Page, url: string) {
  await page.locator(".goto").click()
  await page.getByLabel("Repository or URL").fill(url)
  await page.getByRole("button", { name: "Open", exact: true }).click()
}

const fixture = "test/fixture"
const meta = {
  number: 21,
  title: "Cache consistency",
  user: { login: "dev" },
  state: "open",
  created_at: "2026-01-01",
  head: { ref: "topic", sha: "a".repeat(40) },
  base: { ref: "main", sha: "b".repeat(40), repo: { full_name: fixture } },
  changed_files: 1,
  body: "Read a comparison",
}

test("a different tab-only connection cannot replay prior private history", async ({ page }) => {
  const reads: string[] = []
  let id = 0
  await page.route("https://api.github.com/**", (r) => {
    const path = new URL(r.request().url()).pathname
    if (path === "/user") return r.fulfill({ json: { login: "reader", id: ++id } })
    reads.push(path)
    return r.fulfill({ json: [] })
  })
  const settings = page.getByTitle("Settings (,)")
  async function connect() {
    await page.getByLabel("Save in this browser").uncheck()
    await page.getByLabel("GitHub personal access token").fill(randomUUID())
    await page.getByRole("button", { name: "Use token" }).click()
    await expect(page.locator(".tokenPanel")).toContainText("This tab only")
    await page.keyboard.press("Escape")
  }
  await page.goto("./")
  await settings.click()
  await connect()
  await open(page, fixture)
  await expect(page.locator(".browse")).toContainText("No matching items")
  await page.getByRole("button", { name: "Issues", exact: true }).click()
  await expect(page.locator(".browse")).toContainText("No matching items")
  await settings.click()
  await page.getByText("Remove token").click()
  await connect()
  await page.goBack()
  await expect(page.getByText(/previous GitHub session/)).toBeVisible()
  expect(reads).toEqual(["/repos/test/fixture/pulls", "/repos/test/fixture/issues"])
})

test("GitHub and ght links, tab navigation, reload and history use the same PR path", async ({
  page,
  context,
  baseURL,
}) => {
  const url = baseURL + fixture + "/pull/21"
  const api: string[] = []
  await context.route("https://api.github.com/**", async (r) => {
    const path = new URL(r.request().url()).pathname.split("fixture/")[1]
    api.push(path)
    const json =
      path === "pulls/21"
        ? meta
        : path === "pulls/21/files"
          ? [
              {
                filename: "one.rs",
                status: "added",
                additions: 1,
                deletions: 0,
                patch: "@@ -0,0 +1 @@\n+pub fn one() {}",
              },
            ]
          : path === "pulls" || path === "issues"
            ? [meta]
            : path === "issues/21"
              ? meta
              : path.endsWith("check-runs")
                ? { total_count: 0, check_runs: [] }
                : []
    await r.fulfill({ json })
  })
  await page.goto("./")
  await open(page, "https://GitHub.com/Test/Fixture/pull/21?tracking=ignored#discussion")
  await expect(page).toHaveURL(url)
  await expect(page.locator(".source").first()).toContainText("pub fn one")
  const filesRead = () => api.filter((path) => path === "pulls/21/files").length
  const initial = filesRead()
  await page.keyboard.press("d")
  await expect(page).toHaveURL(url + "/files")
  await expect(page.locator(".intro")).toHaveCount(0)
  expect(filesRead()).toBe(initial)
  await page.reload()
  await expect(page.locator(".source").first()).toContainText("pub fn one")
  await expect(page.locator(".intro")).toHaveCount(0)
  await page.getByRole("button", { name: "PR description", exact: true }).click()
  await expect(page).toHaveURL(url)
  await expect(page.locator("h1")).toContainText(meta.title)
  // A saved offset in /files must not hide the description at the bare PR URL.
  await page.keyboard.press("d")
  await expect(page).toHaveURL(url + "/files")
  await page.getByRole("button", { name: "Pull requests", exact: true }).click()
  await expect(page).toHaveURL(baseURL + fixture + "/pulls")
  await page.getByRole("button", { name: "Open pull request" }).click()
  await expect(page).toHaveURL(url)
  await expect(page.locator("h1")).toContainText(meta.title)
  await page.goBack()
  await expect(page.locator(".browse h2")).toHaveText("Pull requests")
  await page.goForward()
  await expect(page.locator("h1")).toContainText(meta.title)
  await page.reload()
  await expect(page.locator("h1")).toContainText("#21")
  await page.getByRole("button", { name: "Issues", exact: true }).click()
  await expect(page).toHaveURL(baseURL + fixture + "/issues")
  await page.locator(".item").first().click()
  await expect(page).toHaveURL(baseURL + fixture + "/issues/21")
  await page.reload()
  await expect(page.locator("article")).toContainText("Discussion")
  expect(api).toContain("issues/21")
  await open(page, url)
  await expect(page.locator("h1")).toContainText("#21")

  // Pages serves the compiled fallback at the requested URL with status 404.
  const fresh = await context.newPage()
  await fresh.route(url, (r) =>
    r.fulfill({
      status: 404,
      contentType: "text/html",
      body: readFileSync(process.env.GHT_BASE ? "dist/404.html" : "dist/index.html"),
    }),
  )
  await fresh.goto(url)
  await expect(fresh.locator(".source").first()).toContainText("pub fn one")
  await expect(fresh).toHaveURL(url)
  await fresh.close()
})

test("demo stack and Actions links stay offline and history tracks explicit selections", async ({
  page,
  baseURL,
}) => {
  const root = baseURL + "orbit-labs/relay"
  const requests: string[] = []
  await page.route("https://api.github.com/**", (r) => {
    requests.push(r.request().url())
    return r.abort()
  })
  await page.goto("./")
  await page.getByTitle("PR stack").click()
  await page.getByText("Expose cache hit metrics").click()
  await expect(page).toHaveURL(root + "/pull/129?demo=1")
  await page.reload()
  await expect(page.locator("h1")).toContainText("#129")
  await page.getByRole("button", { name: "Actions", exact: true }).click()
  await expect(page).toHaveURL(root + "/actions?demo=1&pr=129")
  await page.reload()
  await expect(page.getByText("PR #129")).toBeVisible()
  await page.locator(".item").click()
  await expect(page).toHaveURL(root + "/actions/runs/901?demo=1&pr=129")
  await page.locator(".jobs").getByText("Clippy").click()
  await expect(page).toHaveURL(root + "/actions/runs/901/job/2?demo=1&pr=129")
  await page.reload()
  await expect(page.locator(".plain")).toContainText("Running Clippy")
  await page.getByText("PR #129").click()
  await expect(page.locator("h1")).toContainText("#129")
  await page.goBack()
  await expect(page.locator(".plain")).toContainText("Running Clippy")
  expect(requests).toEqual([])
})

test("direct job links load the job's actual attempt, not a newer run", async ({ page, baseURL }) => {
  const root = baseURL + fixture + "/actions/runs/19"
  const done = { name: "Checks", status: "completed", conclusion: "success", run_attempt: 2 }
  const job = { ...done, id: 81, run_id: 19 }
  const paths: string[] = []
  await page.route("https://api.github.com/**", (r) => {
    const path = new URL(r.request().url()).pathname.split("actions/")[1]
    paths.push(path)
    if (path === "jobs/81") return r.fulfill({ json: job })
    if (path === "runs/19/attempts/2")
      return r.fulfill({ json: { ...done, id: 19, display_title: "Test run" } })
    if (path === "runs/19/attempts/2/jobs") return r.fulfill({ json: { jobs: [job] } })
    if (path === "jobs/81/logs") return r.fulfill({ body: "Attempt two" })
    return r.fulfill({ status: 404 })
  })
  await page.goto(root + "/job/81")
  await expect(page.locator(".plain")).toHaveText("Attempt two")
  expect(paths).not.toContain("runs/19")
  await page.locator(".item").click()
  await expect(page).toHaveURL(root + "/attempts/2")
  await page.reload()
  await expect(page.locator(".plain")).toHaveText("Attempt two")
  await open(page, "https://github.com/test/fixture/actions/runs/19/attempts/2")
  await expect(page).toHaveURL(root + "/attempts/2")
  await expect(page.locator(".plain")).toHaveText("Attempt two")
  await page.goto(root + "/job/9007199254740993")
  await expect(page.getByRole("alert")).toContainText("numeric range")
  expect(paths.some((p) => p.includes("9007199"))).toBe(false)
})

test("code links preserve revision and escape each path component exactly once", async ({
  page,
  baseURL,
}) => {
  const root = baseURL + fixture
  const ref = meta.base.sha
  const body = "test\n"
  const sha = createHash("sha1")
    .update("blob 5\0" + body)
    .digest("hex")
  const name = "a #1%.rs"
  await page.route("https://api.github.com/**", (r) => {
    const url = new URL(r.request().url())
    const path = url.pathname.split("fixture/")[1]
    if (path === "commits") return r.fulfill({ json: [{ sha: ref }] })
    if (path === "git/blobs/" + sha)
      return r.fulfill({
        json: { size: 5, encoding: "base64", content: Buffer.from(body).toString("base64") },
      })
    if (url.searchParams.get("ref") !== ref) return r.fulfill({ status: 404 })
    if (path === "contents")
      return r.fulfill({ json: [{ name: "src", path: "src", type: "dir", size: 0, sha: ref }] })
    if (path === "contents/src")
      return r.fulfill({ json: [{ name, path: "src/" + name, type: "file", size: 5, sha }] })
    return r.fulfill({ status: 404 })
  })
  await page.goto(root)
  await page.getByText("src", { exact: true }).click()
  await expect(page).toHaveURL(root + "/tree/" + ref + "/src")
  await page.getByText(name, { exact: true }).click()
  await expect(page).toHaveURL(root + "/blob/" + ref + "/src/a%20%231%25.rs")
  await page.reload()
  await expect(page.locator("pre")).toHaveText("test")
  await page.goBack()
  await expect(page.locator("article")).toContainText("Choose a file")
  await page.goto(root + "/blob/main/src/a%20%231%25.rs")
  await expect(page.locator("pre")).toHaveText("test")
})
