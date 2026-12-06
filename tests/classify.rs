//! The trust policy (D159) as a table: who may run what, in which tier. Every row is a sentence of the policy.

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

#[test]
fn a_delegates_push_runs_trusted() {
    assert_eq!(
        classify(&push("push", DELEGATE, false), &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Ci)
    );
}

#[test]
fn a_delegates_patch_runs_trusted() {
    assert_eq!(
        classify(&patch(DELEGATE, &[]), &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Ci)
    );
}

#[test]
fn a_delegates_tag_goes_to_the_release_lane_not_to_ci() {
    assert_eq!(
        classify(&push("tag", DELEGATE, false), &AppliedBy(vec![])),
        run(Tier::Trusted, Lane::Release)
    );
}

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

#[test]
fn an_unapproved_strangers_patch_waits_and_says_how_to_approve_it() {
    match classify(&patch(STRANGER, &[]), &AppliedBy(vec![])) {
        Decision::Skip(why) => assert!(why.contains(&approval_label(COMMIT)), "{why}"),
        other => panic!("expected a skip, got {other:?}"),
    }
}

#[test]
fn a_patch_approved_by_a_delegate_runs_sandboxed() {
    let label = approval_label(COMMIT);
    assert_eq!(
        classify(&patch(STRANGER, &[&label]), &AppliedBy(vec![DELEGATE])),
        run(Tier::Sandboxed, Lane::Ci)
    );
}

#[test]
fn a_label_the_stranger_applied_to_their_own_patch_counts_for_nothing() {
    let label = approval_label(COMMIT);
    assert!(is_skip(&classify(
        &patch(STRANGER, &[&label]),
        &AppliedBy(vec![STRANGER])
    )));
}

#[test]
fn an_approval_of_another_commit_does_not_carry_over() {
    let other = approval_label("ffffffffffffffffffffffffffffffffffffffff");
    assert!(is_skip(&classify(
        &patch(STRANGER, &[&other]),
        &AppliedBy(vec![DELEGATE])
    )));
}

#[test]
fn a_label_with_no_known_applier_counts_for_nothing() {
    let label = approval_label(COMMIT);
    assert!(is_skip(&classify(
        &patch(STRANGER, &[&label]),
        &AppliedBy(vec![])
    )));
}

#[test]
fn a_private_repository_never_runs_even_for_a_delegate() {
    assert!(is_skip(&classify(
        &push("push", DELEGATE, true),
        &AppliedBy(vec![DELEGATE])
    )));
}

#[test]
fn an_unknown_event_type_never_runs() {
    assert!(is_skip(&classify(
        &push("somethingnew", DELEGATE, false),
        &AppliedBy(vec![DELEGATE])
    )));
}

#[test]
fn a_request_without_an_author_or_commit_never_runs() {
    let line = r#"{"request":"trigger","event_type":"push","repository":{"id":"rad:z3test","delegates":["did:key:z6MkDelegate"]}}"#;
    let req = ci_adapter::event::Request::parse(line).unwrap();
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

#[test]
fn a_commit_that_is_not_hexadecimal_never_runs() {
    let line = r#"{"request":"trigger","event_type":"push","repository":{"id":"rad:z3test","delegates":["did:key:z6MkDelegate"]},"pusher":{"id":"did:key:z6MkDelegate"},"after":"main; rm -rf /"}"#;
    let req = ci_adapter::event::Request::parse(line).unwrap();
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}

#[test]
fn the_pushers_alias_is_never_trusted() {
    let line = format!(
        r#"{{"request":"trigger","event_type":"push","repository":{{"id":"rad:z3test","delegates":["{DELEGATE}"]}},"pusher":{{"id":"{STRANGER}","alias":"{DELEGATE}"}},"after":"{COMMIT}"}}"#
    );
    let req = ci_adapter::event::Request::parse(&line).unwrap();
    assert!(is_skip(&classify(&req, &AppliedBy(vec![]))));
}
