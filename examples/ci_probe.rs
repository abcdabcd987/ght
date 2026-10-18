//! Authorized read-only smoke. Prints counts, never raw logs or signed URLs.
use anyhow::{Context, Result};
use ght::{ci::Status, github::GitHub};
use std::sync::{Arc, atomic::AtomicBool};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    anyhow::ensure!(args.len() == 3, "usage: ci_probe OWNER/REPO EXACT_HEAD_SHA");
    let github = GitHub::new(
        args[1].parse()?,
        std::env::var("GH_HOST").unwrap_or_else(|_| "github.com".into()),
        Arc::new(AtomicBool::new(false)),
    );
    let summary = github.ci_summary(&args[2]);
    println!(
        "CI read: {} checks, {} runs, {} failed checks, {} notices",
        summary.checks.len(),
        summary.runs.len(),
        summary.failed(),
        summary.warnings.len()
    );
    anyhow::ensure!(
        summary.warnings.is_empty(),
        "CI read incomplete: {:?}",
        summary.warnings
    );
    let run = summary.runs.first().context("no run for this head")?;
    let detail = github.ci_detail(run.key, &args[2])?;
    println!(
        "Exact run {} attempt {}: {} jobs, {} steps",
        run.key.id,
        run.key.attempt,
        detail.jobs.len(),
        detail.jobs.iter().map(|j| j.steps.len()).sum::<usize>()
    );
    let job = detail
        .jobs
        .iter()
        .find(|j| j.status == Status::Passed || j.status == Status::Failed)
        .context("no completed job")?;
    let log = github.ci_log(job.key, &args[2])?;
    let controls = log
        .lines
        .iter()
        .flat_map(|line| line.chars())
        .filter(|c| c.is_control())
        .count();
    println!(
        "Sanitized log: {} lines, truncated={}, remaining control characters={controls}",
        log.lines.len(),
        log.truncated
    );
    anyhow::ensure!(controls == 0, "control characters survived sanitization");
    Ok(())
}
