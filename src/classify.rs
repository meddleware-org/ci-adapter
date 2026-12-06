//! Who may run what: the trust policy of D159, as one pure function.
//!
//! Role: the broker's filters cannot express "a delegate approved this commit", so the adapter decides. The rules, in order:
//!
//! 1. A private repository never runs (Radicle's transport for private repositories is unsafe, D158).
//! 2. An event the adapter does not know, or one with no author or no commit, never runs.
//! 3. A change by a **delegate** runs in the [`Tier::Trusted`] pods: hardened, no secrets. (A *tag* by a delegate is a release: it is handed to the release lane
//!    ([`Lane::Release`]), which is the only place credentials exist and which this adapter never starts a job for.)
//! 4. A patch by anyone else runs only if a delegate approved **that exact commit** (label `ci-approved:<commit>` applied by a delegate), and then only in the
//!    [`Tier::Sandboxed`] pods (a VM-grade runtime, no network, no secrets). A new revision has a new commit, so an approval never carries over.
//! 5. Everything else (a stranger's push or tag, an unapproved patch) is skipped with a reason the broker's report shows.
//!
//! Who applied a label is not in the broker's message, so the adapter asks an [`Approvals`] source (the patch's collaborative object, read from the node's
//! storage); a label that no delegate applied counts for nothing.
//!
//! Main exports: [`classify`], [`Decision`], [`Tier`], [`Lane`], [`Approvals`], [`approval_label`].

use crate::event::{EventType, Request};

/// The pods a run goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// A delegate's change: a hardened pod with no secrets and egress only to the package mirrors.
    Trusted,
    /// An approved stranger's patch: a sandboxed (VM-grade) pod, no network, no secrets.
    Sandboxed,
}

/// Which pipeline handles a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// Test, lint, build: the pods of [`Tier`].
    Ci,
    /// A delegate's tag: the release lane (signing and publishing), which is not this adapter's business.
    Release,
}

/// The outcome of classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Run `commit` in the pods of `tier` for `lane`.
    Run {
        /// The pods.
        tier: Tier,
        /// The pipeline.
        lane: Lane,
        /// The commit to check out.
        commit: String,
    },
    /// Do not run; the string says why (shown on the broker's report page).
    Skip(String),
}

/// Who applied a label to a patch: the part of the policy the broker's message does not carry.
pub trait Approvals {
    /// The DIDs that applied `label` to patch `patch_id` (read from the patch's collaborative object).
    fn label_appliers(&self, patch_id: &str, label: &str) -> Vec<String>;
}

/// The label a delegate puts on a patch to approve running exactly `commit`.
pub fn approval_label(commit: &str) -> String {
    format!("ci-approved:{commit}")
}

/// Classify a request. See the module documentation for the rules.
pub fn classify(req: &Request, approvals: &dyn Approvals) -> Decision {
    if req.repository.private {
        return Decision::Skip("private repositories are not run".into());
    }
    let (Some(author), Some(commit)) = (req.author(), req.commit()) else {
        return Decision::Skip("the event names no author or no commit".into());
    };
    if commit.len() < 7 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
        return Decision::Skip("the commit is not a hexadecimal object id".into());
    }
    let delegate = req.author_is_delegate();
    match req.event_type {
        EventType::Other => Decision::Skip("an event type this adapter does not run".into()),
        EventType::Push if delegate => Decision::Run {
            tier: Tier::Trusted,
            lane: Lane::Ci,
            commit: commit.to_string(),
        },
        EventType::Tag if delegate => Decision::Run {
            tier: Tier::Trusted,
            lane: Lane::Release,
            commit: commit.to_string(),
        },
        EventType::Push | EventType::Tag => Decision::Skip(format!(
            "{} is not a delegate: pushes and tags by others never run",
            author.id
        )),
        EventType::Patch if delegate => Decision::Run {
            tier: Tier::Trusted,
            lane: Lane::Ci,
            commit: commit.to_string(),
        },
        EventType::Patch => {
            let Some(patch) = req.patch.as_ref() else {
                return Decision::Skip("a patch event without a patch".into());
            };
            let label = approval_label(commit);
            // The label must be on the patch AND have been applied by a delegate: a stranger can label their own patch.
            let by_delegate = patch.labels.iter().any(|l| l == &label)
                && approvals
                    .label_appliers(&patch.id, &label)
                    .iter()
                    .any(|a| req.repository.delegates.contains(a));
            if by_delegate {
                Decision::Run {
                    tier: Tier::Sandboxed,
                    lane: Lane::Ci,
                    commit: commit.to_string(),
                }
            } else {
                Decision::Skip(format!(
                    "awaiting approval by a delegate: label the patch `{label}`"
                ))
            }
        }
    }
}
