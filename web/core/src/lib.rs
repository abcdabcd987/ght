//! WASM adapter. Keep the actual source and review contract identical to ght.
#[path = "../../../src/ci/summary.rs"]
pub mod ci;
#[path = "../../../src/domain.rs"]
pub mod domain;
#[path = "../../../src/patch.rs"]
pub mod patch;

use domain::*;
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[wasm_bindgen]
pub fn destination(text: &str) -> Result<String, String> {
    let t = text.parse::<Target>().map_err(error)?;
    if t.pr.is_some_and(|v| v > u32::MAX.into())
        || t.actions.is_some_and(|a| {
            [Some(a.run), a.job, a.attempt, a.pr_hint]
                .into_iter()
                .flatten()
                .any(|id| id > 9_007_199_254_740_991)
        })
    {
        return Err("Identity exceeds the browser's numeric range".into());
    }
    Ok(
        json!({"repo":t.repo.to_string(), "pr":t.pr, "run":t.actions.map(|a| a.run),
        "attempt":t.actions.and_then(|a| a.attempt), "job":t.actions.and_then(|a| a.job)})
        .to_string(),
    )
}

#[wasm_bindgen]
pub struct Comparison(PullRequest);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    head: String,
    base: String,
    body: String,
    decision: ReviewDecision,
    comments: Vec<(LineAnchor, String)>,
}

#[wasm_bindgen]
impl Comparison {
    #[wasm_bindgen(constructor)]
    pub fn new(number: u32, head: String, base: String) -> Comparison {
        Self(PullRequest {
            summary: PrSummary {
                number: number.into(),
                title: String::new(),
                author: String::new(),
                head_sha: head,
                body: String::new(),
                url: String::new(),
            },
            base_sha: base,
            files: vec![],
            context: Default::default(),
            discussion: vec![],
            discussion_state: Default::default(),
            warnings: vec![],
            ci: None,
        })
    }

    pub fn append(&mut self, file: &str) -> Result<String, String> {
        let mut input: serde_json::Value = serde_json::from_str(file).map_err(error)?;
        let used: usize = self.0.files.iter().map(|f| f.lines.len()).sum();
        let oversize = input["patch"].as_str().is_some_and(|patch| {
            patch.len() > 16 * 1024 * 1024
                || patch.lines().count() > 1_200_000usize.saturating_sub(used)
        });
        if oversize {
            input["patch"] = serde_json::Value::Null;
        }
        let mut file = patch::parse_file(input).map_err(error)?;
        if oversize {
            file.coverage = PatchCoverage::Invalid {
                reason: "browser comparison budget exceeded".into(),
            };
        }
        if self.0.files.iter().any(|old| old.path == file.path) {
            return Err("duplicate file path".into());
        }
        let notice = file.lines.is_empty().then(|| file.coverage.explanation());
        file.patch = None;
        let count = file.lines.len();
        self.0.files.push(file);
        Ok(json!({"notice":notice,"count":count}).to_string())
    }

    /// A viewport crosses the boundary, not the entire source document.
    pub fn rows(&self, index: usize, start: usize, count: usize) -> Result<String, String> {
        let file = self.0.files.get(index).ok_or("unknown file")?;
        let end = start.saturating_add(count.min(512)).min(file.lines.len());
        let lines = file.lines.get(start..end).ok_or("invalid range")?;
        serde_json::to_string(lines).map_err(error)
    }

    pub fn anchor(&self, index: usize, row: usize, left: bool) -> Result<String, String> {
        let file = self.0.files.get(index).ok_or("unknown file")?;
        let line = file.lines.get(row).ok_or("unknown line")?;
        let side = if left { Side::Left } else { Side::Right };
        let anchor = line_anchor_on_side(
            &self.0.summary.head_sha,
            &self.0.base_sha,
            &file.path,
            line,
            side,
        )
        .ok_or("not reviewable")?;
        serde_json::to_string(&anchor).map_err(error)
    }

    pub fn find(&self, term: &str, backward: bool, file: usize, row: usize) -> Option<String> {
        let term = term.to_lowercase();
        if term.is_empty() || self.0.files.is_empty() {
            return None;
        }
        let mut found = None;
        let n = self.0.files.len();
        for offset in 0..=n {
            let i = if backward {
                (file + n - offset) % n
            } else {
                (file + offset) % n
            };
            let lines = &self.0.files[i].lines;
            for j in 0..lines.len() {
                let k = if backward { lines.len() - 1 - j } else { j };
                if offset == 0
                    && row != u32::MAX as usize
                    && (if backward { k >= row } else { k <= row })
                {
                    continue;
                }
                if lines[k].text.to_lowercase().contains(&term) {
                    found = Some(json!([i, k]).to_string());
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        found
    }

    pub fn check(&self, proposal: &str) -> Result<(), String> {
        let p: Proposal = serde_json::from_str(proposal).map_err(error)?;
        ReviewRequest::checked(&self.0, &p.head, &p.base, p.body, p.decision, p.comments)
            .map_err(error)?;
        Ok(())
    }
}
