# Security policy

Report privately through GitHub's security advisories for this repository (or the address in `https://meddleware.co.uk/.well-known/security.txt`).

## Scope

The adapter's decisions (who may run, in which tier) and the Job it renders (the isolation of a job pod). Out of scope: the Radicle node and its protocol (report upstream; note the 2026-09-23 notice on its transport), the CI broker, the container runtime and Kubernetes.

## Invariants (a report that breaks one is high severity)

1. Code from a non-delegate never runs unless a delegate approved that exact commit, and then only in the sandboxed tier.
2. No job pod gets a secret, a service-account token, a host path or the network of the sandbox.
3. A repository's `.radicle/ci.yaml` can never select an image the operator did not allow, by digest.
4. Standard output carries only broker responses; errors never echo input.

## Supported versions

Only the newest release (the `0.0.x` line, patch releases until the platform's mainnet launch). A fix is released as a new patch version; older ones are not patched.

## Disclosure

Report privately (above). Expect an acknowledgement within a few days; a confirmed finding is fixed and released before its details are published, and the report is credited unless you ask otherwise. Do not test against anyone's live node without their permission.
