//! Hostile input: a deeply nested or alias-heavy spec stops quickly, an unknown key or version is refused, and no error repeats what it was given (audit F4, F6, F7).

use ci_adapter::config::Config;
use ci_adapter::event::Request;
use ci_adapter::response::printable;
use ci_adapter::spec::RunSpec;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// An image the operator allows.
const IMAGE: &str = "registry.example/ci/node@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The allowed list of the tests.
fn allowed() -> Vec<String> {
    vec![IMAGE.to_string()]
}

/// Nested flow sequences within the old 64 KiB cap took seconds to parse; now the parser's limits stop them at once (F4).
#[test]
fn a_deeply_nested_spec_is_refused_quickly() {
    let text = format!("jobs: {}{}\n", "[".repeat(30_000), "]".repeat(30_000));
    let start = Instant::now();
    assert!(RunSpec::parse(&text, &allowed()).is_err());
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
}

/// Block nesting by indentation is bounded the same way.
#[test]
fn deep_block_nesting_is_refused_quickly() {
    let mut text = String::from("jobs:\n");
    for depth in 0..2000 {
        text.push_str(&" ".repeat(depth + 1));
        text.push_str("- a:\n");
    }
    let start = Instant::now();
    assert!(RunSpec::parse(&text, &allowed()).is_err());
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// Anchors and aliases have no use in a spec and are how a small file expands into a large one: they are refused.
#[test]
fn anchors_and_aliases_are_refused() {
    let text = format!(
        "jobs:\n  - &j {{name: a, image: \"{IMAGE}\", run: [x], resources: small}}\n  - *j\n"
    );
    assert!(RunSpec::parse(&text, &allowed()).is_err());
}

/// A key the format does not have is an error, so a typo (`resourses`) cannot silently fall back to a default.
#[test]
fn an_unknown_key_is_refused() {
    let text = format!(
        "jobs:\n  - name: a\n    image: \"{IMAGE}\"\n    run: [x]\n    resources: small\n    privileged: true\n"
    );
    assert!(RunSpec::parse(&text, &allowed()).is_err());
    assert!(RunSpec::parse("version: 1\nextra: 1\njobs: []\n", &allowed()).is_err());
}

/// The format version is `1` by default and explicitly; any other is refused rather than guessed at.
#[test]
fn only_format_version_one_is_read() {
    let job = format!("  - name: a\n    image: \"{IMAGE}\"\n    run: [x]\n    resources: small\n");
    assert!(RunSpec::parse(&format!("jobs:\n{job}"), &allowed()).is_ok());
    assert!(RunSpec::parse(&format!("version: 1\njobs:\n{job}"), &allowed()).is_ok());
    let e = RunSpec::parse(&format!("version: 2\njobs:\n{job}"), &allowed()).unwrap_err();
    assert!(e.contains("version 1 only"), "{e}");
}

/// F6: neither the parser's error nor ours repeats a value from the file (a name, an image, a typed scalar).
#[test]
fn spec_errors_never_repeat_the_file() {
    for text in [
        "jobs: TOPSECRETVALUE\n".to_string(),
        format!(
            "jobs:\n  - name: TOPSECRETNAME\n    image: \"{IMAGE}\"\n    run: [x]\n    resources: small\n"
        ),
        format!(
            "jobs:\n  - name: ok\n    image: \"registry.example/TOPSECRETIMAGE@sha256:{}\"\n    run: [x]\n    resources: small\n",
            "0".repeat(64)
        ),
        format!(
            "jobs:\n  - name: \"\u{1b}[31mTOPSECRETESC\"\n    image: \"{IMAGE}\"\n    run: [x]\n    resources: small\n"
        ),
        format!(
            "jobs:\n  - name: a\n    image: \"{IMAGE}\"\n    run: [x]\n    resources: TOPSECRETCLASS\n"
        ),
    ] {
        let e = RunSpec::parse(&text, &allowed()).unwrap_err();
        assert!(!e.contains("TOPSECRET"), "{e}");
        assert!(!e.chars().any(char::is_control), "{e:?}");
    }
}

/// F6: the same for the operator's configuration and for the broker's request line.
#[test]
fn config_and_request_errors_never_repeat_their_input() {
    let e = Config::from_yaml("allowed_images: TOPSECRETVALUE\n").unwrap_err();
    assert!(!e.contains("TOPSECRET"), "{e}");
    let e = Config::from_yaml("allowed_images: [\"TOPSECRETIMAGE:latest\"]\n").unwrap_err();
    assert!(!e.contains("TOPSECRET"), "{e}");
    for line in [
        r#"{"request":"trigger","version":1,"event_type":"push","repository":"TOPSECRETVALUE"}"#,
        r#"{"request":"TOPSECRETKIND","version":1}"#,
        "TOPSECRET not json",
        r#"{"request":"trigger""#,
    ] {
        let e = Request::parse(line).unwrap_err().to_string();
        assert!(!e.contains("TOPSECRET"), "{e}");
    }
}

/// A reason is made safe for the log: control characters (escape sequences, newlines) are replaced and the length is bounded.
#[test]
fn printable_removes_control_characters_and_bounds_the_length() {
    assert_eq!(printable("a\u{1b}[31mb\nc"), "a?[31mb?c");
    assert_eq!(printable(&"x".repeat(1000)).len(), 300);
}

/// A scratch directory with a configuration (one allowed image, and no `radicle_home`) and a spec file; returns (dir, config path, spec path).
fn scratch() -> (std::path::PathBuf, String, String) {
    let dir = std::env::temp_dir().join(format!("ci-adapter-hard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("config.yaml"),
        format!("allowed_images: [\"{IMAGE}\"]\n"),
    )
    .unwrap();
    std::fs::write(dir.join("ci.yaml"), format!("jobs:\n  - name: test\n    image: {IMAGE}\n    run: [\"echo hi\"]\n    resources: small\n")).unwrap();
    (
        dir.clone(),
        dir.join("config.yaml").display().to_string(),
        dir.join("ci.yaml").display().to_string(),
    )
}

/// A delegate's push of a commit, as the broker would send it.
const PUSH: &str = r#"{"request":"trigger","version":1,"event_type":"push","repository":{"id":"rad:z3test","name":"demo","default_branch":"main","private":false,"delegates":["did:key:z6MkDelegate"]},"pusher":{"id":"did:key:z6MkDelegate"},"after":"0123456789abcdef0123456789abcdef01234567","branch":"main"}"#;

/// Run the binary with the given arguments and environment; returns (stdout, stderr).
fn run(args: &[&str], cfg: &str, spec: &str) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ci-adapter"))
        .args(args)
        .env_clear()
        .env("CI_ADAPTER_CONFIG", cfg)
        .env("CI_ADAPTER_CI_YAML", spec)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(PUSH.as_bytes());
    let out = child.wait_with_output().unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

/// F7: the spec override is a review aid. Without `--print-jobs` a run ignores it (and, with no storage configured, cannot read a spec at all); with the flag it is used.
#[test]
fn the_spec_override_works_only_with_print_jobs() {
    let (dir, cfg, spec) = scratch();
    let (stdout, stderr) = run(&[], &cfg, &spec);
    assert!(stdout.contains("\"result\":\"failure\""), "{stdout}");
    assert!(stderr.contains("radicle_home is not set"), "{stderr}");
    let (stdout, _) = run(&["--print-jobs"], &cfg, &spec);
    assert!(stdout.contains("\"kind\": \"Job\""), "{stdout}");
    std::fs::remove_dir_all(dir).unwrap();
}
