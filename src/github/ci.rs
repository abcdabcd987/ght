//! Fixed, read-only CI routes. No log URL is accepted as an API endpoint.
use super::*;
use crate::ci::*;
use anyhow::Context;
use std::collections::BTreeSet;

const PAGES: usize = 3;
fn id(value: &Value, key: &str) -> Result<u64> {
    value[key]
        .as_u64()
        .filter(|n| *n > 0)
        .with_context(|| format!("CI missing positive {key}"))
}
fn string(value: &Value, key: &str) -> Result<String> {
    value[key]
        .as_str()
        .map(text)
        .with_context(|| format!("CI missing {key}"))
}
fn optional(value: &Value, key: &str) -> String {
    value[key].as_str().map(text).unwrap_or_default()
}
fn status(value: &Value) -> Status {
    Status::parse(
        value["status"].as_str().unwrap_or(""),
        value["conclusion"].as_str(),
    )
}
fn run(value: &Value, head: &str) -> Result<Run> {
    ensure!(
        value["head_sha"].as_str() == Some(head),
        "CI run belongs to a different head"
    );
    Ok(Run {
        key: RunKey {
            id: id(value, "id")?,
            attempt: id(value, "run_attempt")?,
        },
        workflow: id(value, "workflow_id")?,
        name: string(value, "name")?,
        title: optional(value, "display_title"),
        number: id(value, "run_number")?,
        head: head.into(),
        suite: id(value, "check_suite_id")?,
        status: status(value),
        event: optional(value, "event"),
        url: optional(value, "html_url"),
        started: optional(value, "run_started_at"),
        updated: optional(value, "updated_at"),
    })
}
impl<T: Api> GitHub<T> {
    pub fn ci_report(&self, key: ReportKey, head: &str) -> Result<CheckReport> {
        let job = self.api(
            &self.endpoint(&format!("actions/jobs/{}", key.job.id)),
            None,
        )?;
        ensure!(
            id(&job, "id")? == key.job.id
                && id(&job, "run_id")? == key.job.run.id
                && id(&job, "run_attempt")? == key.job.run.attempt
                && job["head_sha"].as_str() == Some(head),
            "Check report job identity changed"
        );
        let endpoint = self.endpoint(&format!("check-runs/{}", key.check));
        ensure!(
            job["check_run_url"]
                .as_str()
                .is_some_and(|url| url.eq_ignore_ascii_case(&self.api.resource_url(&endpoint))),
            "Check report does not belong to this job"
        );
        let value = self.api(&endpoint, None)?;
        ensure!(
            id(&value, "id")? == key.check
                && value["head_sha"].as_str() == Some(head)
                && value["check_suite"]["id"].as_u64() == Some(key.suite),
            "Check report identity changed"
        );
        let mut truncated = false;
        let mut field = |name: &str| {
            let mut chars = value["output"][name].as_str().unwrap_or("").chars();
            let text = safe_text(&chars.by_ref().take(16_384).collect::<String>());
            truncated |= chars.next().is_some();
            text
        };
        Ok(CheckReport {
            key,
            title: field("title"),
            summary: field("summary"),
            text: field("text"),
            truncated,
        })
    }
    /// Resolve a standalone URL without loading a PR or trusting its query hint.
    pub fn ci_entry(&self, target: crate::domain::ActionsTarget) -> Result<(Run, Option<JobKey>)> {
        let value = self.api(
            &self.endpoint(&format!("actions/runs/{}", target.run)),
            None,
        )?;
        ensure!(
            id(&value, "id")? == target.run,
            "CI run URL identity mismatch"
        );
        let head = value["head_sha"].as_str().context("CI run missing head")?;
        ensure!(
            head.len() == 40 && head.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid CI run head"
        );
        let latest = run(&value, head)?;
        let mut key = latest.key;
        if let Some(attempt) = target.attempt {
            ensure!(attempt <= latest.key.attempt, "CI attempt does not exist");
            key.attempt = attempt;
        }
        if let Some(job_id) = target.job {
            let job = self.api(&self.endpoint(&format!("actions/jobs/{job_id}")), None)?;
            ensure!(
                id(&job, "id")? == job_id
                    && id(&job, "run_id")? == target.run
                    && job["head_sha"].as_str() == Some(head),
                "CI job URL belongs to a different run/head"
            );
            key.attempt = id(&job, "run_attempt")?;
            ensure!(
                key.attempt <= latest.key.attempt,
                "CI job attempt exceeds latest run"
            );
        }
        let frozen = run(
            &self.api(
                &self.endpoint(&format!("actions/runs/{}/attempts/{}", key.id, key.attempt)),
                None,
            )?,
            head,
        )?;
        ensure!(
            frozen.key == key && frozen.suite == latest.suite,
            "CI URL attempt identity changed"
        );
        Ok((frozen, target.job.map(|id| JobKey { run: key, id })))
    }
    /// Preserve useful independent feeds on failure, never empty-success.
    pub fn ci_summary(&self, head: &str) -> Summary {
        self.ci_summary_progress(head, |_| {})
    }
    pub fn ci_summary_progress(&self, head: &str, mut progress: impl FnMut(Summary)) -> Summary {
        let mut result = Summary {
            loaded: true,
            ..Default::default()
        };
        if head.len() != 40 || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
            result
                .warnings
                .push("CI unavailable: invalid commit identity".into());
            return result;
        }
        let runs = self.ci_pages(
            &format!("actions/runs?head_sha={head}"),
            "workflow_runs",
            None,
        );
        match runs {
            Ok((values, partial)) => {
                for value in values {
                    match run(&value, head) {
                        Ok(run) => result.runs.push(run),
                        Err(e) => result.warnings.push(text(&e.to_string())),
                    }
                }
                if partial {
                    result
                        .warnings
                        .push("Run list is partial (300-run budget).".into());
                }
            }
            Err(e) => result
                .warnings
                .push(format!("Runs unavailable: {}", text(&e.to_string()))),
        }
        let mut partial = result.clone();
        partial.loaded = false;
        progress(partial);
        match self.ci_pages(
            &format!("commits/{head}/check-runs?filter=latest"),
            "check_runs",
            None,
        ) {
            Ok((values, partial)) => {
                for value in values {
                    let parsed = (|| -> Result<Check> {
                        ensure!(
                            value["head_sha"].as_str() == Some(head),
                            "Check belongs to a different head"
                        );
                        let suite = value["check_suite"]["id"].as_u64().filter(|n| *n > 0);
                        let run = suite.and_then(|suite| {
                            result.runs.iter().find(|r| r.suite == suite).map(|r| r.key)
                        });
                        let output = ["title", "summary", "text"]
                            .iter()
                            .filter_map(|key| value["output"][key].as_str())
                            .map(|s| {
                                let mut chars = s.chars();
                                let mut clipped =
                                    safe_text(&chars.by_ref().take(16_384).collect::<String>());
                                if chars.next().is_some() {
                                    clipped.push_str("\n[check output truncated]");
                                }
                                clipped
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        Ok(Check {
                            id: CheckId::Check(id(&value, "id")?),
                            name: string(&value, "name")?,
                            status: status(&value),
                            suite,
                            run,
                            output,
                            url: optional(&value, "details_url"),
                        })
                    })();
                    match parsed {
                        Ok(check) => result.checks.push(check),
                        Err(e) => result.warnings.push(text(&e.to_string())),
                    }
                }
                if partial {
                    result
                        .warnings
                        .push("Checks are partial (300-check budget).".into());
                }
            }
            Err(e) => result
                .warnings
                .push(format!("Checks unavailable: {}", text(&e.to_string()))),
        }
        let mut partial = result.clone();
        partial.loaded = false;
        progress(partial);
        match self.ci_pages(&format!("commits/{head}/status?"), "statuses", Some(head)) {
            Ok((values, partial)) => {
                for value in values {
                    let parsed = (|| -> Result<Check> {
                        Ok(Check {
                            id: CheckId::Legacy(id(&value, "id")?),
                            name: string(&value, "context")?,
                            status: Status::legacy(value["state"].as_str().unwrap_or("")),
                            run: None,
                            suite: None,
                            output: optional(&value, "description"),
                            url: optional(&value, "target_url"),
                        })
                    })();
                    match parsed {
                        Ok(check) => result.checks.push(check),
                        Err(e) => result.warnings.push(text(&e.to_string())),
                    }
                }
                if partial {
                    result.warnings.push("Legacy statuses are partial.".into());
                }
            }
            Err(e) => result.warnings.push(format!(
                "Legacy statuses unavailable: {}",
                text(&e.to_string())
            )),
        }
        // A startup-failed workflow can have no check/job. Retain its status,
        // but never count both a workflow fallback and its actual checks.
        for run in &result.runs {
            let latest = !result
                .runs
                .iter()
                .any(|other| other.workflow == run.workflow && other.key.id > run.key.id);
            if latest && !result.checks.iter().any(|c| c.suite == Some(run.suite)) {
                result.checks.push(Check {
                    id: CheckId::Workflow(run.key.id),
                    name: format!("{} (workflow)", run.name),
                    status: run.status,
                    run: Some(run.key),
                    suite: Some(run.suite),
                    output: String::new(),
                    url: run.url.clone(),
                });
            }
        }
        result
            .checks
            .sort_by_key(|c| (c.status != Status::Failed, c.id));
        result.runs.sort_by_key(|r| std::cmp::Reverse(r.key.id));
        result
    }
    fn ci_pages(
        &self,
        endpoint: &str,
        field: &str,
        head: Option<&str>,
    ) -> Result<(Vec<Value>, bool)> {
        self.ci_pages_progress(endpoint, field, head, |_| Ok(()))
    }
    fn ci_pages_progress(
        &self,
        endpoint: &str,
        field: &str,
        head: Option<&str>,
        mut progress: impl FnMut(&[Value]) -> Result<()>,
    ) -> Result<(Vec<Value>, bool)> {
        let mut values = Vec::new();
        let mut ids = BTreeSet::new();
        let mut expected_total = None;
        for page in 1..=PAGES {
            let response = self.api(
                &self.endpoint(&format!("{endpoint}&per_page=100&page={page}")),
                None,
            )?;
            if let Some(head) = head {
                ensure!(
                    response["sha"].as_str() == Some(head),
                    "Legacy status belongs to a different head"
                );
            }
            let total = response["total_count"]
                .as_u64()
                .context("CI missing total_count")?;
            ensure!(
                expected_total.is_none_or(|old| old == total),
                "CI count changed during pagination"
            );
            expected_total = Some(total);
            let batch = response[field]
                .as_array()
                .context("CI missing item array")?;
            ensure!(batch.len() <= 100, "CI page exceeds item budget");
            for item in batch {
                ensure!(
                    ids.insert(id(item, "id")?),
                    "Duplicate CI identity across pages"
                );
                values.push(item.clone());
            }
            ensure!(values.len() as u64 <= total, "CI items exceed total_count");
            progress(&values)?;
            if values.len() as u64 >= total {
                return Ok((values, false));
            }
            ensure!(!batch.is_empty(), "Incomplete CI page");
        }
        Ok((values, true))
    }
    pub fn ci_detail(&self, key: RunKey, head: &str) -> Result<Detail> {
        self.ci_detail_progress(key, head, |_| {})
    }
    pub fn ci_detail_progress(
        &self,
        key: RunKey,
        head: &str,
        mut progress: impl FnMut(Detail),
    ) -> Result<Detail> {
        let endpoint = self.endpoint(&format!("actions/runs/{}/attempts/{}", key.id, key.attempt));
        let current = run(&self.api(&endpoint, None)?, head)?;
        ensure!(current.key == key, "CI attempt identity changed");
        let (values, partial) = self.ci_pages_progress(
            &format!("actions/runs/{}/attempts/{}/jobs?", key.id, key.attempt),
            "jobs",
            None,
            |values| {
                let jobs = values
                    .iter()
                    .map(|value| self.ci_job(value, key, head))
                    .collect::<Result<Vec<_>>>()?;
                progress(Detail {
                    run: current.clone(),
                    jobs,
                    warnings: vec!["Loading jobs; final attempt verification pending.".into()],
                });
                Ok(())
            },
        )?;
        let jobs = values
            .iter()
            .map(|value| self.ci_job(value, key, head))
            .collect::<Result<Vec<_>>>()?;
        let final_run = run(&self.api(&endpoint, None)?, head)?;
        ensure!(
            final_run.key == key && final_run.suite == current.suite,
            "CI attempt changed during pagination"
        );
        Ok(Detail {
            run: final_run,
            jobs,
            warnings: if partial {
                vec!["Jobs are partial (300-job budget).".into()]
            } else {
                Vec::new()
            },
        })
    }
    pub(super) fn ci_job(&self, value: &Value, key: RunKey, head: &str) -> Result<Job> {
        ensure!(
            value["run_id"].as_u64() == Some(key.id)
                && value["head_sha"].as_str() == Some(head)
                && value
                    .get("run_attempt")
                    .is_none_or(|attempt| attempt.as_u64() == Some(key.attempt)),
            "CI job belongs to a different run/attempt/head"
        );
        let step_values = value["steps"].as_array().context("CI job missing steps")?;
        ensure!(step_values.len() <= 300, "CI step budget exceeded");
        let mut numbers = BTreeSet::new();
        let mut steps = Vec::new();
        for step in step_values {
            let number = id(step, "number")?;
            ensure!(numbers.insert(number), "Duplicate CI step");
            steps.push(Step {
                number,
                name: string(step, "name")?,
                status: status(step),
                started: optional(step, "started_at"),
                completed: optional(step, "completed_at"),
            });
        }
        // Correlation is optional, but only the exact expected resource URL
        // can grant it. It is never used as an arbitrary request URL.
        let check_id = value["check_run_url"].as_str().and_then(|url| {
            let n = url
                .rsplit('/')
                .next()?
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)?;
            url.eq_ignore_ascii_case(
                &self
                    .api
                    .resource_url(&self.endpoint(&format!("check-runs/{n}"))),
            )
            .then_some(n)
        });
        Ok(Job {
            key: JobKey {
                run: key,
                id: id(value, "id")?,
            },
            name: string(value, "name")?,
            status: status(value),
            check_id,
            steps,
            runner: optional(value, "runner_name"),
            started: optional(value, "started_at"),
            completed: optional(value, "completed_at"),
            archive_name: value["name"]
                .as_str()
                .filter(|name| crate::domain::safe_text(name) == *name)
                .and_then(super::ci_logs::archive_job_name),
        })
    }
    pub fn ci_log(&self, key: JobKey, head: &str) -> Result<Log> {
        // Independently qualify job membership before reading its raw logs.
        let job = self.api(&self.endpoint(&format!("actions/jobs/{}", key.id)), None)?;
        ensure!(
            id(&job, "id")? == key.id
                && job["run_id"].as_u64() == Some(key.run.id)
                && job["run_attempt"].as_u64() == Some(key.run.attempt)
                && job["head_sha"].as_str() == Some(head),
            "CI log target changed"
        );
        ensure!(
            job["status"].as_str() == Some("completed"),
            "Live console logs unavailable; waiting for job completion"
        );
        let bytes = self
            .api
            .bytes(&self.endpoint(&format!("actions/jobs/{}/logs", key.id)))?;
        Ok(Log::parse(&bytes))
    }
}
