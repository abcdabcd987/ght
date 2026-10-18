use super::*;

#[test]
fn frozen_inventory_survives_a_missing_step_and_serves_another_step_offline() {
    let mut api = FilesApi {
        metadata: CiApi::default(),
        archive: tempfile::NamedTempFile::new().unwrap(),
        raw: tempfile::NamedTempFile::new().unwrap(),
        changed: Default::default(),
    };
    api.raw
        .reopen()
        .unwrap()
        .write_all(b"2026-10-18T00:00:00Z exact step four\n")
        .unwrap();
    api.archive_with("job/4_tests.txt");
    let cancel = AtomicBool::new(false);
    let mut store = Store::default();
    let mut context = crate::ci::Context {
        origin: Origin::Actions { run: 100 },
        head: HEAD.into(),
        generation: 41,
    };
    store.prepare(&context, output(OutputId::Job, 0).job.run);
    let detail = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_detail(output(OutputId::Job, 0).job.run, HEAD)
        .unwrap();
    store.remember_detail(detail);
    // A second attempt-metadata acquisition would fail. The worker's qualified
    // terminal Detail, not an invented metadata record, must be reused.
    api.metadata.changed_attempt = true;
    let missing = output(
        OutputId::Step {
            number: 1,
            position: 0,
        },
        0,
    );
    let first = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_output(missing, HEAD, &mut store, &cancel)
        .unwrap_err();
    assert!(first.to_string().contains("No unique output for this step"));

    // Remote archive/metadata disappear after the first read. The independently
    // qualified archive remains useful despite lacking step 1.
    api.archive.as_file().set_len(0).unwrap();
    api.metadata.denied = true;
    let exact = output(
        OutputId::Step {
            number: 4,
            position: 1,
        },
        0,
    );
    store.prepare(&context, exact.job.run);
    let page = GitHub::with_api("example/demo".parse().unwrap(), &api)
        .ci_output(exact, HEAD, &mut store, &cancel)
        .unwrap();
    assert_eq!(page.output, exact.output);
    assert!(
        page.log
            .lines
            .iter()
            .any(|line| line.contains("exact step four"))
    );
    assert!(page.next.is_none());

    context.generation += 1;
    store.prepare(&context, exact.job.run);
    assert!(
        GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(exact, HEAD, &mut store, &cancel)
            .is_err(),
        "a new context may not inherit the previous archive's authority"
    );
}

#[test]
fn timestamp_origin_recovers_after_failure_and_success_is_reused_by_other_steps() {
    struct OriginApi<'a> {
        files: &'a FilesApi,
        unavailable: std::cell::Cell<bool>,
    }
    impl Api for &OriginApi<'_> {
        fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
            self.files.request(endpoint, payload)
        }
        fn download(&self, endpoint: &str, file: std::fs::File, limit: usize) -> Result<()> {
            self.files.download(endpoint, file, limit)
        }
        fn range(&self, endpoint: &str, start: u64, length: usize) -> Result<ByteRange> {
            ensure!(!self.unavailable.get(), "transient origin failure");
            self.files.range(endpoint, start, length)
        }
    }
    let files = FilesApi {
        metadata: CiApi::default(),
        archive: tempfile::NamedTempFile::new().unwrap(),
        raw: tempfile::NamedTempFile::new().unwrap(),
        changed: Default::default(),
    };
    files
        .raw
        .reopen()
        .unwrap()
        .write_all(b"2026-10-18T00:00:00Z job origin\n")
        .unwrap();
    let mut zip = zip::ZipWriter::new(files.archive.reopen().unwrap());
    for (number, name) in [(1, "checkout"), (4, "tests")] {
        zip.start_file(
            format!("job/{number}_{name}.txt"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"2026-10-18T00:00:01Z step content\n")
            .unwrap();
    }
    zip.finish().unwrap();
    let api = OriginApi {
        files: &files,
        unavailable: std::cell::Cell::new(true),
    };
    let remote = GitHub::with_api("example/demo".parse().unwrap(), &api);
    let mut store = Store::default();
    let cancel = AtomicBool::new(false);
    let first = output(
        OutputId::Step {
            number: 1,
            position: 0,
        },
        0,
    );
    let second = output(
        OutputId::Step {
            number: 4,
            position: 1,
        },
        0,
    );
    let page = remote.ci_output(first, HEAD, &mut store, &cancel).unwrap();
    assert_eq!(page.output, first.output);
    assert_eq!(page.log.elapsed, vec![None]);
    let initial_token = page.token;
    api.unavailable.set(false);
    let page = remote.ci_output(second, HEAD, &mut store, &cancel).unwrap();
    assert_eq!(page.log.elapsed, vec![Some(1_000_000)]);
    api.unavailable.set(true);
    let recovered = remote.ci_output(first, HEAD, &mut store, &cancel).unwrap();
    assert_eq!(recovered.log.elapsed, vec![Some(1_000_000)]);
    assert_ne!(initial_token, recovered.token);
}

#[test]
fn a_terminal_run_does_not_freeze_running_or_unknown_child_job_inventory() {
    for status in [Status::Running, Status::Unknown] {
        let mut api = FilesApi {
            metadata: CiApi::default(),
            archive: tempfile::NamedTempFile::new().unwrap(),
            raw: tempfile::NamedTempFile::new().unwrap(),
            changed: Default::default(),
        };
        api.raw
            .reopen()
            .unwrap()
            .write_all(b"job-wide context\n")
            .unwrap();
        api.archive_with("job/4_tests.txt");
        let exact = output(
            OutputId::Step {
                number: 4,
                position: 1,
            },
            0,
        );
        let mut detail = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_detail(exact.job.run, HEAD)
            .unwrap();
        detail.jobs[0].status = status;
        let mut store = Store::default();
        store.remember_detail(detail);
        api.metadata.changed_attempt = true;
        let error = GitHub::with_api("example/demo".parse().unwrap(), &api)
            .ci_output(exact, HEAD, &mut store, &AtomicBool::new(false))
            .unwrap_err();
        assert!(
            error.to_string().contains("CI attempt identity changed"),
            "an in-flight inventory cannot authorize archive step association: {error}"
        );
    }
}
