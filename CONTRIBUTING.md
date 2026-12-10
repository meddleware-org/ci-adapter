# Contributing

Open a patch (or a pull request on the GitHub mirror). Before you do: `cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked && cargo deny check`.
A change to the trust policy ([`src/classify.rs`](src/classify.rs)) or to the hardening of the Job ([`src/job.rs`](src/job.rs)) needs a test that fails without it, and an entry in the changelog. Backend code here is Rust; the licence is 0BSD.

House rules: every file has a header and every declaration a doc comment (`node scripts/check-docs.mjs` in the workspace checks it); dependencies are pinned exactly (`=x.y.z`) and added only when needed (`cargo deny check` must pass: permissive licences, crates.io only, no yanked or vulnerable crates); an error message names the rule and a position, never the value it was given;
nothing prints to standard output except broker responses; a test uses real command output (the `rad` log in `tests/fixtures/`) where a format is involved, never a guess.
