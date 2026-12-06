//! Shared helpers of the integration tests: request builders and a stub approvals source.
//!
//! Role: build the broker's JSON in the shapes of `radicle-ci-broker`'s adapter guide, so a classification test reads as a sentence.

use ci_adapter::classify::Approvals;
use ci_adapter::event::Request;
use serde_json::{Value, json};

/// The maintainer, a delegate of the test repository.
pub const DELEGATE: &str = "did:key:z6MkDelegate";
/// Someone who is not a delegate.
pub const STRANGER: &str = "did:key:z6MkStranger";
/// A commit id.
pub const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The repository part of every request.
pub fn repo(private: bool) -> Value {
    json!({ "id": "rad:z3test", "name": "demo", "default_branch": "main", "private": private, "delegates": [DELEGATE] })
}

/// A push or tag request by `who`.
pub fn push(event: &str, who: &str, private: bool) -> Request {
    let v = json!({ "request": "trigger", "version": 1, "event_type": event, "repository": repo(private),
                    "pusher": { "id": who }, "before": "0".repeat(40), "after": COMMIT, "branch": "main", "commits": [COMMIT] });
    Request::parse(&v.to_string()).expect("a valid request")
}

/// A patch request by `who` with `labels`.
pub fn patch(who: &str, labels: &[&str]) -> Request {
    let v = json!({ "request": "trigger", "version": 1, "event_type": "patch", "repository": repo(false), "action": "created",
                    "patch": { "id": "p1", "author": { "id": who }, "labels": labels, "after": COMMIT,
                               "revisions": [{ "id": "r1", "oid": COMMIT, "author": { "id": who } }] } });
    Request::parse(&v.to_string()).expect("a valid request")
}

/// An approvals source that says the given DIDs applied every label.
pub struct AppliedBy(pub Vec<&'static str>);

impl Approvals for AppliedBy {
    /// The people who applied `label` to `_patch_id`, as the test fixture says.
    fn label_appliers(&self, _patch_id: &str, _label: &str) -> Vec<String> {
        self.0.iter().map(|s| s.to_string()).collect()
    }
}
