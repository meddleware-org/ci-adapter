//! The bounded runner: output within the limit comes back, output over it and a program that outlives its deadline are stopped.

use ci_adapter::proc::{RunError, run_limited};
use std::process::Command;
use std::time::{Duration, Instant};

/// A shell one-liner as a command (the tests only use `sh`, which every runner has).
fn sh(script: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c").arg(script);
    c
}

/// Output under the limit is returned whole together with the exit status.
#[test]
fn output_within_the_limit_is_returned() {
    let out = run_limited(&mut sh("printf hello"), 100, Duration::from_secs(5)).unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"hello");
}

/// Output of exactly the limit is accepted; one byte more is refused (the reader asks for one byte beyond the limit to tell the two apart).
#[test]
fn the_limit_is_exact() {
    assert!(run_limited(&mut sh("printf 12345"), 5, Duration::from_secs(5)).is_ok());
    assert_eq!(
        run_limited(&mut sh("printf 123456"), 5, Duration::from_secs(5)).unwrap_err(),
        RunError::TooLarge
    );
}

/// A program that never stops writing is cut off at the limit, quickly and without filling memory.
#[test]
fn an_endless_writer_is_stopped_at_the_limit() {
    let start = Instant::now();
    let e = run_limited(&mut sh("yes"), 1000, Duration::from_secs(5)).unwrap_err();
    assert_eq!(e, RunError::TooLarge);
    assert!(start.elapsed() < Duration::from_secs(4));
}

/// A program that says nothing and does not end is killed at the deadline.
#[test]
fn a_hanging_program_is_killed_at_the_deadline() {
    let start = Instant::now();
    let e = run_limited(&mut sh("sleep 30"), 100, Duration::from_millis(300)).unwrap_err();
    assert_eq!(e, RunError::TimedOut);
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// A program that cannot be started is a spawn error, not a panic.
#[test]
fn a_missing_program_is_a_spawn_error() {
    let e = run_limited(
        &mut Command::new("/nonexistent/program"),
        10,
        Duration::from_secs(1),
    )
    .unwrap_err();
    assert_eq!(e, RunError::Spawn);
}
