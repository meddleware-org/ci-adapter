# Changelog

## [Unreleased]

## [0.0.2] - 2026-12-10

### Added
- `source`: reads `.radicle/ci.yaml` at the request's commit from the node's Radicle storage (`<radicle_home>/storage/<id>`), and builds the `git archive` command whose tar stream the cluster mode will write to the job's source container. The repository id and the commit are validated before they reach a path or a command line; `git` runs with an empty environment, no configuration files and no hooks. A commit without the file is a success with nothing to run; a commit the storage does not have is an error. New configuration key `radicle_home`. 7 tests (a real `git`, a throwaway repository, and the binary end to end).

## [0.0.1] - 2026-12-06

- First version (not released yet): the broker's request and response types, the trust policy (delegate, approved stranger, stranger; private repositories never run), the `.radicle/ci.yaml` parser with the operator's image allow-list, the hardened Job renderer and the
  binary with `--print-jobs`. 42 tests. The cluster mode and the approvals source are not built yet.
