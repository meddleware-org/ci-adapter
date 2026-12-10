//! Where the repository's files come from: the node's Radicle storage, read with `git`.
//!
//! Role: the adapter runs beside `radicle-node`, so every repository is a bare git repository on the same disk (`<RAD_HOME>/storage/<id without "rad:">`).
//! Two things are read from it and nothing else: the run spec `.radicle/ci.yaml` at the commit (`git show`), and the commit's file tree as a tar stream
//! (`git archive`), which the cluster mode writes to the job's standard input so the pod never fetches anything itself.
//!
//! Safety: the repository id and the commit come from the broker's request, which comes from a peer, so both are checked before they reach a path or
//! a command line (an id is letters and digits only; a commit is 40 or 64 hexadecimal digits). `git` runs with an empty environment, no system or user
//! configuration and no hooks, and the commit is passed as a plain argument (never through a shell).
//!
//! Main exports: [`storage_path`], [`read_ci_yaml`], [`archive_command`].

use crate::proc::{RunError, run_limited};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The largest `.radicle/ci.yaml` that is read: its size is asked of `git` first and the read itself is cut off at this length.
pub const MAX_SPEC_BYTES: usize = 64 * 1024;
/// How long any one `git` call may take before it is killed.
const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// A commit id: 40 hexadecimal digits (SHA-1) or 64 (SHA-256).
fn is_commit(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The bare repository of `rid` under the Radicle home: `<home>/storage/<id>`.
///
/// # Errors
/// A message when the id is not `rad:` followed by letters and digits only (which would let it name another path).
pub fn storage_path(radicle_home: &Path, rid: &str) -> Result<PathBuf, String> {
    // The prefix is fixed by Radicle; what follows is a base58 string, so letters and digits are all that may appear.
    let id = rid
        .strip_prefix("rad:")
        .ok_or("the repository id does not start with rad:")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("the repository id has characters that no Radicle id has".into());
    }
    Ok(radicle_home.join("storage").join(id))
}

/// A `git` command for one repository: a clean environment, no configuration files, no hooks, nothing from the caller's shell.
fn git(repo: &Path) -> Command {
    let mut c = Command::new("git");
    // An empty environment: no `GIT_DIR`, no credential helpers, no proxy settings; only PATH so that `git` itself is found.
    c.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-c")
        .arg("core.hooksPath=/dev/null")
        // The storage may belong to another user inside the pod; the adapter only reads it.
        .arg("-c")
        .arg("safe.directory=*")
        .arg("--git-dir")
        .arg(repo);
    c
}

/// The text of `.radicle/ci.yaml` at `commit`, or `None` when the commit has no such file (the repository defines no CI).
///
/// # Errors
/// A message when the commit is not a commit id, the repository cannot be read, or the file is larger than [`MAX_SPEC_BYTES`].
pub fn read_ci_yaml(repo: &Path, commit: &str) -> Result<Option<String>, String> {
    if !is_commit(commit) {
        return Err("the commit is not a 40 or 64 digit hexadecimal id".into());
    }
    let object = format!("{commit}:.radicle/ci.yaml");
    // `cat-file -s` prints the size of the file without reading it; it fails when there is no such file. That tells "no file" from "cannot read the repository".
    let size = run_limited(git(repo).args(["cat-file", "-s", &object]), 32, GIT_TIMEOUT)
        .map_err(describe)?;
    if !size.status.success() {
        // The commit itself must exist, or the run would silently count as "no CI defined".
        let commit_ok = run_limited(
            git(repo).args(["cat-file", "-e", &format!("{commit}^{{commit}}")]),
            0,
            GIT_TIMEOUT,
        )
        .map_err(describe)?;
        return if commit_ok.status.success() {
            Ok(None)
        } else {
            Err("the commit is not in the repository's storage".into())
        };
    }
    // The size is refused before a byte of the file is read: a file that compresses a thousand to one cannot fill the adapter's memory.
    let declared: usize = String::from_utf8_lossy(&size.stdout)
        .trim()
        .parse()
        .map_err(|_| "git gave no size for .radicle/ci.yaml".to_string())?;
    if declared > MAX_SPEC_BYTES {
        return Err(format!(
            ".radicle/ci.yaml is larger than {MAX_SPEC_BYTES} bytes"
        ));
    }
    // The read is cut off at the cap as well, in case the object changed between the two calls.
    let out = run_limited(
        git(repo).args(["show", &object]),
        MAX_SPEC_BYTES,
        GIT_TIMEOUT,
    )
    .map_err(describe)?;
    if !out.status.success() {
        return Err("git could not read .radicle/ci.yaml".into());
    }
    String::from_utf8(out.stdout)
        .map(Some)
        .map_err(|_| ".radicle/ci.yaml is not UTF-8 text".into())
}

/// The sentence for a helper that did not give a usable answer (never the program's output).
fn describe(e: RunError) -> String {
    match e {
        RunError::Spawn => "cannot run git".into(),
        RunError::TimedOut => "git did not answer in time".into(),
        RunError::TooLarge => ".radicle/ci.yaml is larger than the limit".into(),
    }
}

/// The command whose standard output is the commit's file tree as a tar stream (what the job's `source` container extracts).
///
/// # Errors
/// A message when the commit is not a commit id.
pub fn archive_command(repo: &Path, commit: &str) -> Result<Command, String> {
    if !is_commit(commit) {
        return Err("the commit is not a 40 or 64 digit hexadecimal id".into());
    }
    let mut c = git(repo);
    // `--format=tar` and no `--prefix`: the files land directly in the job's working directory.
    c.args(["archive", "--format=tar", commit]);
    Ok(c)
}
