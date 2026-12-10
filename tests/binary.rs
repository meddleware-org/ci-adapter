//! The binary end to end: what the broker would see on standard output and what `--print-jobs` shows, with real files and the real executable.

use std::io::Write;
use std::process::{Command, Stdio};

/// An allowed image.
const IMAGE: &str = "registry.example/ci/node@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// A delegate's push of a commit.
const PUSH: &str = r#"{"request":"trigger","version":1,"event_type":"push","repository":{"id":"rad:z3test","name":"demo","default_branch":"main","private":false,"delegates":["did:key:z6MkDelegate"]},"pusher":{"id":"did:key:z6MkDelegate"},"after":"0123456789abcdef0123456789abcdef01234567","branch":"main"}"#;

/// A scratch directory with the adapter config and a ci.yaml; returns (dir, config path, ci.yaml path).
fn scratch() -> (std::path::PathBuf, String, String) {
    // A name unique to this process and instant, so tests running in parallel never share a directory.
    let dir = std::env::temp_dir().join(format!(
        "ci-adapter-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    // The operator's configuration: one allowed image, everything else defaulted.
    let cfg = dir.join("config.yaml");
    std::fs::write(&cfg, format!("allowed_images: [\"{IMAGE}\"]\n")).unwrap();
    // The repository's run spec, standing in for `.radicle/ci.yaml` read from the commit.
    let ci = dir.join("ci.yaml");
    std::fs::write(&ci, format!("jobs:\n  - name: test\n    image: {IMAGE}\n    run: [\"echo hi\"]\n    resources: small\n")).unwrap();
    (
        dir,
        cfg.to_string_lossy().into(),
        ci.to_string_lossy().into(),
    )
}

/// Run the binary with `args`, the request on stdin and the two environment files; returns (stdout, stderr, exit code).
fn run(args: &[&str], request: &str, cfg: &str, ci: &str) -> (String, String, i32) {
    // The real executable, started the way the broker starts it: no arguments, all pipes, the settings in the environment.
    let mut child = Command::new(env!("CARGO_BIN_EXE_ci-adapter"))
        .args(args)
        .env("CI_ADAPTER_CONFIG", cfg)
        .env("CI_ADAPTER_CI_YAML", ci)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The broker writes its one line and closes the pipe; dropping the handle here does the same.
    // A binary that exits at once (a bad flag) never reads its input, so the write may meet a closed pipe: that is not a test failure.
    let _ = child.stdin.take().unwrap().write_all(request.as_bytes());
    let out = child.wait_with_output().unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
        out.status.code().unwrap_or(-1),
    )
}

/// `--print-jobs` renders the Job without touching a cluster.
#[test]
fn print_jobs_shows_the_job_that_would_run() {
    let (dir, cfg, ci) = scratch();
    let (stdout, _, code) = run(&["--print-jobs"], PUSH, &cfg, &ci);
    assert_eq!(code, 0);
    let job: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON document");
    assert_eq!(job["kind"], "Job");
    assert_eq!(job["metadata"]["namespace"], "ci-jobs");
    assert_eq!(
        job["spec"]["template"]["spec"]["automountServiceAccountToken"],
        false
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A refused run still answers with `triggered` then `finished: failure`, and the reason goes to standard error only.
#[test]
fn a_strangers_push_answers_the_broker_with_exactly_two_lines_and_a_reason_on_stderr() {
    let (dir, cfg, ci) = scratch();
    let stranger = PUSH.replace(
        "\"pusher\":{\"id\":\"did:key:z6MkDelegate\"}",
        "\"pusher\":{\"id\":\"did:key:z6MkStranger\"}",
    );
    let (stdout, stderr, code) = run(&[], &stranger, &cfg, &ci);
    assert_eq!(code, 0);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{stdout}");
    assert!(lines[0].contains("\"response\":\"triggered\""));
    assert!(lines[1].contains("\"result\":\"failure\""));
    assert!(stderr.contains("not a delegate"), "{stderr}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Every line on standard output parses as a broker response.
#[test]
fn nothing_but_responses_ever_reaches_standard_output() {
    let (dir, cfg, ci) = scratch();
    for request in ["", "not json", "{\"request\":\"cancel\"}", PUSH] {
        let (stdout, _, code) = run(&[], request, &cfg, &ci);
        assert_eq!(code, 0);
        for line in stdout.lines() {
            let v: serde_json::Value =
                serde_json::from_str(line).expect("every stdout line is JSON");
            assert!(
                v["response"] == "triggered" || v["response"] == "finished",
                "{line}"
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Without a configuration file the broker still gets a `failure` answer.
#[test]
fn a_missing_configuration_is_a_failure_answer_not_a_crash() {
    let (stdout, _, code) = run(
        &[],
        PUSH,
        "/nonexistent/config.yaml",
        "/nonexistent/ci.yaml",
    );
    assert_eq!(code, 0);
    assert!(stdout.contains("\"result\":\"failure\""));
}

/// An unknown flag exits with status 2 and a usage message.
#[test]
fn a_bad_flag_is_a_usage_error() {
    let (dir, cfg, ci) = scratch();
    let (_, stderr, code) = run(&["--nope"], PUSH, &cfg, &ci);
    assert_eq!(code, 2);
    assert!(stderr.contains("usage"));
    std::fs::remove_dir_all(dir).unwrap();
}
