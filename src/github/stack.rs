use super::*;
use crate::stack::{Member, Stack};
use std::collections::BTreeSet;

impl<T: Api> GitHub<T> {
    /// Two bounded read-only requests. Only a successful empty list means no stack.
    pub fn pull_request_stack(&self, number: u64) -> Result<Option<Stack>> {
        ensure!(number > 0, "Invalid PR number");
        let found = self.api(
            &self.endpoint(&format!("stacks?pull_request={number}&per_page=2")),
            None,
        )?;
        let found = found
            .as_array()
            .context("Invalid stack membership response")?;
        if found.is_empty() {
            return Ok(None);
        }
        ensure!(found.len() == 1, "Ambiguous native stack membership");
        let stack_number = found[0]["number"]
            .as_u64()
            .filter(|n| *n > 0)
            .context("Missing stack identity")?;
        let detail = self.api(&self.endpoint(&format!("stacks/{stack_number}")), None)?;
        parse(&self.repo, number, stack_number, &detail).map(Some)
    }
}
fn parse(repo: &Repo, current: u64, expected: u64, value: &Value) -> Result<Stack> {
    ensure!(
        value["number"].as_u64() == Some(expected),
        "Stack identity changed"
    );
    let entries = value["pull_requests"]
        .as_array()
        .context("Missing stack members")?;
    ensure!(
        !entries.is_empty() && entries.len() <= 200,
        "Stack outside the 1–200 member read budget"
    );
    let mut seen = BTreeSet::new();
    let members = entries
        .iter()
        .map(|entry| {
            let number = entry["number"]
                .as_u64()
                .filter(|n| *n > 0)
                .context("Invalid stack member identity")?;
            ensure!(seen.insert(number), "Duplicate stack member");
            let target: Target = entry["html_url"]
                .as_str()
                .context("Missing member URL")?
                .parse()?;
            ensure!(
                &target.repo == repo && target.pr == Some(number) && target.actions.is_none(),
                "Stack member repository mismatch"
            );
            let title = entry["title"].as_str().context("Missing member title")?;
            ensure!(title.len() <= 16_384, "Member title exceeds budget");
            Ok(Member {
                number,
                title: crate::ci::text(title),
                branch: crate::ci::text(
                    entry["head"]["ref"].as_str().unwrap_or("(deleted branch)"),
                ),
                state: PrState::from_remote(
                    entry["state"].as_str(),
                    entry["draft"].as_bool().unwrap_or(false),
                    entry["merged_at"].as_str().is_some(),
                ),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        seen.contains(&current),
        "PR membership changed while reading stack; refresh"
    );
    Ok(Stack {
        number: expected,
        base: crate::ci::text(value["base"]["ref"].as_str().unwrap_or("(unknown base)")),
        members,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/stack_api.rs"]
mod tests;
