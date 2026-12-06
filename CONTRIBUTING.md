# Contributing

Open a patch (or a pull request on the GitHub mirror). Before you do: `cargo +stable fmt --check && cargo +stable clippy --all-targets -- -D warnings && cargo +stable test`.
A change to the trust policy ([`src/classify.rs`](src/classify.rs)) or to the hardening of the Job ([`src/job.rs`](src/job.rs)) needs a test that fails without it, and an entry in the changelog. Backend code here is Rust; the licence is 0BSD.
