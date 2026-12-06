//! `ci_adapter`: every decision of the Radicle CI broker adapter, as plain functions.
//!
//! Role: the broker (`cib`) starts the adapter once per CI trigger, writes one line of JSON to its standard input and reads at most two lines from its
//! standard output. Between those, five questions are answered here, each in its own module so each is tested without a cluster:
//!
//! 1. [`event`]: what did the broker send (a push, a tag, a patch) and who asked?
//! 2. [`classify`]: may this run, and in which tier (trusted, or sandboxed after a delegate's approval, or not at all)?
//! 3. [`spec`]: what does the repository's `.radicle/ci.yaml` ask for, and is it allowed (images by digest, resource classes)?
//! 4. [`job`]: what is the hardened Kubernetes `Job` that runs it?
//! 5. [`response`]: what lines go back to the broker?
//!
//! Main exports: [`event::Request`], [`classify::classify`], [`spec::RunSpec`], [`job::render_job`], [`response::Response`].
//! The rules (D159 in the workspace's decision log): code from a delegate runs in a hardened pod with no secrets; code from anyone else never runs until
//! a delegate approves that exact commit, and then runs only in a sandboxed (VM-grade) pod with no network and no secrets; a private repository never runs.

pub mod classify;
pub mod config;
pub mod event;
pub mod job;
pub mod response;
pub mod spec;
