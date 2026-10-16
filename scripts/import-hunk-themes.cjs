// Mechanical export of pure palette functions; requires TypeScript (build tool
// only) and an explicit upstream checkout. Never runs Hunk's application.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const {execFileSync} = require("node:child_process");
const ts = require(process.env.TYPESCRIPT_PATH || "typescript");
const root = process.argv[2];
const pinned = "3958042c691a51f26d3e52c86c3da515952f098e";
if (!root || execFileSync("git", ["-C", root, "rev-parse", "HEAD"], {encoding:"utf8"}).trim() !== pinned)
  throw new Error("Pass the pinned Hunk checkout");
const read = p => fs.readFileSync(path.join(root, "packages/hunk/src", p), "utf8");
const catalog = read("core/theme/catalog.ts");
const color = read("ui/lib/color.ts");
const themes = read("ui/themes.ts");
const pure = themes.slice(themes.indexOf("const MIN_GUTTER_CONTRAST"), themes.indexOf("/** Return one ANSI palette slot"));
const source = [catalog, color, pure].join("\n").replaceAll(/^export /gm, "") +
  "\nresult = BUNDLED_SHIKI_THEME_IDS.map(id => { const t=buildShikiTheme(id); return {...t,focus:readableChromeColor(t.appearance==='light'?'#0969da':'#58a6ff',t.panel,t.panelAlt)}; });";
const context = {result: null};
vm.runInNewContext(ts.transpileModule(source, {compilerOptions:{target:ts.ScriptTarget.ES2022}}).outputText, context);
if (context.result.length !== 65) throw new Error("Unexpected catalog count");
const rgb = s => {
  if (!/^#[0-9a-f]{6}$/i.test(s)) throw new Error(`Not an RGB color: ${s}`);
  return [1,3,5].map(i=>parseInt(s.slice(i,i+2),16));
};
const mapping = {bg:"background",fg:"text",muted:"muted",accent:"accent",selection:"panelAlt",
  border:"border",panel:"panel",added:"addedSignColor",removed:"removedSignColor",
  added_bg:"addedBg",removed_bg:"removedBg",gap:"panelAlt",
  added_emphasis:"addedContentBg",removed_emphasis:"removedContentBg",focus:"focus"};
const data = context.result.map(t=>({id:t.id,appearance:t.appearance,
  ...Object.fromEntries(Object.entries(mapping).map(([k,v])=>[k,rgb(t[v])]))}));
fs.mkdirSync("assets", {recursive:true});
fs.writeFileSync("assets/hunk-themes.json", JSON.stringify(data,null,2)+"\n");
fs.mkdirSync("licenses", {recursive:true});
fs.copyFileSync(path.join(root,"LICENSE"), "licenses/hunk-MIT.txt");
console.log(`Exported ${data.length} Hunk palettes at ${pinned}`);
