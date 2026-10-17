// Build-time data export only. This version is pinned by Hunk's upstream lockfile.
// Install with --ignore-scripts; no JavaScript runtime is needed by ght.
const fs = require("node:fs");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const root = process.argv[2];
const pinned = "3.23.0";
if (!root || JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8")).version !== pinned)
  throw new Error(`Pass @shikijs/themes ${pinned}`);
const palettes = JSON.parse(fs.readFileSync("assets/hunk-themes.json", "utf8"));
const rgb = (value, background) => {
  if (/^#[0-9a-f]{3,4}$/i.test(value)) value = "#" + [...value.slice(1)].map(c=>c+c).join("");
  if (!/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(value)) throw new Error(`Not RGB: ${value}`);
  const channels = [1,3,5].map(i=>parseInt(value.slice(i,i+2),16));
  const alpha = value.length === 9 ? parseInt(value.slice(7,9),16) : 255;
  // Ratatui has RGB foregrounds, not alpha. Flatten against the ordinary source
  // surface rather than silently discarding opacity. Diff/cursor contrast is
  // handled separately against the actually painted surface.
  return channels.map((c,i)=>Math.round((c*alpha + background[i]*(255-alpha))/255));
};
(async () => {
  const data = [];
  for (const palette of palettes) {
    const {default: theme} = await import(pathToFileURL(path.resolve(root, "dist", `${palette.id}.mjs`)));
    const rules = [];
    for (const rule of theme.tokenColors) {
      if (!rule.settings) continue;
      const {fontStyle} = rule.settings;
      const foreground = rule.settings.foreground === "inherit" ? undefined : rule.settings.foreground;
      if (!rule.scope || (!foreground && fontStyle === undefined)) continue;
      rules.push({
        scope: Array.isArray(rule.scope) ? rule.scope.join(", ") : rule.scope,
        ...(foreground ? {foreground: rgb(foreground, palette.bg)} : {}),
        ...(fontStyle === undefined ? {} : {underline: fontStyle.includes("underline")})
      });
    }
    const foreground = theme.fg || theme.colors?.["editor.foreground"] ||
      theme.tokenColors.findLast(rule=>!rule.scope && rule.settings.foreground)?.settings.foreground;
    data.push({id: palette.id, foreground: foreground ? rgb(foreground, palette.bg) : palette.fg, rules});
  }
  fs.writeFileSync("assets/syntax-themes.json", JSON.stringify(data, null, 2) + "\n");
  fs.copyFileSync(path.join(root, "LICENSE"), "licenses/shiki-MIT.txt");
  console.log(`Exported ${data.length} syntax palettes from @shikijs/themes ${pinned}`);
})().catch(error => {console.error(error); process.exitCode=1;});
