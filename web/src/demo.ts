import { sample, type RemoteFile, type PR, type Item } from "./types"
import readPath from "./cache-read.svg?raw"
function file(filename: string, lines: string[], at = 1, context = ""): RemoteFile {
  const additions = lines.filter((l) => l.startsWith("+")).length,
    deletions = lines.filter((l) => l.startsWith("-")).length
  const n = lines.length - additions,
    m = lines.length - deletions
  return {
    filename,
    status: n === 0 ? "added" : m === 0 ? "removed" : "modified",
    additions,
    deletions,
    patch: [
      "@@ -" + (n ? at : 0) + "," + n + " +" + (m ? at : 0) + "," + m + " @@ " + context,
      ...lines,
    ].join("\n"),
  }
}
const files = [
  file(
    "src/cache/store.rs",
    [
      "     pub async fn get(&self, key: &str) -> Option<Entry> {",
      "         let entry = self.entries.get(key)?;",
      "-        if entry.is_expired() {",
      "-            self.entries.remove(key);",
      "-            return None;",
      "+        let age = entry.created_at.elapsed();",
      "+",
      "+        if age > self.ttl + self.stale_window {",
      "+            return None;",
      "+        }",
      "+",
      "+        if age > self.ttl {",
      "+            self.refresh_in_background(key);",
      "         }",
      " ",
      "         Some(entry.clone())",
      "     }",
      "+",
      "+    fn refresh_in_background(&self, key: &str) {",
      "+        if !self.pending.insert(key.to_owned()) {",
      "+            return;",
      "+        }",
      "+        let cache = self.clone();",
      "+        let key = key.to_owned();",
      "+        tokio::spawn(async move {",
      "+            cache.refresh(&key).await;",
      "+            cache.pending.remove(&key);",
      "+        });",
      "+    }",
      " }",
    ],
    42,
    "impl CacheStore {",
  ),
  file("src/cache/policy.rs", [
    "+use std::time::Duration;",
    "+",
    "+#[derive(Clone, Debug)]",
    "+pub struct CachePolicy {",
    "+    pub ttl: Duration,",
    "+    pub stale_window: Duration,",
    "+}",
    "+",
    "+impl Default for CachePolicy {",
    "+    fn default() -> Self {",
    "+        Self {",
    "+            ttl: Duration::from_secs(60),",
    "+            stale_window: Duration::from_secs(30),",
    "+        }",
    "+    }",
    "+}",
  ]),
  file("src/cache/mod.rs", [
    " mod store;",
    "+mod policy;",
    " ",
    " pub use store::CacheStore;",
    "+pub use policy::CachePolicy;",
  ]),
  file(
    "src/config.rs",
    [
      " pub struct Config {",
      "     pub cache_size: usize,",
      "-    pub ttl: Duration,",
      "+    pub policy: CachePolicy,",
      " }",
    ],
    18,
  ),
  file("src/lib.rs", [
    " pub mod cache;",
    " pub mod config;",
    "+pub use cache::CachePolicy;",
    " pub use config::Config;",
  ]),
  file(
    "tests/cache_test.rs",
    [
      " #[tokio::test]",
      " async fn expired_entry() {",
      "-    let cache = test_cache(1);",
      "+    let cache = test_cache(1, 0);",
      '     assert!(cache.get("x").await.is_none());',
      " }",
    ],
    62,
  ),
  file("tests/revalidate.rs", [
    "+use relay::cache::CacheStore;",
    "+",
    "+#[tokio::test(start_paused = true)]",
    "+async fn serves_stale_while_refreshing() {",
    "+    let cache = CacheStore::for_test(60, 30);",
    '+    cache.put("key", "old value").await;',
    "+    advance_seconds(61).await;",
    '+    let entry = cache.get("key").await.unwrap();',
    '+    assert_eq!(entry.value, "old value");',
    "+    assert_eq!(cache.pending.len(), 1);",
    "+}",
  ]),
  file(
    "Cargo.toml",
    [
      " [dependencies]",
      '-tokio = "1"',
      '+tokio = { version = "1", features = ["rt", "time"] }',
      '+dashmap = "6"',
    ],
    12,
  ),
  file(
    "README.md",
    [
      " ## Caching",
      " ",
      "-Expired entries are removed on read.",
      "+Expired entries can be served while a refresh is in flight.",
      "+Set the stale window to zero to disable this behavior.",
    ],
    24,
  ),
]
const ago = (mins: number) => new Date(Date.now() - mins * 60000).toISOString()
export const demoPR: PR = {
  ...{ repo: sample.repo },
  number: 128,
  title: "Add stale-while-revalidate to the cache",
  author: "maya",
  state: "Open",
  labels: ["cache"],
  assignees: ["noah"],
  body: "Serve stale entries while refreshing them in the background. This avoids blocking reads on cache misses and keeps refreshes deduplicated per key.",
  branch: "feat/stale-cache",
  target: "main",
  head: "3a7c82f".padEnd(40, "1"),
  base: "f370dda".padEnd(40, "0"),
  date: ago(130),
  files,
  total: files.length,
  warnings: [],
  activity: [
    {
      author: "noah",
      kind: "commented",
      date: ago(96),
      body: "What happens when multiple requests hit the same stale key?",
    },
    {
      author: "maya",
      kind: "commented",
      date: ago(72),
      body: "I added an in-flight set so only the first reader starts a refresh.",
    },
    {
      author: "elin",
      kind: "reviewed",
      date: ago(36),
      body: "Can we also cover the exact TTL boundary in the tests?",
    },
  ],
  checks: ["Rustfmt", "Clippy", "Unit tests", "Integration tests", "Build · Linux", "Build · macOS"].map(
    (name, i) => ({ name, status: "success", run: 901, job: i + 1 }),
  ),
}
export const demoPulls: Item[] = [
  demoPR,
  {
    number: 127,
    title: "Track pending cache refreshes",
    author: "noah",
    body: "Coalesce requests for each cache key.",
    state: "Merged",
    date: ago(380),
  },
  {
    number: 129,
    title: "Expose cache hit metrics",
    author: "maya",
    body: "Report fresh, stale, and missed reads separately.\n\n![Cache read timeline](cache-read.svg)",
    images: { "cache-read.svg": "data:image/svg+xml;base64," + btoa(readPath) },
    state: "Draft",
    labels: ["metrics"],
    date: ago(64),
  },
]
export const demoIssues: Item[] = [
  {
    number: 86,
    title: "Avoid blocking reads during a refresh",
    labels: ["cache", "bug"],
    assignees: ["maya"],
    author: "elin",
    body: "A slow upstream can stall concurrent readers. Serve stale entries for a bounded interval instead.",
    state: "Open",
    date: ago(120),
  },
  {
    number: 82,
    title: "Document the cache eviction policy",
    labels: ["documentation"],
    author: "noah",
    body: "Add a short example for the default policy and disabling stale reads.",
    state: "Open",
    date: ago(1400),
  },
]
export function example(number: number) {
  const item = demoPulls.find((p) => p.number === number)
  if (!item) throw Error("This PR is not in the example repository.")
  if (number === 128) return demoPR
  const next = number === 129
  return {
    ...demoPR,
    ...item,
    branch: next ? "feat/metrics" : "feat/pending",
    target: next ? "feat/stale-cache" : "main",
    activity: [],
    head: String(number).padStart(40, "0"),
    files: [
      file(
        next ? "src/metrics.rs" : "src/pending.rs",
        next
          ? ["+pub enum Hit {", "+    Fresh,", "+    Stale,", "+    Miss,", "+}"]
          : ["+use dashmap::DashSet;", "+pub type Pending = DashSet<String>;"],
      ),
    ],
    total: 1,
    checks: [],
  }
}
