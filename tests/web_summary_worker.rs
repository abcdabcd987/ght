//! Real binary/pipe boundary, deliberately invalid synthetic input: no browser
//! store, OS key provider, or network request is reachable in these cases.
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn child(input: &[u8]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ght"))
        .arg("--internal-web-summary-worker")
        .env("GHT_GITHUB_USER_SESSION", "ambient-synthetic-not-used")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn worker_dispatches_before_github_and_never_echoes_bad_input() {
    let output = child(b"{synthetic-secret-in-malformed-json}\n");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Invalid web-summary worker request"));
    assert!(!text.contains("synthetic"));
    assert!(output.stderr.is_empty());
}

#[test]
fn environment_secret_is_pipe_only_and_validated_before_http() {
    let request = ght::web_summary::Request {
        mode: ght::web_summary::ReadMode::OnDemand,
        target: ght::web_summary::Target {
            context: ght::ci::Context {
                origin: ght::ci::Origin::Actions { run: 42 },
                head: "fixture".into(),
                generation: 0,
            },
            run: ght::ci::RunKey { id: 42, attempt: 1 },
            account: "fixture".into(),
            jobs: vec![],
        },
        source: ght::web_summary::Source::Environment,
        profile: "Default".into(),
        serial: 1,
    };
    let mut wire =
        serde_json::to_vec(&serde_json::json!({"repo":"example/demo","request":request})).unwrap();
    wire.extend_from_slice(b"\nsynthetic-secret;forbidden-cookie-separator");
    let output = child(&wire);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let response: Result<Vec<ght::web_summary::Summary>, String> =
        serde_json::from_slice(&output.stdout).unwrap();
    let error = response.unwrap_err();
    assert!(error.contains("Invalid user_session"));
    assert!(!error.contains("synthetic"));
}
