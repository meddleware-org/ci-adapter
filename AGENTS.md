# ci-adapter: agent context

**Purpose.** Radicle CI broker adapter: classify the author (delegate, approved stranger, stranger), then run the repository's CI as an ephemeral hardened Kubernetes Job. Rust, 0BSD, no JavaScript/TypeScript.

**Layout.** `src/event.rs` (the broker's request), `classify.rs` (the trust policy, D159), `spec.rs` (`.radicle/ci.yaml`, untrusted), `job.rs` (the hardened Job), `response.rs` (the two lines back), `config.rs` (operator settings),
`main.rs` (stdin to stdout). `tests/` has one file per module and `binary.rs` for the executable.

**Commands.** `cargo +stable fmt --check && cargo +stable clippy --all-targets -- -D warnings && cargo +stable test`.

**Hard rules.** Standard output carries only broker responses (everything else to standard error). No secret, service-account token, host path, ConfigMap or Secret volume ever reaches a job pod: `tests/job.rs` asserts it, keep it so. A repository's file
can choose from a menu and never widen it. A label approves a run only when a delegate applied it and only for the commit it names. A private repository never runs. Errors never echo the broker's line or a file's text.

**Gotchas.** The wire names come from the broker's adapter guide and several fields are marked unfinished there: every field is optional and unknown ones are ignored. `radicle-ci-broker` 0.32.1 has no `error` result: a crash is `failure`.

**Related.** Workspace ADR-0017 (git layer and CI), D159 (trust policy), `post-bootstrap/ci/` (namespaces, quotas and NetworkPolicies the Jobs rely on).
