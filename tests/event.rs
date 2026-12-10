//! Reading the broker's line: tolerant of fields it adds later, strict about the kind of request.

use ci_adapter::event::{EventError, EventType, Request};
use ci_adapter::response::Response;

/// Fields the adapter does not read do not break parsing (the broker adds fields over time).
#[test]
fn unknown_fields_are_ignored() {
    let line = r#"{"request":"trigger","event_type":"push","brand_new":42,"repository":{"id":"rad:z3","extra":[1]},"pusher":{"id":"d","x":1},"after":"abcdef0"}"#;
    assert_eq!(Request::parse(line).unwrap().event_type, EventType::Push);
}

/// A line that is not a `trigger` request is refused.
#[test]
fn a_request_of_another_kind_is_refused() {
    let line = r#"{"request":"cancel","event_type":"push","repository":{"id":"rad:z3"}}"#;
    assert_eq!(Request::parse(line), Err(EventError::UnsupportedKind));
}

/// Garbage is reported as malformed, and the error does not repeat the line (it may hold data).
#[test]
fn garbage_is_malformed_and_the_error_does_not_echo_the_line() {
    let err = Request::parse("{\"secret\": \"hunter2\"")
        .unwrap_err()
        .to_string();
    assert!(!err.contains("hunter2"), "{err}");
}

/// The commit a patch run uses is the patch's newest revision.
#[test]
fn a_patchs_commit_is_its_newest_revision() {
    let line = r#"{"request":"trigger","event_type":"patch","repository":{"id":"rad:z3"},"patch":{"id":"p","author":{"id":"d"},"revisions":[{"oid":"aaaaaaa"},{"oid":"bbbbbbb"}]}}"#;
    assert_eq!(Request::parse(line).unwrap().commit(), Some("bbbbbbb"));
}

/// The two response lines serialise exactly as the broker expects.
#[test]
fn response_lines_are_the_two_the_broker_reads() {
    assert_eq!(
        Response::triggered("ci-1", None).to_line(),
        "{\"response\":\"triggered\",\"run_id\":{\"id\":\"ci-1\"}}\n"
    );
    assert_eq!(
        Response::triggered("ci-1", Some("https://x/y".into())).to_line(),
        "{\"response\":\"triggered\",\"run_id\":{\"id\":\"ci-1\"},\"info_url\":\"https://x/y\"}\n"
    );
    assert_eq!(
        Response::finished(true).to_line(),
        "{\"response\":\"finished\",\"result\":\"success\"}\n"
    );
    assert_eq!(
        Response::finished(false).to_line(),
        "{\"response\":\"finished\",\"result\":\"failure\"}\n"
    );
}

/// A push request exactly as `radicle-ci-broker` 0.32.1 builds it (the file is the broker's own output, not our guess of it) (`cibtool trigger --message`, 2026-12-10): it parses, and its fields are the ones the policy reads.
#[test]
fn a_real_broker_push_line_parses() {
    let line = include_str!("fixtures/broker-push.json");
    // The broker's own line must parse; the assertions below are the fields the policy reads.
    let req = Request::parse(line.trim()).expect("the broker's own line parses");
    assert_eq!(req.repository.id, "rad:z4Jgh9G4ezvkmy7ekxL57fPxuJgn2");
    assert!(!req.repository.private);
    assert_eq!(
        req.repository.delegates,
        vec!["did:key:z6MkebTJZHba6qEtRZDYWpPmQ1z7Pj5oPeVw9KKLLeYbKUQs".to_string()]
    );
    assert_eq!(
        req.author().map(|a| a.id.as_str()),
        Some("did:key:z6MkebTJZHba6qEtRZDYWpPmQ1z7Pj5oPeVw9KKLLeYbKUQs")
    );
    assert_eq!(
        req.commit(),
        Some("c8312b8da8a29fc18e3549760a5064e683396fb5")
    );
    assert!(req.author_is_delegate());
}

/// A patch request exactly as the broker builds it from a queued patch event: the patch's author, labels and revisions (with their authors) are all present.
#[test]
fn a_real_broker_patch_line_parses_with_revision_authors() {
    let line = include_str!("fixtures/broker-patch.json");
    let req = Request::parse(line.trim()).expect("the broker's own line parses");
    // The patch section carries the id, labels and revisions the policy needs.
    let patch = req.patch.as_ref().expect("a patch");
    assert_eq!(patch.id, "a2ccb1152fc805d968086107704be376a13d65f0");
    assert_eq!(patch.labels, vec!["ci-approved:ddc2204".to_string()]);
    assert_eq!(patch.revisions.len(), 1);
    assert!(
        patch.revisions[0].author.is_some(),
        "the broker names the revision's author"
    );
    assert_eq!(
        req.commit(),
        Some("ddc2204b3bee850e7ca5e87a05193eb2184b4aab")
    );
    assert!(
        req.author_is_delegate(),
        "the patch and its revision are by the delegate"
    );
}
