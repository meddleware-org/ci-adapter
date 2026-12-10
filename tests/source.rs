//! Reading the node's storage: the run spec at a commit, the tar of the tree, and the refusal of hostile ids. Uses a real `git` and a throwaway repository.

use ci_adapter::source::{archive_command, read_ci_yaml, storage_path};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Run `git` in `dir` with a fixed identity and no configuration files; panics on failure (a broken fixture is a broken test).
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.test")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.test")
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A throwaway repository with two commits: the first has no CI file, the second adds `.radicle/ci.yaml` and a source file. Returns (dir, first, second).
fn fixture(tag: &str) -> (PathBuf, String, String) {
    // A directory per test (the tag) and per process, so parallel tests and repeated runs never share state.
    let dir = std::env::temp_dir().join(format!("ci-adapter-source-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The first commit has no CI file.
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README"), "hello\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "first"]);
    let first = git(&dir, &["rev-parse", "HEAD"]);
    // The second adds the spec (an empty job list) and a source file.
    std::fs::create_dir_all(dir.join(".radicle")).unwrap();
    std::fs::write(dir.join(".radicle/ci.yaml"), "jobs: []\n").unwrap();
    std::fs::write(dir.join("main.rs"), "fn main() {}\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "second"]);
    let second = git(&dir, &["rev-parse", "HEAD"]);
    (dir, first, second)
}

/// The spec is returned as written when the commit has one.
#[test]
fn the_spec_at_a_commit_is_read() {
    // The fixture's second commit carries the spec.
    let (dir, _, second) = fixture("read");
    let text = read_ci_yaml(&dir.join(".git"), &second).unwrap();
    assert_eq!(text.as_deref(), Some("jobs: []\n"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// A commit without the file means "no CI defined", which is not an error.
#[test]
fn a_commit_without_the_file_defines_no_ci() {
    let (dir, first, _) = fixture("none");
    assert_eq!(read_ci_yaml(&dir.join(".git"), &first).unwrap(), None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A commit that is not in the storage is an error, never "no CI": a missing commit must not pass for an empty pipeline.
#[test]
fn a_commit_the_storage_does_not_have_is_an_error() {
    let (dir, _, _) = fixture("missing");
    let e = read_ci_yaml(&dir.join(".git"), &"0".repeat(40)).unwrap_err();
    assert!(e.contains("not in the repository"), "{e}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Anything that is not a plain hexadecimal commit id is refused before `git` runs (an option, a ref, a path, a revision expression).
#[test]
fn a_commit_that_is_not_hexadecimal_never_reaches_git() {
    let dir = Path::new("/nonexistent");
    for bad in [
        "--help",
        "HEAD",
        "main",
        "../x",
        "abc",
        "0123456789abcdef0123456789abcdef0123456g",
        "",
    ] {
        assert!(read_ci_yaml(dir, bad).is_err(), "{bad}");
        assert!(archive_command(dir, bad).is_err(), "{bad}");
    }
}

/// A repository id names a directory under the storage and nothing else.
#[test]
fn a_repository_id_cannot_name_another_path() {
    let home = Path::new("/var/lib/radicle");
    assert_eq!(
        storage_path(home, "rad:z3gqcJUoA1n9HaHKufZs5FCSGazv5").unwrap(),
        PathBuf::from("/var/lib/radicle/storage/z3gqcJUoA1n9HaHKufZs5FCSGazv5")
    );
    for bad in [
        "rad:",
        "z3gq",
        "rad:../etc",
        "rad:a/b",
        "rad:a b",
        "rad:z3gq\n",
        "file:z3gq",
        "rad:é",
    ] {
        assert!(storage_path(home, bad).is_err(), "{bad}");
    }
}

/// The archive is a tar of the commit's tree with the files at the top level, and holds the files of that commit only.
#[test]
fn the_archive_holds_the_tree_of_that_commit() {
    // Both commits: the first has only README, the second adds the source file and the spec.
    let (dir, first, second) = fixture("tar");
    // The file names inside the tar of a commit, listed by the system `tar`.
    let list = |commit: &str| {
        let out = archive_command(&dir.join(".git"), commit)
            .unwrap()
            .output()
            .unwrap();
        assert!(out.status.success());
        let mut tar = Command::new("tar")
            .arg("-t")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut tar.stdin.take().unwrap(), &out.stdout).unwrap();
        String::from_utf8(tar.wait_with_output().unwrap().stdout).unwrap()
    };
    let one = list(&first);
    assert!(one.contains("README") && !one.contains("main.rs"), "{one}");
    let two = list(&second);
    assert!(
        two.contains("main.rs") && two.contains(".radicle/ci.yaml"),
        "{two}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// End to end: with `radicle_home` configured, the binary reads the spec from the node's storage at the commit of the request and renders the Job.
#[test]
fn the_binary_reads_the_spec_from_storage() {
    use std::io::Write;
    use std::process::Stdio;
    let image = "registry.example/ci/node@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let (dir, _, _) = fixture("bin");
    // A spec with one job (an image the configuration allows), committed on top of the fixture.
    std::fs::write(
        dir.join(".radicle/ci.yaml"),
        format!("jobs:\n  - name: test\n    image: {image}\n    run: [\"echo hi\"]\n    resources: small\n"),
    )
    .unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "spec"]);
    let commit = git(&dir, &["rev-parse", "HEAD"]);
    // Radicle's layout: <home>/storage/<id without rad:>, a bare repository.
    let home = std::env::temp_dir().join(format!("ci-adapter-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("storage")).unwrap();
    git(
        &dir,
        &[
            "clone",
            "-q",
            "--bare",
            ".",
            home.join("storage/z3test").to_str().unwrap(),
        ],
    );
    let cfg = home.join("config.yaml");
    std::fs::write(
        &cfg,
        format!(
            "allowed_images: [\"{image}\"]\nradicle_home: \"{}\"\n",
            home.display()
        ),
    )
    .unwrap();
    // The broker's request: a delegate's push of exactly that commit.
    let request = format!(
        r#"{{"request":"trigger","version":1,"event_type":"push","repository":{{"id":"rad:z3test","name":"demo","default_branch":"main","private":false,"delegates":["did:key:z6MkDelegate"]}},"pusher":{{"id":"did:key:z6MkDelegate"}},"after":"{commit}","branch":"main"}}"#
    );
    // The real executable with an empty environment but the configuration path: it must find everything through the configuration.
    let mut child = Command::new(env!("CARGO_BIN_EXE_ci-adapter"))
        .arg("--print-jobs")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("CI_ADAPTER_CONFIG", &cfg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.as_bytes())
        .unwrap();
    // The binary exits 0 after answering, and `--print-jobs` puts exactly one Job (pretty JSON) on standard output.
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let job: serde_json::Value = serde_json::from_str(&stdout).expect("one Job on standard output");
    assert_eq!(job["kind"], "Job");
    assert_eq!(
        job["metadata"]["annotations"]["ci.meddleware/commit"],
        commit.as_str()
    );
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(home).unwrap();
}

/// A spec larger than the cap is refused from its size alone, before any of it is read into memory.
#[test]
fn an_oversize_spec_is_refused_by_size() {
    let (dir, _, _) = fixture("big");
    // 200 KB of one repeated line: it compresses well, which is exactly the case the size check exists for.
    std::fs::write(dir.join(".radicle/ci.yaml"), "# x\n".repeat(40_000)).unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "big"]);
    let commit = git(&dir, &["rev-parse", "HEAD"]);
    let e = read_ci_yaml(&dir.join(".git"), &commit).unwrap_err();
    assert!(e.contains("larger than"), "{e}");
    std::fs::remove_dir_all(dir).unwrap();
}
