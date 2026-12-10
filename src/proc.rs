//! Running a helper program (`git`, `rad`) with a bound on what it may output and how long it may take.
//!
//! Role: the adapter reads two things from the node by running a program (a file from a commit, a patch's operation log). The program's output comes from a
//! repository that a peer controls, so it must never be buffered without a limit, and a program that hangs must not hold the adapter (and with it the broker's
//! single run slot for the repository) for ever. [`run_limited`] reads at most `max_bytes` of standard output, kills the child at the deadline or the limit, and
//! reports which of the two happened.
//!
//! Main exports: [`run_limited`], [`Output`], [`RunError`].

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// What a finished helper left behind.
#[derive(Debug)]
pub struct Output {
    /// How the program ended.
    pub status: ExitStatus,
    /// Its standard output, at most the limit given.
    pub stdout: Vec<u8>,
}

/// Why a helper's output could not be used.
#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    /// The program could not be started.
    Spawn,
    /// It did not finish before the deadline and was killed.
    TimedOut,
    /// It wrote more than the limit and was killed.
    TooLarge,
}

/// Run `cmd` with standard input closed and standard error discarded; read up to `max_bytes` of standard output; stop it at `timeout`.
///
/// # Errors
/// [`RunError::Spawn`] when the program cannot start, [`RunError::TimedOut`] at the deadline, [`RunError::TooLarge`] when the output exceeds `max_bytes`.
pub fn run_limited(
    cmd: &mut Command,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Output, RunError> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| RunError::Spawn)?;
    let stdout = child.stdout.take().ok_or(RunError::Spawn)?;
    // Read one byte more than the limit: that extra byte is how "exactly at the limit" is told from "over it".
    let limit = max_bytes as u64 + 1;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.take(limit).read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + timeout;
    // The reader ends at end of output or at the limit; until then the child may still be running, so the deadline is checked here.
    while !reader.is_finished() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            // The reader is not joined: a grandchild of the program (`sh -c "sleep 30"`) can keep the pipe open after the program is killed, and waiting
            // for it would undo the deadline. The thread ends when the pipe does; the adapter is a short-lived process.
            return Err(RunError::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let buf = reader.join().map_err(|_| RunError::Spawn)?;
    if buf.len() as u64 >= limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err(RunError::TooLarge);
    }
    // The output is complete; the child should be exiting. Give it what is left of the deadline.
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(Output {
                    status,
                    stdout: buf,
                });
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::TimedOut);
            }
        }
    }
}
