use super::*;

#[test]
fn exact_check_report_qualifies_job_attempt_head_check_and_suite() {
    let mut api = CiApi::default();
    api.checks[0]["output"] = json!({"title":"Test results","summary":"| Suite | Result |\n|---|---|\n| Exact | Pass |","text":"Details"});
    let key = ReportKey {
        job: JobKey {
            run: RunKey {
                id: 100,
                attempt: 2,
            },
            id: 501,
        },
        check: 1001,
        suite: 100,
    };
    let report = remote(&api).ci_report(key, HEAD).unwrap();
    assert_eq!(report.key, key);
    assert!(report.summary.contains("| Exact | Pass |") && !report.truncated);
    for wrong in [
        ReportKey { check: 1002, ..key },
        ReportKey { suite: 101, ..key },
        ReportKey {
            job: JobKey {
                run: RunKey {
                    id: 100,
                    attempt: 1,
                },
                ..key.job
            },
            ..key
        },
    ] {
        assert!(remote(&api).ci_report(wrong, HEAD).is_err());
    }
    api.checks[0]["head_sha"] = json!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    assert!(remote(&api).ci_report(key, HEAD).is_err());
    api.checks[0]["head_sha"] = json!(HEAD);
    api.checks[0]["id"] = json!(123);
    assert!(remote(&api).ci_report(key, HEAD).is_err());
    api.checks[0]["id"] = json!(1001);
    api.checks[0]["output"]["summary"] = json!("x".repeat(16_385));
    assert!(remote(&api).ci_report(key, HEAD).unwrap().truncated);
}
#[test]
fn delayed_markdown_report_keeps_reading_anchor_and_failed_refresh_keeps_report() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    let key = app.ci_report_key().unwrap();
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    app.ci_receive(
        request,
        Ok(Reply::Output(OutputPage {
            output: STEP,
            token: [8; 32],
            log: Log::parse(
                (0..100)
                    .map(|i| format!("unique line {i}\n"))
                    .collect::<String>()
                    .as_bytes(),
            ),
            start: 0,
            next: None,
            total: 2000,
            source: "fixture".into(),
        })),
    );
    frame(&mut app, 120, 20);
    app.ci.view.as_mut().unwrap().tree_focus = false;
    let top = app
        .ci_cache
        .log_rows
        .iter()
        .find(|(id, _)| *id == STEP.line(45))
        .unwrap()
        .1;
    app.ci.view.as_mut().unwrap().scroll.top = top;
    frame(&mut app, 120, 20);
    let report_request = app.ci_next().unwrap();
    assert_eq!(report_request.read, Read::Report(key));
    app.ci_receive(
        report_request,
        Ok(Reply::Report(CheckReport {
            key,
            title: "Exact report".into(),
            summary: format!(
                "## Test results\n\n| Suite | Result |\n|---|---|\n| TARGET | PASS |\n\n{}",
                "Detail\n\n".repeat(30)
            ),
            text: String::new(),
            truncated: false,
        })),
    );
    let (text, _) = frame(&mut app, 120, 20);
    assert!(text.contains("unique line 45"));
    for width in [55, 120] {
        press(&mut app, KeyCode::Char('m'));
        let (_, g) = frame(&mut app, width, 20);
        assert_eq!(
            app.ci_cache
                .log_rows
                .iter()
                .find(|(id, _)| *id == STEP.line(45))
                .unwrap()
                .1,
            app.ci.view.as_ref().unwrap().scroll.top
        );
        assert!(g.ci_content.width > 0);
    }
    press(&mut app, KeyCode::Home);
    let (rendered, _) = frame(&mut app, 120, 45);
    assert!(rendered.contains("CHECK REPORT") && rendered.contains("TARGET"));
    assert!(
        !rendered.contains("| TARGET |"),
        "report uses the shared Markdown renderer"
    );
    let old = app.ci.reports[&key].value.clone();
    press(&mut app, KeyCode::Char('r'));
    let retry = app.ci_next().unwrap();
    app.ci_receive(retry, Err("permission denied".into()));
    assert_eq!(app.ci.reports[&key].value, old);
    assert!(app.ci.reports[&key].error.is_some());
}
#[test]
fn null_check_output_is_not_a_claim_about_runtime_summaries() {
    let (_dir, mut app) = fixture();
    let check = app.ci_summary().unwrap().checks[0].id;
    app.open_ci(Some(check)).unwrap();
    settle(&mut app);
    let key = app.ci_report_key().unwrap();
    app.ci.reports.insert(
        key,
        ReportSlot {
            stale: false,
            value: Some(CheckReport {
                key,
                title: String::new(),
                summary: String::new(),
                text: String::new(),
                truncated: false,
            }),
            error: None,
        },
    );
    app.ci.revision += 1;
    let (text, _) = frame(&mut app, 140, 40);
    assert!(
        text.contains("No Checks output returned")
            && text.contains("Runtime step summaries are a separate source")
    );
    assert!(app.editor.is_none() && !app.conversation.active());
}

#[test]
fn completed_progress_refreshes_an_empty_running_report_once_without_losing_log_anchor() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let job = app.ci.detail.as_ref().unwrap().jobs[2].key;
    app.ci.select_job(Some(job));
    let key = app.ci_report_key().unwrap();
    let report = CheckReport {
        key,
        title: String::new(),
        summary: String::new(),
        text: String::new(),
        truncated: false,
    };
    let request = app.ci_next().unwrap();
    assert_eq!(request.read, Read::Report(key));
    app.ci_receive(request, Ok(Reply::Report(report.clone())));
    let mut completed = app.ci.detail.clone().unwrap();
    completed.jobs[2].status = Status::Passed;
    for step in &mut completed.jobs[2].steps {
        step.status = Status::Passed;
    }
    completed.jobs[2].completed = "2026-10-17T18:21:12Z".into();
    app.ci.next = Some(Read::Detail(job.run));
    let detail = app.ci_next().unwrap();
    app.ci_receive(detail.clone(), Ok(Reply::DetailProgress(completed.clone())));
    assert!(app.ci.reports[&key].stale);
    assert!(
        app.ci_next().is_none(),
        "qualified report waits for detail completion"
    );
    app.ci_receive(detail, Ok(Reply::Detail(completed)));
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    app.ci_receive(
        request,
        Ok(Reply::Output(OutputPage {
            output: STEP,
            token: [8; 32],
            log: Log::parse(
                (0..100)
                    .map(|i| format!("line {i}\n"))
                    .collect::<String>()
                    .as_bytes(),
            ),
            start: 0,
            next: None,
            total: 1000,
            source: "fixture".into(),
        })),
    );
    frame(&mut app, 120, 20);
    let row = app
        .ci_cache
        .log_rows
        .iter()
        .find(|(g, _)| *g == STEP.line(40))
        .unwrap()
        .1;
    app.ci.view.as_mut().unwrap().scroll.top = row;
    frame(&mut app, 120, 20);
    let refresh = app.ci_next().unwrap();
    assert_eq!(refresh.read, Read::Report(key));
    app.ci_receive(
        refresh,
        Ok(Reply::Report(CheckReport {
            summary: "## Final results\n\nAll passed".into(),
            ..report
        })),
    );
    frame(&mut app, 120, 20);
    assert_eq!(
        app.ci.view.as_ref().unwrap().scroll.top,
        app.ci_cache
            .log_rows
            .iter()
            .find(|(g, _)| *g == STEP.line(40))
            .unwrap()
            .1
    );
    assert!(!app.ci.reports[&key].stale);
    app.ci.reports.get_mut(&key).unwrap().stale = true;
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Err("refresh denied".into()));
    assert!(!app.ci.reports[&key].stale);
    assert!(app.ci_next().is_none(), "failed auto refresh must not loop");
    assert!(
        app.ci.reports[&key]
            .value
            .as_ref()
            .unwrap()
            .summary
            .contains("All passed")
    );
}

#[test]
fn unavailable_check_reports_share_the_success_cache_bound() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let template = app.ci.detail.as_ref().unwrap().jobs[0].clone();
    app.ci.detail.as_mut().unwrap().jobs = (0..40)
        .map(|i| {
            let mut job = template.clone();
            job.key.id = 900 + i;
            job.check_id = Some(800 + i);
            job
        })
        .collect();
    let jobs = app
        .ci
        .detail
        .as_ref()
        .unwrap()
        .jobs
        .iter()
        .map(|j| j.key)
        .collect::<Vec<_>>();
    for (i, job) in jobs.into_iter().enumerate() {
        app.ci.select_job(Some(job));
        let request = app.ci_next().unwrap();
        assert!(matches!(request.read, Read::Report(_)));
        app.ci_receive(
            request,
            if i % 2 == 0 {
                Err("report unavailable".into())
            } else {
                Ok(Reply::Log(Log::parse(b"wrong reply")))
            },
        );
        assert!(app.ci.reports.len() <= 16);
    }
}
