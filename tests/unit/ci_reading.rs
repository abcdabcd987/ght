use super::*;
use crate::{
    ci::*,
    github::{Api, GitHub},
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};

#[path = "ci_continuity.rs"]
mod continuity;
#[path = "ci_controls.rs"]
mod controls;
#[path = "ci_log_navigation.rs"]
mod navigation;
#[path = "ci_reports.rs"]
mod reports;
#[path = "ci_step_outputs.rs"]
mod step_outputs;

const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const STEP: OutputId = OutputId::Step {
    number: 4,
    position: 3,
};
fn run_value(id: u64, workflow: u64, conclusion: &str) -> Value {
    json!({"id":id,"workflow_id":workflow,"run_attempt":2,"run_number":id,"head_sha":HEAD,
        "check_suite_id":id,"name":"same name","display_title":"A change",
        "status":"completed","conclusion":conclusion,"event":"pull_request"})
}
fn check_value(id: u64) -> Value {
    json!({"id":id,"head_sha":HEAD,"name":"same name","check_suite":{"id":100},
        "status":"completed","conclusion":"success","output":{"summary":null}})
}
struct CiApi {
    checks: Vec<Value>,
    runs: Vec<Value>,
    legacy_sha: String,
    wrong_job: bool,
    changed_attempt: bool,
    bad_page: bool,
    jobs: Option<Vec<Value>>,
    jobs_read: std::cell::Cell<bool>,
    denied: bool,
    log_missing: bool,
    raw: Vec<u8>,
}
impl Default for CiApi {
    fn default() -> Self {
        Self {
            checks: vec![check_value(1001)],
            runs: vec![run_value(100, 7, "success"), run_value(99, 7, "failure")],
            legacy_sha: HEAD.into(),
            wrong_job: false,
            changed_attempt: false,
            bad_page: false,
            jobs: None,
            jobs_read: Default::default(),
            denied: false,
            log_missing: false,
            raw: b"test\t\x1b[31mFAILED\x1b[0m\n\x1b]52;c;secret\x07safe\n".to_vec(),
        }
    }
}
impl CiApi {
    fn job(&self) -> Value {
        json!({"id":501,"run_id":100,"run_attempt":if self.wrong_job {1}else{2},
            "head_sha":HEAD,"name":"job","status":"completed","conclusion":"failure",
            "check_run_url":"https://api.github.com/repos/Example/Demo/check-runs/1001",
            "steps":[{"number":1,"name":"checkout","status":"completed","conclusion":"success"},
                     {"number":4,"name":"tests","status":"completed","conclusion":"failure"}]})
    }
}
impl Api for &CiApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "CI must never POST");
        ensure!(!self.denied, "HTTP 403: CI permission denied");
        ensure!(endpoint.starts_with("repos/example/demo/"));
        let page = endpoint
            .rsplit("page=")
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1);
        let page_of = |values: &Vec<Value>, name: &str| {
            let mut batch: Vec<_> = values
                .iter()
                .skip((page - 1) * 100)
                .take(100)
                .cloned()
                .collect();
            if self.bad_page && page > 1 && !batch.is_empty() {
                batch[0]["id"] = values[0]["id"].clone();
            }
            json!({"total_count":values.len(),name:batch})
        };
        if endpoint.contains("/check-runs?") {
            return Ok(page_of(&self.checks, "check_runs"));
        }
        if endpoint.contains("/check-runs/") {
            return Ok(self.checks[0].clone());
        }
        if endpoint.contains("/status?") {
            return Ok(
                json!({"sha":self.legacy_sha,"state":"pending","total_count":0,"statuses":[]}),
            );
        }
        if endpoint.contains("/actions/runs?") {
            return Ok(page_of(&self.runs, "workflow_runs"));
        }
        if endpoint.contains("/attempts/2/jobs?") {
            self.jobs_read.set(true);
            return Ok(page_of(
                &self.jobs.clone().unwrap_or_else(|| vec![self.job()]),
                "jobs",
            ));
        }
        if endpoint.ends_with("/actions/runs/100/attempts/2") {
            let mut value = run_value(100, 7, "success");
            if self.changed_attempt && self.jobs_read.get() {
                value["run_attempt"] = json!(3);
            }
            return Ok(value);
        }
        if endpoint.ends_with("/actions/jobs/501") {
            return Ok(self.job());
        }
        anyhow::bail!("Unexpected endpoint {endpoint}")
    }
    fn bytes(&self, endpoint: &str) -> Result<Vec<u8>> {
        ensure!(endpoint == "repos/example/demo/actions/jobs/501/logs");
        ensure!(!self.log_missing, "HTTP 404: log expired or unavailable");
        Ok(self.raw.clone())
    }
}

#[test]
fn ci_absent_denied_and_missing_logs_remain_distinct_and_retry_is_explicit() {
    let mut api = CiApi {
        denied: true,
        ..Default::default()
    };
    let summary = remote(&api).ci_summary(HEAD);
    assert!(summary.loaded && summary.checks.is_empty() && summary.warnings.len() == 3);
    assert_eq!(summary.status(), Status::Unknown);
    assert!(summary.label().contains("PARTIAL"));
    api.denied = false;
    api.runs.clear();
    api.checks.clear();
    let summary = remote(&api).ci_summary(HEAD);
    assert!(summary.warnings.is_empty());
    assert!(summary.label().contains("no checks reported"));
    assert_eq!(summary.status(), Status::Unknown);
    api.log_missing = true;
    let failure = remote(&api)
        .ci_log(
            JobKey {
                run: RunKey {
                    id: 100,
                    attempt: 2,
                },
                id: 501,
            },
            HEAD,
        )
        .unwrap_err();
    assert!(failure.to_string().contains("404"));
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Err(failure.to_string()));
    settle(&mut app); // The independent check report is not a log retry.
    assert!(app.ci.log.is_none() && app.ci_next().is_none());
    assert!(frame(&mut app, 55, 12).0.contains("READ ERROR"));
    press(&mut app, KeyCode::Char('r'));
    assert!(app.ci_next().is_some());
    assert!(Log::parse(b"invalid \xff UTF-8\n").lines[0].contains('\u{fffd}'));
}
fn remote(api: &CiApi) -> GitHub<&CiApi> {
    GitHub::with_api("example/demo".parse().unwrap(), api)
}
fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    settle(&mut app);
    (dir, app)
}
fn settle(app: &mut App) {
    for _ in 0..8 {
        let Some(request) = app.ci_next() else { return };
        let reply = demo::ci_reply(&request);
        app.ci_receive(request, reply);
    }
    panic!("CI did not settle");
}
fn press(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn open_output(app: &mut App, output: OutputId) {
    frame(app, 120, 36);
    app.ci.toggle_group(output.group());
}
fn frame(app: &mut App, width: u16, height: u16) -> (String, crate::ui::Geometry) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut geometry = Default::default();
    terminal
        .draw(|f| geometry = crate::ui::draw(f, app))
        .unwrap();
    let text = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    (text, geometry)
}
fn replace_summary(app: &mut App, summary: Summary) {
    app.ci.next = Some(Read::Summary);
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Summary(summary)));
}

#[test]
fn ci_current_checks_exclude_historical_workflow_failure_and_empty_legacy_pending() {
    let mut api = CiApi::default();
    let summary = remote(&api).ci_summary(HEAD);
    assert!(summary.warnings.is_empty());
    assert_eq!(summary.failed(), 0);
    assert_eq!(summary.checks.len(), 1);
    assert_eq!(summary.status(), Status::Passed);
    assert_eq!(summary.runs.len(), 2);
    // Same display name, different workflow identity: retain its current failure.
    api.runs[1]["workflow_id"] = json!(8);
    let summary = remote(&api).ci_summary(HEAD);
    assert_eq!(summary.failed(), 1);
    assert_eq!(summary.checks.len(), 2);
    api.legacy_sha = "wrong".into();
    let summary = remote(&api).ci_summary(HEAD);
    assert!(!summary.warnings.is_empty());
    assert!(summary.label().contains('+'));
    api.runs.pop();
    assert_eq!(remote(&api).ci_summary(HEAD).status(), Status::Unknown);
}

#[test]
fn ci_current_workflow_health_cannot_be_hidden_by_successful_checks_or_old_runs() {
    let mut api = CiApi::default();
    api.runs[1]["status"] = json!("in_progress");
    assert_eq!(remote(&api).ci_summary(HEAD).status(), Status::Passed);
    api.runs[0]["status"] = json!("in_progress");
    let summary = remote(&api).ci_summary(HEAD);
    assert_eq!(summary.failed(), 0);
    assert_eq!(summary.status(), Status::Running);
    assert!(summary.label().contains("1 active runs"));
    for (outcome, status) in [
        ("failure", Status::Failed),
        ("future", Status::Unknown),
        ("cancelled", Status::Cancelled),
    ] {
        api.runs[0]["status"] = json!("completed");
        api.runs[0]["conclusion"] = json!(outcome);
        let summary = remote(&api).ci_summary(HEAD);
        assert_eq!(
            summary.failed(),
            0,
            "do not invent failed checks from workflow health"
        );
        assert_eq!(summary.status(), status);
        assert!(summary.label().contains("workflows"));
    }
}

#[test]
fn ci_pagination_duplicates_budgets_unknown_status_and_clipping_are_explicit() {
    let mut api = CiApi {
        checks: (1..=201).map(check_value).collect(),
        ..Default::default()
    };
    let summary = remote(&api).ci_summary(HEAD);
    assert_eq!(summary.checks.len(), 201);
    assert!(summary.warnings.is_empty());
    api.checks = (1..=350).map(check_value).collect();
    let summary = remote(&api).ci_summary(HEAD);
    assert_eq!(summary.checks.len(), 300);
    assert!(!summary.warnings.is_empty());
    assert_ne!(summary.status(), Status::Passed);
    api.bad_page = true;
    assert!(!remote(&api).ci_summary(HEAD).warnings.is_empty());
    api.bad_page = false;
    api.checks = vec![check_value(1)];
    api.checks[0]["status"] = json!("success");
    api.checks[0]["conclusion"] = json!("failure");
    api.checks[0]["output"]["summary"] = json!("x".repeat(16_500));
    let summary = remote(&api).ci_summary(HEAD);
    assert_eq!(summary.checks[0].status, Status::Unknown);
    assert!(
        summary.checks[0]
            .output
            .ends_with("[check output truncated]")
    );
    for conclusion in [Value::Null, json!("future")] {
        api.checks[0]["status"] = json!("completed");
        api.checks[0]["conclusion"] = conclusion;
        assert_eq!(
            remote(&api).ci_summary(HEAD).checks[0].status,
            Status::Unknown
        );
    }
    api.checks[0]["head_sha"] = json!("different");
    assert!(!remote(&api).ci_summary(HEAD).warnings.is_empty());
}

#[test]
fn ci_attempt_jobs_and_logs_are_qualified_and_controls_never_reach_text() {
    let mut api = CiApi::default();
    let key = RunKey {
        id: 100,
        attempt: 2,
    };
    let detail = remote(&api).ci_detail(key, HEAD).unwrap();
    assert_eq!(detail.jobs[0].check_id, Some(1001));
    assert_eq!(detail.jobs[0].steps[1].number, 4);
    let log = remote(&api).ci_log(detail.jobs[0].key, HEAD).unwrap();
    assert_eq!(log.lines, ["test    FAILED", "safe"]);
    assert!(!log.truncated);
    api.wrong_job = true;
    assert!(remote(&api).ci_detail(key, HEAD).is_err());
    assert!(remote(&api).ci_log(detail.jobs[0].key, HEAD).is_err());
    api.wrong_job = false;
    api.changed_attempt = true;
    api.jobs_read.set(false);
    assert!(remote(&api).ci_detail(key, HEAD).is_err());
    assert!(remote(&api).ci_detail(key, "other head").is_err());
}

#[test]
fn ci_jobs_paginate_without_names_as_identity_and_rerun_during_read_is_rejected() {
    let mut api = CiApi::default();
    let key = RunKey {
        id: 100,
        attempt: 2,
    };
    api.jobs = Some(
        (1..=201)
            .map(|id| {
                let mut job = api.job();
                job["id"] = json!(id);
                job
            })
            .collect(),
    );
    assert_eq!(remote(&api).ci_detail(key, HEAD).unwrap().jobs.len(), 201);
    api.changed_attempt = true;
    api.jobs_read.set(false);
    assert!(remote(&api).ci_detail(key, HEAD).is_err());
    api.changed_attempt = false;
    api.bad_page = true;
    assert!(remote(&api).ci_detail(key, HEAD).is_err());
    api.bad_page = false;
    let jobs = api.jobs.as_mut().unwrap();
    jobs[0]["steps"][1]["number"] = json!(1);
    assert!(remote(&api).ci_detail(key, HEAD).is_err());
}

#[test]
fn ci_refresh_keeps_expansion_in_sync_even_when_summary_is_identical() {
    let (_dir, mut app) = fixture();
    let root = app
        .sidebar_entries
        .iter()
        .position(|e| e.section() == Some(document::Section::Ci))
        .unwrap();
    app.select_sidebar(root);
    app.toggle_directory();
    assert!(app.ci.expanded);
    let generation = app.begin(&Effect::Load(42));
    app.receive(generation, Ok(Response::Loaded(demo::pull_request())));
    settle(&mut app);
    assert!(app.ci.expanded);
    assert_eq!(
        app.sidebar_entries
            .iter()
            .filter(|e| matches!(e.target, sidebar::Target::Ci(_)))
            .count(),
        4
    );
    let root = app
        .sidebar_entries
        .iter()
        .position(|e| e.section() == Some(document::Section::Ci))
        .unwrap();
    app.select_sidebar(root);
    app.toggle_directory();
    assert!(!app.ci.expanded);
    assert_eq!(
        app.sidebar_entries
            .iter()
            .filter(|e| matches!(e.target, sidebar::Target::Ci(_)))
            .count(),
        1
    );
}

#[test]
fn ci_job_poll_restores_typed_top_without_revealing_an_intentionally_offscreen_selection() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let mut detail = app.ci.detail.clone().unwrap();
    let job = detail.jobs[0].clone();
    detail.jobs = (0..40)
        .map(|i| {
            let mut job = job.clone();
            job.key.id = i + 1;
            job.name = format!("job {i}");
            job
        })
        .collect();
    app.ci.next = Some(Read::Detail(detail.run.key));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Detail(detail.clone())));
    frame(&mut app, 120, 20);
    let selected = detail.jobs[1].key;
    app.ci.select_job(Some(selected));
    app.ci.next = None;
    frame(&mut app, 120, 20);
    app.ci.view.as_mut().unwrap().tree_scroll.top = 20;
    let top = app.ci.tree.rows[20].target;
    detail.jobs.reverse();
    app.ci.next = Some(Read::Detail(detail.run.key));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Detail(detail.clone())));
    frame(&mut app, 120, 20);
    let view = app.ci.view.as_ref().unwrap();
    assert_eq!(app.ci.tree.rows[view.tree_scroll.top].target, top);
    assert_eq!(view.job, Some(selected));
    assert!(
        !view.tree_scroll.contains(
            app.ci
                .tree
                .rows
                .iter()
                .position(|r| r.target == Some(TreeTarget::Job(selected)))
                .unwrap()
        )
    );
    // A previously visible selection is kept visible when new jobs reorder it.
    app.ci.view.as_mut().unwrap().tree_scroll.top = 0;
    detail
        .jobs
        .iter_mut()
        .find(|j| j.key == selected)
        .unwrap()
        .status = Status::Passed;
    app.ci.next = Some(Read::Detail(detail.run.key));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Detail(detail.clone())));
    frame(&mut app, 120, 20);
    let view = app.ci.view.as_ref().unwrap();
    assert!(
        view.tree_scroll.contains(
            app.ci
                .tree
                .rows
                .iter()
                .position(|r| r.target == Some(TreeTarget::Job(selected)))
                .unwrap()
        )
    );
}

#[test]
fn ci_late_git_recovery_rebuilds_against_current_ci_instead_of_erasing_it() {
    use crate::{
        local::{Recovery, Snapshot},
        local_worker::{Event, Reply as LocalReply},
    };
    let (_dir, mut app) = fixture();
    app.pr.as_mut().unwrap().base_sha = "b".repeat(40);
    let mut recovered = app.pr.as_ref().unwrap().files[1].clone();
    recovered.coverage = PatchCoverage::Local;
    app.pr.as_mut().unwrap().files[1].coverage = PatchCoverage::Missing;
    app.pr.as_mut().unwrap().files[1].lines.clear();
    app.rebuild_rows();
    settle(&mut app);
    let mut projected = app.pr.as_ref().unwrap().clone();
    projected.files[1] = recovered.clone();
    let prepared = crate::projection::PreparedView::build(&projected, app.view_spec());
    let mut summary = app.pr.as_ref().unwrap().ci.clone().unwrap();
    summary.checks[0].status = Status::Passed;
    summary.warnings = (0..900).map(|i| format!("warning {i}")).collect();
    replace_summary(&mut app, summary.clone());
    let ci = app
        .rows
        .iter()
        .position(|r| r.band == Some(document::Band::Section(document::Section::Ci)))
        .unwrap();
    app.select_content(ci + 1, None);
    app.content_view.top = ci + 1;
    app.receive_local(Event {
        snapshot: Snapshot::from_pr(app.pr.as_ref().unwrap()).unwrap(),
        id: 0,
        revision: None,
        result: Ok(LocalReply::Recovered(
            app.local.revision,
            Recovery {
                files: vec![recovered],
                notes: vec![],
                projection: Some(Box::new(prepared)),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert_eq!(app.pr.as_ref().unwrap().ci.as_ref(), Some(&summary));
    assert_eq!(
        app.rows[app.cursor].band,
        Some(document::Band::Section(document::Section::Ci))
    );
    assert!(app.current_anchor().is_none());
    let changes = app
        .rows
        .iter()
        .position(|r| r.band == Some(document::Band::Section(document::Section::Changes)))
        .unwrap();
    let ci = app
        .rows
        .iter()
        .position(|r| r.band == Some(document::Band::Section(document::Section::Ci)))
        .unwrap();
    assert!(
        changes - ci < 12,
        "malformed metadata must not make a notice wall"
    );
    assert!(
        app.rows[ci..changes]
            .iter()
            .any(|r| r.text.contains("900 notices"))
    );
}

#[test]
fn ci_keys_preserve_editor_ownership_and_tiny_terminal_quit_guards_both_stores() {
    let (_dir, mut app) = fixture();
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Char('w'));
    assert!(app.ci.view.is_none());
    assert_eq!(app.editor.as_ref().unwrap().text.lines(), ["w"]);
    press(&mut app, KeyCode::Esc);
    app.open_ci(None).unwrap();
    settle(&mut app);
    let generation = app.generation;
    app.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert_eq!(app.generation, generation);
    assert!(matches!(app.ci.next, Some(Read::Detail(_))));
    for review in [true, false] {
        app.unsaved = review;
        app.conversation.unsaved = !review;
        frame(&mut app, 54, 11);
        press(&mut app, KeyCode::Char('q'));
        app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!app.quit);
    }
}

#[test]
fn ci_running_job_selection_preempts_old_log_and_partial_reads_back_off() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    let running = app.ci.detail.as_ref().unwrap().jobs[2].key;
    app.ci.select_job(Some(running));
    assert!(app.ci.pending.is_none() && app.ci.next.is_none());
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    assert!(app.ci.log.is_none());
    settle(&mut app);
    assert!(app.ci_next().is_none());
    let skipped = app.ci.detail.as_ref().unwrap().jobs[3].key;
    app.ci.select_job(Some(skipped));
    settle(&mut app);
    assert!(app.ci_next().is_none());
    assert!(frame(&mut app, 120, 36).0.contains(Status::Skipped.label()));
    press(&mut app, KeyCode::Esc);
    let mut summary = app.pr.as_ref().unwrap().ci.clone().unwrap();
    summary.checks.clear();
    summary.runs.clear();
    summary.warnings = vec!["Denied".into()];
    replace_summary(&mut app, summary);
    app.ci.summary_at -= std::time::Duration::from_secs(20);
    assert!(app.ci_next().is_none());
    app.ci.summary_at -= std::time::Duration::from_secs(11);
    assert_eq!(app.ci_next().unwrap().read, Read::Summary);
}

#[test]
fn ci_log_input_line_and_character_budgets_preserve_unicode_and_report_truncation() {
    let log = Log::parse(format!("{}\nfinal", "界".repeat(LOG_LINE_CHARS + 1)).as_bytes());
    assert!(log.truncated);
    assert!(log.lines[0].ends_with("[line truncated]"));
    assert_eq!(log.lines[1], "final");
    let log = Log::parse("x\n".repeat(LOG_LINES + 1).as_bytes());
    assert!(log.truncated);
    assert_eq!(log.lines.len(), LOG_LINES);
    assert!(Log::parse(&vec![b'x'; LOG_BYTES + 1]).truncated);
    for line in Log::parse(b"\x1b[2J\x1b]0;bad title\x07ok\x07\x00\n").lines {
        assert!(line.chars().all(|c| !c.is_control()));
        assert!(!line.contains("bad title"));
    }
}

#[test]
fn ci_section_order_tree_filter_source_ownership_and_projection_invalidation_compose() {
    let (_dir, mut app) = fixture();
    let section = |app: &App, s| {
        app.rows
            .iter()
            .position(|r| r.band == Some(document::Band::Section(s)))
            .unwrap()
    };
    assert!(section(&app, document::Section::Description) < section(&app, document::Section::Ci));
    assert!(section(&app, document::Section::Ci) < section(&app, document::Section::Changes));
    assert_eq!(
        app.sidebar_entries
            .iter()
            .filter(|e| matches!(e.target, sidebar::Target::Ci(_)))
            .count(),
        1
    );
    let root = app
        .sidebar_entries
        .iter()
        .position(|e| e.section() == Some(document::Section::Ci))
        .unwrap();
    app.select_sidebar(root);
    app.toggle_directory();
    assert_eq!(
        app.sidebar_entries
            .iter()
            .filter(|e| matches!(e.target, sidebar::Target::Ci(_)))
            .count(),
        4
    );
    app.toggle_directory();
    let row = section(&app, document::Section::Ci) + 1;
    app.select_content(row, None);
    app.content_view.top = row;
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(
        app.rows[app.cursor].band,
        Some(document::Band::Section(document::Section::Ci))
    );
    assert!(app.current_anchor().is_none());
    for key in ['c', 'o', 'F', 'V'] {
        press(&mut app, KeyCode::Char(key));
    }
    assert!(app.editor.is_none());
    let prepared =
        crate::projection::PreparedView::build(app.pr.as_ref().unwrap(), app.view_spec());
    let mut summary = app.pr.as_ref().unwrap().ci.clone().unwrap();
    summary.checks[0].status = Status::Passed;
    replace_summary(&mut app, summary);
    assert_ne!(prepared.generation, app.view_spec().generation);
    assert!(app.current_anchor().is_none());
    assert_eq!(
        app.rows[app.cursor].band,
        Some(document::Band::Section(document::Section::Ci))
    );
}

#[test]
fn ci_polls_preserve_source_and_independent_sidebar_top_and_do_not_hide_save_errors() {
    let (_dir, mut app) = fixture();
    frame(&mut app, 120, 20);
    app.jump_diff();
    let anchor = app.current_anchor().unwrap().clone();
    app.content_view.top = app.cursor;
    let last = app
        .sidebar_entries
        .iter()
        .rposition(|e| e.activity().is_some())
        .unwrap();
    app.sidebar_view.top = sidebar::row_range(&app.sidebar_entries, last).start + 1;
    app.sidebar_view.height = 2;
    let top = app.sidebar_entries[last].target.clone();
    app.status = "SAVE FAILED sentinel".into();
    let mut summary = app.pr.as_ref().unwrap().ci.clone().unwrap();
    summary.checks[0].status = Status::Passed;
    replace_summary(&mut app, summary);
    assert_eq!(app.current_anchor(), Some(&anchor));
    assert!(app.rows[app.content_view.top].contains_anchor(&anchor));
    let i = sidebar::entry_at_row(&app.sidebar_entries, app.sidebar_view.top).unwrap();
    assert_eq!(app.sidebar_entries[i].target, top);
    assert_eq!(
        app.sidebar_view.top - sidebar::row_range(&app.sidebar_entries, i).start,
        1
    );
    assert_eq!(app.status, "SAVE FAILED sentinel");
}

#[test]
fn ci_run_job_log_switching_is_modal_and_stale_callbacks_cannot_replace_selection() {
    let (_dir, mut app) = fixture();
    app.jump_diff();
    let source = app.current_anchor().unwrap().clone();
    let draft = serde_json::to_value(app.draft.as_ref().unwrap()).unwrap();
    press(&mut app, KeyCode::Char('w'));
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    let log_request = app.ci_next().unwrap();
    assert!(matches!(log_request.read, Read::Output(_)));
    press(&mut app, KeyCode::Char('w'));
    frame(&mut app, 120, 36);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    let old = app.ci.view.as_ref().unwrap().run;
    app.ci_receive(log_request.clone(), demo::ci_reply(&log_request));
    assert_eq!(app.ci.view.as_ref().unwrap().run, old);
    assert!(app.ci.log.is_none());
    settle(&mut app);
    for key in ['c', 'o', 'F', 'V', 'R', 'T', 'U', 's', 'A', 'y'] {
        press(&mut app, KeyCode::Char(key));
    }
    app.paste("must not become a draft");
    assert!(app.editor.is_none() && !app.conversation.active() && app.review_dialog.is_none());
    assert_eq!(
        serde_json::to_value(app.draft.as_ref().unwrap()).unwrap(),
        draft
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.current_anchor(), Some(&source));
    app.unsaved = true;
    press(&mut app, KeyCode::Char('w'));
    assert!(app.ci.view.is_none());
}

#[test]
fn ci_log_follow_pause_is_visible_at_minimum_width_and_resizing_does_not_resume() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    settle(&mut app);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::End);
    let (text, geometry) = frame(&mut app, 55, 12);
    assert!(text.contains("FOLLOW"));
    assert!(text.contains("saved locally"));
    crate::ui::mouse(
        &mut app,
        geometry,
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::ScrollUp,
            column: geometry.ci_content.x,
            row: geometry.ci_content.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    let (text, _) = frame(&mut app, 55, 12);
    assert!(text.contains("PAUSED"));
    let top = app.ci.view.as_ref().unwrap().scroll.top;
    frame(&mut app, 120, 36);
    assert!(!app.ci.view.as_ref().unwrap().follow);
    assert!(app.ci.view.as_ref().unwrap().scroll.top <= top);
    press(&mut app, KeyCode::End);
    assert!(frame(&mut app, 55, 12).0.contains("FOLLOW"));
    let key = app.ci.view.as_ref().unwrap().job.unwrap();
    app.ci.error = Some((Read::Log(key), "test failure".into()));
    app.ci.revision += 1;
    assert!(frame(&mut app, 55, 12).0.contains("READ ERROR"));
    app.ci.error = None;
    app.ci
        .view
        .as_mut()
        .unwrap()
        .output_pages
        .get_mut(&STEP)
        .unwrap()
        .pages
        .front_mut()
        .unwrap()
        .log
        .truncated = true;
    app.ci
        .detail
        .as_mut()
        .unwrap()
        .warnings
        .push("300-job cap".into());
    app.ci.revision += 1;
    let text = frame(&mut app, 55, 12).0;
    assert!(text.contains("TRUNCATED") && text.contains("FOLLOW") && text.contains("PARTIAL"));
}

#[test]
fn ci_final_completed_run_with_older_running_jobs_keeps_polling() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let mut detail = app.ci.detail.clone().unwrap();
    detail.run.status = Status::Passed;
    let running = detail.jobs[2].key;
    app.ci.next = Some(Read::Detail(detail.run.key));
    let request = app.ci_next().unwrap();
    app.ci_receive(request, Ok(Reply::Detail(detail.clone())));
    app.ci.select_job(Some(running));
    settle(&mut app);
    app.ci.detail_at -= std::time::Duration::from_secs(6);
    assert_eq!(app.ci_next().unwrap().read, Read::Detail(detail.run.key));
}

#[test]
fn ci_external_check_switch_clears_cache_errors_and_old_pending_log_is_preempted() {
    let (_dir, mut app) = fixture();
    let mut summary = app.pr.as_ref().unwrap().ci.clone().unwrap();
    for (id, name) in [(91, "UNIQUE_A"), (92, "UNIQUE_B")] {
        summary.checks.push(Check {
            id: CheckId::Legacy(id),
            name: name.into(),
            output: name.into(),
            run: None,
            suite: None,
            url: String::new(),
            status: Status::Passed,
        });
    }
    replace_summary(&mut app, summary);
    app.open_ci(Some(CheckId::Legacy(91))).unwrap();
    assert!(frame(&mut app, 120, 36).0.contains("UNIQUE_A"));
    press(&mut app, KeyCode::Esc);
    app.open_ci(Some(CheckId::Legacy(92))).unwrap();
    let text = frame(&mut app, 120, 36).0;
    assert!(text.contains("UNIQUE_B") && !text.contains("UNIQUE_A"));
    press(&mut app, KeyCode::Esc);
    app.open_ci(None).unwrap();
    assert_eq!(
        app.ci.view.as_ref().unwrap().check,
        Some(CheckId::Legacy(92))
    );
    app.ci
        .select_run(app.pr.as_ref().unwrap().ci.as_ref().unwrap().runs[0].key);
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    let request = app.ci_next().unwrap();
    assert!(matches!(request.read, Read::Output(_)));
    app.ci.select_job(None);
    assert!(app.ci.pending.is_none());
    assert!(app.ci_next().is_none());
    app.ci_receive(request.clone(), demo::ci_reply(&request));
    assert!(app.ci.log.is_none());
}

#[test]
fn ci_reselecting_same_job_run_or_attempt_keeps_paused_cached_log_and_scroll() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    open_output(&mut app, STEP);
    settle(&mut app);
    frame(&mut app, 120, 20);
    app.ci.scroll(-10);
    let view = app.ci.view.as_ref().unwrap();
    let (run, job, top) = (view.run.unwrap(), view.job, view.scroll.top);
    let revision = app.ci.revision;
    app.ci.select_run(run);
    app.ci.select_job(job);
    press(&mut app, KeyCode::Char('}'));
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, top);
    assert!(!app.ci.view.as_ref().unwrap().follow);
    assert!(!app.ci.view.as_ref().unwrap().output_pages.is_empty() && app.ci.next.is_none());
    assert_eq!(app.ci.revision, revision);
    press(&mut app, KeyCode::Char('{'));
    settle(&mut app);
    press(&mut app, KeyCode::Char('j'));
    settle(&mut app);
    frame(&mut app, 120, 20);
    app.ci.scroll(-10);
    let pinned = app.ci.view.as_ref().unwrap().run;
    let top = app.ci.view.as_ref().unwrap().scroll.top;
    let log = app.ci.log.clone();
    press(&mut app, KeyCode::Char('['));
    assert_eq!(
        app.ci.view.as_ref().unwrap().run,
        pinned,
        "run-boundary key must not silently choose latest attempt"
    );
    assert!(app.ci.next.is_none());
    assert_eq!(app.ci.log, log);
    assert_eq!(app.ci.view.as_ref().unwrap().scroll.top, top);
    assert!(!app.ci.view.as_ref().unwrap().follow);
}

#[test]
fn ci_names_remain_foreground_and_status_text_contrasts_on_painted_surfaces() {
    use ratatui::style::Color;
    use unicode_width::UnicodeWidthStr;
    fn color(value: Color) -> [u8; 3] {
        match value {
            Color::Rgb(r, g, b) => [r, g, b],
            _ => panic!("expected RGB surface"),
        }
    }
    for theme in ["github-light", "github-dark-default"] {
        let (_dir, mut app) = fixture();
        app.set_theme(theme).unwrap();
        app.open_ci(None).unwrap();
        settle(&mut app);
        let jobs = app.ci.detail.as_ref().unwrap().jobs.clone();
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        for selected in &jobs {
            app.ci.select_job(Some(selected.key));
            let mut geometry = crate::ui::Geometry::default();
            terminal
                .draw(|f| geometry = crate::ui::draw(f, &mut app))
                .unwrap();
            for job in &jobs {
                let i = app
                    .ci
                    .tree
                    .rows
                    .iter()
                    .position(|r| r.target == Some(TreeTarget::Job(job.key)))
                    .unwrap();
                let depth = app.ci.tree.rows[i].depth as u16;
                let y =
                    geometry.ci_tree.y + (i - app.ci.view.as_ref().unwrap().tree_scroll.top) as u16;
                let status = &terminal.backend().buffer()[(geometry.ci_tree.x + 2 * depth + 2, y)];
                assert!(crate::theme::contrast(color(status.fg), color(status.bg)) >= 4.5);
                assert_eq!(
                    color(status.bg),
                    if job.key == selected.key {
                        app.theme().active_panel()
                    } else {
                        app.theme().bg
                    }
                );
                let x = geometry.ci_tree.x + 2 * depth + 4;
                assert_eq!(
                    terminal.backend().buffer()[(x, y)].fg,
                    crate::theme::rgb(app.theme().fg)
                );
            }
        }
        press(&mut app, KeyCode::Esc);
        let mut summary = app.pr.as_ref().unwrap().ci.clone().unwrap();
        for check in &mut summary.checks {
            check.name = format!("{} LONG_SUFFIX_{}", check.name, "x".repeat(80));
        }
        replace_summary(&mut app, summary.clone());
        app.ci.expanded = true;
        app.rebuild_sidebar();
        for check in &summary.checks {
            let i = app
                .sidebar_entries
                .iter()
                .position(|e| e.target == sidebar::Target::Ci(check.id))
                .unwrap();
            app.select_sidebar(i);
            app.sidebar_horizontal = 0;
            let mut geometry = crate::ui::Geometry::default();
            terminal
                .draw(|f| geometry = crate::ui::draw(f, &mut app))
                .unwrap();
            for row in &summary.checks {
                let index = app
                    .sidebar_entries
                    .iter()
                    .position(|e| e.target == sidebar::Target::Ci(row.id))
                    .unwrap();
                let y = geometry.sidebar.y
                    + (sidebar::row_range(&app.sidebar_entries, index).start
                        - geometry.sidebar_start) as u16;
                let status = &terminal.backend().buffer()[(geometry.sidebar.x + 6, y)];
                assert!(crate::theme::contrast(color(status.fg), color(status.bg)) >= 4.5);
                assert_eq!(
                    color(status.bg),
                    if row.id == check.id {
                        app.theme().active_panel()
                    } else {
                        app.theme().panel
                    }
                );
                let x =
                    geometry.sidebar.x + 2 + format!("  {} · ", row.status.label()).width() as u16;
                assert_eq!(
                    terminal.backend().buffer()[(x, y)].fg,
                    crate::theme::rgb(app.theme().fg)
                );
            }
            let y = geometry.sidebar.y
                + (sidebar::row_range(&app.sidebar_entries, i).start - geometry.sidebar_start)
                    as u16;
            let status_color = terminal.backend().buffer()[(geometry.sidebar.x + 6, y)].fg;
            app.sidebar_horizontal = 4;
            terminal
                .draw(|f| {
                    crate::ui::draw(f, &mut app);
                })
                .unwrap();
            assert_eq!(
                terminal.backend().buffer()[(geometry.sidebar.x + 3, y)].fg,
                status_color,
                "horizontal clipping preserves status span color"
            );
            app.sidebar_horizontal = format!("  {} · ", check.status.label()).width();
            terminal
                .draw(|f| {
                    crate::ui::draw(f, &mut app);
                })
                .unwrap();
            assert_eq!(
                terminal.backend().buffer()[(geometry.sidebar.x + 3, y)].fg,
                crate::theme::rgb(app.theme().fg)
            );
        }
    }
}
