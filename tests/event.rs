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
    assert_eq!(
        Request::parse(line),
        Err(EventError::UnsupportedKind("cancel".into()))
    );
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
