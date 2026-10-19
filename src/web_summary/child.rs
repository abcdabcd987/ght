//! Internal one-shot protocol. Credentials go only over a private stdin pipe;
//! stdout contains display data/errors, never the imported credential.
//! Parent owns the temporary root, including cleanup after hard cancellation.
use super::{Request, Source, Summary, browser, reader};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::{IsTerminal, Read, Write};
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize)]
pub(super) struct Input {
    pub repo: String,
    pub request: Request,
}

pub fn run() -> Result<()> {
    ensure!(
        !std::io::stdin().is_terminal() && !std::io::stdout().is_terminal(),
        "This is an internal piped worker, not an interactive import command."
    );
    let result = execute().map_err(|e| e.to_string());
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    std::io::stdout().flush()?;
    Ok(())
}
fn execute() -> Result<Vec<Summary>> {
    let mut input = Zeroizing::new(Vec::new());
    std::io::stdin()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut input)?;
    ensure!(
        input.len() <= 1024 * 1024,
        "Web-summary request exceeds the input limit"
    );
    let split = input
        .iter()
        .position(|b| *b == b'\n')
        .ok_or_else(|| anyhow::anyhow!("Invalid web-summary worker request"))?;
    // Parser error text may quote input. Never propagate it.
    let wire: Input = serde_json::from_slice(&input[..split])
        .map_err(|_| anyhow::anyhow!("Invalid web-summary worker request"))?;
    let repo = wire.repo.parse()?;
    let request = wire.request;
    ensure!(
        request.target.run.id > 0 && request.target.run.attempt > 0,
        "Invalid run/attempt"
    );
    let secret = if request.source == Source::Environment {
        let value = std::str::from_utf8(&input[split + 1..])
            .map_err(|_| anyhow::anyhow!("Invalid environment cookie encoding"))?;
        browser::validate(Zeroizing::new(value.to_owned()))?
    } else {
        ensure!(
            split + 1 == input.len(),
            "Unexpected credential for browser import"
        );
        browser::import(request.source, &request.profile)?
    };
    drop(input);
    reader::fetch(
        &repo,
        &request.target,
        secret,
        &std::sync::atomic::AtomicBool::new(false),
    )
}
