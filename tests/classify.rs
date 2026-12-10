//! The trust policy (D159) as a table: who may run what, in which tier. Every row is a sentence of the policy.

/// Shared fixtures: the request builders and the approvals stub.
mod common;
use ci_adapter::classify::{Decision, Lane, Tier, approval_label, classify};
use common::*;

/// A shortcut for the expected run.
fn run(tier: Tier, lane: Lane) -> Decision {
    Decision::Run {
        tier,
        lane,
        commit: COMMIT.to_string(),
    }
}

/// Whether a decision is a skip.
fn is_skip(d: &Decision) -> bool {
    matches!(d, Decision::Skip(_))
}

/// A delegate's push runs in the trusted tier.
#[test]
fn a_delegates_push_runs_trusted() {
    assert_eq!(
        classify(&push("push", DELEGATE, false), &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Ci)
    );
}

/// A delegate's patch runs in the trusted tier.
#[test]
fn a_delegates_patch_runs_trusted() {
    assert_eq!(
        classify(&patch(DELEGATE, &[]), &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Ci)
    );
}

/// A delegate's tag starts the release lane; the adapter starts no job for it.
#[test]
fn a_delegates_tag_goes_to_the_release_lane_not_to_ci() {
    assert_eq!(
        classify(&push("tag", DELEGATE, false), &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Release)
    );
}

/// A stranger's push or tag never runs, whatever it carries.
#[test]
fn a_strangers_push_and_tag_never_run() {
    assert!(is_skip(&classify(
        &push("push", STRANGER, false),
        &AppliedBy(vec![DELEGATE])
    )));
    assert!(is_skip(&classify(
        &push("tag", STRANGER, false),
        &AppliedBy(vec![DELEGATE])
    )));
}

/// An unapproved stranger's patch is skipped, and the reason names the label a delegate applies.
#[test]
fn an_unapproved_strangers_patch_waits_and_says_how_to_approve_it() {
    match classify(&patch(STRANGER, &[]), &AppliedBy(vec![])) {
        Decision::Skip(why) => assert!(why.contains(&approval_label(COMMIT)), "{why}"),
        other => panic!("expected a skip, got {other:?}"),
    }
}

/// A patch whose exact commit a delegate approved runs, and only in the sandbox tier.
#[test]
fn a_patch_approved_by_a_delegate_runs_sandboxed() {
    let label = approval_label(COMMIT);
    assert_eq!(
        classify(&patch(STRANGER, &[&label]), &AppliedBy(vec![DELEGATE])),
        run(Tier::Sandboxed, Lane::Ci)
    );
}

/// A self-applied approval label is ignored: only a delegate's counts.
#[test]
fn a_label_the_stranger_applied_to_their_own_patch_counts_for_nothing() {
    let label = approval_label(COMMIT);
    assert!(is_skip(&classify(
        &patch(STRANGER, &[&label]),
        &AppliedBy(vec![STRANGER])
    )));
}

/// An approval names one commit; a new revision needs a new approval.
#[test]
fn an_approval_of_another_commit_does_not_carry_over() {
    let other = approval_label("ffffffffffffffffffffffffffffffffffffffff");
    assert!(is_skip(&classify(
        &patch(STRANGER, &[&other]),
        &AppliedBy(vec![DELEGATE])
    )));
}

/// A label whose applier cannot be found is not an approval.
#[test]
fn a_label_with_no_known_applier_counts_for_nothing() {
    let label = approval_label(COMMIT);
    assert!(is_skip(&classify(
        &patch(STRANGER, &[&label]),
        &AppliedBy(vec![])
    )));
}

/// A private repository never runs on this path, even for a delegate (Radicle's transport is not safe for private data).
#[test]
fn a_private_repository_never_runs_even_for_a_delegate() {
    assert!(is_skip(&classify(
        &push("push", DELEGATE, true),
        &AppliedBy(vec![DELEGATE])
    )));
}

/// A request that does not say whether the repository is private is treated as private, never run (fail closed).
#[test]
fn a_request_that_omits_private_is_treated_as_private() {
    let line = r#"{"request":"trigger","version":1,"event_type":"push","repository":{"id":"rad:z3test","delegates":["did:key:z6MkDelegate"]},"pusher":{"id":"did:key:z6MkDelegate"},"after":"0123456789abcdef0123456789abcdef01234567","branch":"main"}"#;
    let req = ci_adapter::event::Request::parse(line).unwrap();
    assert!(req.repository.private);
    assert!(is_skip(&classify(&req, &AppliedBy(vec![DELEGATE]))));
}

/// An event type the adapter does not know is refused, not guessed at.
#[test]
fn an_unknown_event_type_never_runs() {
    assert!(is_skip(&classify(
        &push("somethingnew", DELEGATE, false),
        &AppliedBy(vec![DELEGATE])
    )));
}

/// A request that lacks an author or a commit is refused.
#[test]
fn a_request_without_an_author_or_commit_never_runs() {
    let line = r#"{"request":"trigger","event_type":"push","repository":{"id":"rad:z3test","delegates":["did:key:z6MkDelegate"]}}"#;
    let req = ci_adapter::event::Request::parse(line).unwrap();
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

/// A commit that is not hexadecimal never reaches a shell or a Job.
#[test]
fn a_commit_that_is_not_hexadecimal_never_runs() {
    let line = r#"{"request":"trigger","event_type":"push","repository":{"id":"rad:z3test","delegates":["did:key:z6MkDelegate"]},"pusher":{"id":"did:key:z6MkDelegate"},"after":"main; rm -rf /"}"#;
    let req = ci_adapter::event::Request::parse(line).unwrap();
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

/// Only the identifier decides who a pusher is; a display alias that looks like a delegate's is ignored.
#[test]
fn the_pushers_alias_is_never_trusted() {
    let line = format!(
        r#"{{"request":"trigger","event_type":"push","repository":{{"id":"rad:z3test","delegates":["{DELEGATE}"]}},"pusher":{{"id":"{STRANGER}","alias":"{DELEGATE}"}},"after":"{COMMIT}"}}"#
    );
    let req = ci_adapter::event::Request::parse(&line).unwrap();
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

/// Audit F2(a): a stranger's revision on a delegate's patch is judged by the revision's author, so it does not run trusted.
#[test]
fn a_strangers_revision_on_a_delegates_patch_is_not_trusted() {
    let req = patch_with_revision(DELEGATE, Some(STRANGER), &[]);
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

/// A delegate's revision on a stranger's patch may carry the stranger's commits, so it too needs an approval; it is not trusted for being the delegate's.
#[test]
fn a_delegates_revision_on_a_strangers_patch_is_not_trusted() {
    let req = patch_with_revision(STRANGER, Some(DELEGATE), &[]);
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

/// A revision the broker lists without an author is not trusted (fail closed), even on a delegate's patch.
#[test]
fn a_revision_without_an_author_is_not_trusted() {
    let req = patch_with_revision(DELEGATE, None, &[]);
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

/// A delegate's patch with a delegate's revision runs trusted (the case the tests above must not break).
#[test]
fn a_delegates_patch_and_revision_run_trusted() {
    let req = patch_with_revision(DELEGATE, Some(DELEGATE), &[]);
    assert_eq!(
        classify(&req, &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Ci)
    );
}

/// A stranger's revision on a delegate's patch runs sandboxed once a delegate approved exactly that commit.
#[test]
fn a_strangers_revision_runs_sandboxed_with_an_approval() {
    let label = approval_label(COMMIT);
    let req = patch_with_revision(DELEGATE, Some(STRANGER), &[&label]);
    assert_eq!(
        classify(&req, &AppliedBy(vec![DELEGATE])),
        run(Tier::Sandboxed, Lane::Ci)
    );
}
