use crate::ci::*;
pub fn entry(target: crate::domain::ActionsTarget) -> anyhow::Result<(Run, Option<JobKey>)> {
    anyhow::ensure!(
        (81..=100).contains(&target.run),
        "Demo Actions runs are 81–100"
    );
    let key = RunKey {
        id: target.run,
        attempt: target
            .attempt
            .unwrap_or(if target.run == 100 { 2 } else { 1 }),
    };
    let job = target
        .job
        .map(|id| {
            jobs(key)
                .into_iter()
                .find(|j| j.key.id == id)
                .map(|j| j.key)
                .ok_or_else(|| anyhow::anyhow!("Unknown demo job"))
        })
        .transpose()?;
    Ok((run(key, &crate::demo::pull_request().summary.head_sha), job))
}

fn run(key: RunKey, head: &str) -> Run {
    Run {
        key,
        workflow: 7,
        name: "CI".into(),
        title: "SAMPLE · Expire cached entries before returning them".into(),
        number: key.id - 80,
        head: head.into(),
        suite: key.id,
        status: if key.id == 100 {
            Status::Running
        } else {
            Status::Passed
        },
        event: "pull_request".into(),
        url: String::new(),
        started: "2026-10-17T18:20:00Z".into(),
        updated: "2026-10-17T18:22:00Z".into(),
    }
}
fn jobs(key: RunKey) -> Vec<Job> {
    [
        "Rust tests",
        "Clippy",
        "Build documentation",
        "Windows integration",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| {
        let status = if key.id < 100 {
            Status::Passed
        } else {
            [
                Status::Failed,
                Status::Passed,
                Status::Running,
                Status::Skipped,
            ][i]
        };
        Job {
            key: JobKey {
                run: key,
                id: key.id * 100 + key.attempt * 10 + i as u64 + 1,
            },
            name: name.into(),
            archive_name: Some(name.into()),
            status,
            check_id: Some(1000 + i as u64),
            runner: "ubuntu-latest".into(),
            started: "2026-10-17T18:20:00Z".into(),
            completed: if status.active() {
                String::new()
            } else {
                "2026-10-17T18:21:12Z".into()
            },
            steps: [
                "Set up job",
                "Checkout",
                "Install toolchain",
                "Run checks",
                "Complete job",
            ]
            .into_iter()
            .enumerate()
            .map(|(n, name)| Step {
                number: n as u64 + 1,
                name: name.into(),
                status: if n < 3 { Status::Passed } else { status },
                started: String::new(),
                completed: String::new(),
            })
            .collect(),
        }
    })
    .collect()
}
pub fn reply(request: &Request) -> Result<Reply, String> {
    let latest = RunKey {
        id: 100,
        attempt: 2,
    };
    match request.read {
        Read::Report(key)=>Ok(Reply::Report(CheckReport{key,title:"Sample test report".into(),
            summary:"## Checks\n\n| Test suite | Result |\n| --- | --- |\n| Cache behavior | Passed |\n| Expiration | Failed |\n\nSample Checks output, not a runtime step summary.".into(),
            text:String::new(),truncated:false})),
        Read::Output(output) => {
            let title = match output.output {
                OutputId::Job => "Whole job".to_string(),
                OutputId::Step { number, .. } => jobs(output.job.run)
                    .into_iter()
                    .find(|j| j.key == output.job)
                    .and_then(|j| j.steps.into_iter().find(|s| s.number == number))
                    .map_or("Step".into(), |s| s.name),
            };
            let mut bytes = format!(
                "2026-10-17T18:20:00Z SAMPLE · {title}\n2026-10-17T18:20:00.125Z ##[group]Command output\n"
            );
            for i in 1..=60 {
                bytes.push_str(&format!(
                    "2026-10-17T18:20:{:02}Z sample_line_{i:03} · completed\n",
                    i % 60
                ));
            }
            bytes.push_str("2026-10-17T18:21:00Z ##[endgroup]\n2026-10-17T18:21:01Z SAMPLE END\n");
            Ok(Reply::Output(OutputPage {
                output: output.output,
                token: [1; 32],
                log: Log::parse(bytes.as_bytes()),
                start: 0,
                next: None,
                total: bytes.len() as u64,
                source: "SAMPLE step output · not live data".into(),
            }))
        }
        Read::Summary => Ok(Reply::Summary(Summary {
            loaded: true,
            checks: jobs(latest)
                .iter()
                .map(|job| Check {
                    id: CheckId::Check(job.check_id.unwrap()),
                    name: job.name.clone(),
                    status: job.status,
                    run: Some(latest),
                    suite: Some(100),
                    output: String::new(),
                    url: String::new(),
                })
                .collect(),
            runs: vec![
                run(latest, &request.context.head),
                run(RunKey { id: 99, attempt: 1 }, &request.context.head),
            ],
            warnings: Vec::new(),
        })),
        Read::Detail(key) => Ok(Reply::Detail(Detail {
            run: run(key, &request.context.head),
            jobs: jobs(key),
            warnings: Vec::new(),
        })),
        Read::Log(key) => {
            let mut lines = format!(
                "2026-10-17T18:20:00.0000000Z SAMPLE LOG · run {} · attempt {} · job {}\n\
                 2026-10-17T18:20:00.1250000Z ##[group]Run cargo test\n",
                key.run.id, key.run.attempt, key.id
            );
            for n in 1..=60 {
                lines.push_str(&format!(
                    "2026-10-17T18:{:02}:{:02}.1250000Z  test cache_case_{n:03} ... ok\n",
                    20 + n / 60,
                    n % 60
                ));
            }
            if jobs(key.run)
                .iter()
                .any(|j| j.key == key && j.status == Status::Failed)
            {
                lines.push_str("\nfailures:\n    exact_expiration_boundary\n\nassertion failed: expired entry must not be returned\n");
            } else {
                lines.push_str("\ntest result: ok. 60 passed; 0 failed\n");
            }
            lines.push_str("2026-10-17T18:21:12Z ##[endgroup]\n");
            lines.push_str("\nSAMPLE END · GitHub job logs are downloaded when available, not live console streams.\n");
            Ok(Reply::Log(Log::parse(lines.as_bytes())))
        }
    }
}
