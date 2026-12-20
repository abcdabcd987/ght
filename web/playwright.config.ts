import { defineConfig } from "@playwright/test"
export default defineConfig({
  testDir: "tests",
  workers: 1,
  timeout: 30000,
  expect: { timeout: 6000 },
  use: {
    baseURL: "http://127.0.0.1:4182" + (process.env.GHT_BASE ?? "/"),
    channel: "chromium",
    launchOptions: { executablePath: process.env.CHROMIUM_PATH },
    viewport: { width: 1366, height: 820 },
  },
  webServer: {
    command: "npx vite preview --host 127.0.0.1 --port 4182 --strictPort --bypass-lock",
    url: "http://127.0.0.1:4182" + (process.env.GHT_BASE ?? "/"),
  },
})
