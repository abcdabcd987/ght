import { defineConfig } from "vite"
import { readFileSync } from "node:fs"

export default defineConfig({
  base: process.env.GHT_BASE ?? "/",
  build: { license: { fileName: "third-party.md" } },
  plugins: [
    {
      name: "font-licenses",
      generateBundle() {
        for (const name of ["ibm-plex-sans", "jetbrains-mono"]) {
          const source = readFileSync("node_modules/@fontsource-variable/" + name + "/LICENSE", "utf8")
          this.emitFile({ type: "asset", fileName: "licenses/" + name + ".txt", source })
        }
      },
    },
  ],
})
