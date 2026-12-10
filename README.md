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

A label counts only if a delegate applied it, only for the commit named in it, and only while it is still on the patch: the adapter reads the patch's operation log with `rad cob log`, credits each label to the author who added it, and counts a label removed and re-added by someone else as theirs. A patch runs trusted only when **both** the patch's author and its newest revision's author are delegates (a stranger's revision on a delegate's patch, or a delegate's on a stranger's, needs an approval). A merged history, an unreadable log or a failing `rad` approves nothing. A new revision needs a new approval.

## What a job can do

Read `.radicle/ci.yaml` from the tested commit (untrusted input). It cannot widen anything: every other field of the Job (security context, volumes, namespace, deadline, runtime class)
is fixed in [`src/job.rs`](src/job.rs) and asserted field by field in [`tests/job.rs`](tests/job.rs).

### The `.radicle/ci.yaml` format (version 1)

```yaml
version: 1              # optional; 1 is the only version, a later one is refused
jobs:                   # 1 to 8 jobs, run one after another
  - name: test          # 1 to 20 lower-case letters, digits or dashes; unique; becomes part of the Job's name
    image: registry.example/ci/node@sha256:<64 hex>   # one of the operator's allowed images, by digest
    run:                # 1 to 64 shell lines of at most 2000 characters, run in order with `set -eu`
      - npm ci
      - npm test
    resources: small    # small (1 CPU, 2 GiB, 30 min), medium (2, 4, 60) or large (4, 8, 120)
    needs_network: none # none (default) or mirrors (a delegate's job only; the sandbox never has a network)
```

An unknown key is an error (a typo does not fall back to a default). The file is parsed with hard limits (nesting depth, node count, no anchors or aliases, 64 KiB), so a hostile file stops at once.

## Configuration (`CI_ADAPTER_CONFIG`, a YAML file)

| Key | Default | Meaning |
| --- | --- | --- |
| `allowed_images` | required | The images a job may use, each `registry/path@sha256:<64 hex>`. At least one. The first also runs the `source` init container, so it must contain `tar`. |
| `jobs_namespace` | `ci-jobs` | Where a delegate's jobs run. |
| `sandbox_namespace` | `ci-sandbox` | Where approved strangers' jobs run. |
| `sandbox_runtime_class` | `kata` | The RuntimeClass of the sandbox (`gvisor` if Kata cannot be used). |
| `radicle_home` | none | The node's `RAD_HOME`. Needed to read `.radicle/ci.yaml` from the commit and to read approvals; without it nothing runs (a stranger's patch always waits). |
| `rad_path` | `rad` | The `rad` program used for `rad cob log`. |

```yaml
allowed_images:
  - registry.example/ci/node@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
radicle_home: /var/lib/radicle
```

Environment: `CI_ADAPTER_CONFIG` (path of that file) and, with `--print-jobs` only, `CI_ADAPTER_CI_YAML` (a spec to use instead of the commit's).

## Build and test

```sh
cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked && cargo deny check
```

`ci-adapter --print-jobs` (with `CI_ADAPTER_CONFIG`, and optionally `CI_ADAPTER_CI_YAML`) prints the Jobs a request would create instead of answering the broker. The minimum supported Rust version is 1.89 (CI tests it).

## Status

0.0.x: the policy, the approvals reader, the spec parser (with hard limits), the Job renderer, the broker protocol and the reading of the spec and the tar of the commit from the node's Radicle storage are built and tested (78 tests; the approvals reader against real `rad` 1.10.3 output). **Not built yet:** the cluster mode (create the Jobs through the Kubernetes API, stream
`git archive` into the source container, follow the pods, copy logs): it needs the CI namespaces on a cluster and is built after the node rebuild (ADR-0017, follow-up FU-0253). Until then a run that would start a Job
finishes as a failure that says so. Licence: 0BSD.
