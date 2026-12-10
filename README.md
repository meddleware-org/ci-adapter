# ci-adapter

A [Radicle CI broker](https://radicle-ci-broker.liw.fi/) adapter that runs a repository's CI as an **ephemeral, hardened Kubernetes Job**, and decides who may run what.

The broker starts the adapter once per trigger, writes one line of JSON to its standard input and reads at most two lines (`triggered`, `finished`) from its standard output. In between, this
adapter answers the questions the broker's filters cannot: is the author a delegate, did a delegate approve this exact commit, and which pods may it run in?

## The trust policy

| Who asked | What happens |
| --- | --- |
| A **delegate** pushes a branch or opens a patch | runs in a hardened pod (`ci-jobs`): no secrets, no service-account token, egress only to the package mirrors |
| A **delegate** pushes a tag | belongs to the release lane (signing and publishing), which is not this adapter's job; it never starts a job for a tag |
| **Anyone else** opens a patch | nothing runs until a delegate labels it `ci-approved:<commit>`; then it runs in a **sandboxed** pod (VM-grade runtime, no network, no secrets) |
| **Anyone else** pushes or tags | never runs |
| A **private** repository | never runs (Radicle's transport for private repositories is not safe) |

A label counts only if a delegate applied it, and only for the commit named in it: a new revision needs a new approval.

## What a job can do

Read `.radicle/ci.yaml` from the tested commit (untrusted input): a list of jobs, each with an `image` (one the operator allows, **by digest**), shell lines in `run`, a resource class
(`small`, `medium`, `large`) and, for a delegate's job only, `needs_network: mirrors`. It cannot widen anything: every other field of the Job (security context, volumes, namespace, deadline, runtime class)
is fixed in [`src/job.rs`](src/job.rs) and asserted field by field in [`tests/job.rs`](tests/job.rs).

## Build and test

```sh
cargo +stable fmt --check && cargo +stable clippy --all-targets -- -D warnings && cargo +stable test
```

`ci-adapter --print-jobs` (with `CI_ADAPTER_CONFIG` and `CI_ADAPTER_CI_YAML`) prints the Jobs a request would create instead of answering the broker.

## Status

0.0.x: the policy, the parser, the Job renderer and the broker protocol are built and tested (49 tests), and so is reading `.radicle/ci.yaml` and the tar of the commit from the node's Radicle storage (`source`, configured with `radicle_home`). **Not built yet:** the cluster mode (create the Jobs through the Kubernetes API, stream
`git archive` into the source container, follow the pods, copy logs) and the approvals source (read who applied a label from the patch's collaborative object). Until then a run that would start a Job
finishes as a failure that says so. Licence: 0BSD.
