//! Who applied a label, from the patch's operation log. The log in `tests/fixtures/patch-cob-log.txt` is real output of `rad cob log` (rad 1.10.3, 2026-12-10):
//! a patch opened by one key that added the label `ci-approved:abc`, then `ci-approved:ddc2204` beside it, then deleted `ci-approved:abc`.

use ci_adapter::approvals::{RadApprovals, appliers_from_log};
use ci_adapter::classify::Approvals;
use std::os::unix::fs::PermissionsExt;

/// The real log.
const REAL: &str = include_str!("fixtures/patch-cob-log.txt");
/// The key that made every operation in the real log (a throwaway identity).
const KEY: &str = "z6MkebTJZHba6qEtRZDYWpPmQ1z7Pj5oPeVw9KKLLeYbKUQs";

/// A label that is still on the patch belongs to the author of the operation that added it, as a DID.
#[test]
fn a_label_still_present_is_credited_to_the_author_who_added_it() {
    assert_eq!(
        appliers_from_log(REAL, "ci-approved:ddc2204"),
        vec![format!("did:key:{KEY}")]
    );
}

/// A label that a later operation left out is gone: it approves nothing.
#[test]
fn a_deleted_label_counts_for_nothing() {
    assert!(appliers_from_log(REAL, "ci-approved:abc").is_empty());
}

/// A label that was never on the patch has no applier.
#[test]
fn an_unknown_label_has_no_applier() {
    assert!(appliers_from_log(REAL, "ci-approved:nothere").is_empty());
}

/// A stranger's later operation that writes the whole label set again, keeping the approval, does not take the credit: it stays with the author who added it.
#[test]
fn an_unrelated_later_operation_does_not_take_over_the_credit() {
    let log = REAL
        .replace("ci-approved:abc", "unrelated")
        .replace(KEY, "z6MkDELEGATE");
    // The newest operation (printed first) is by a stranger and writes the set again, keeping the approval.
    let stranger = "commit   ffff\nparent   0b53b2fe7689f7e1368ba08102507230b0128d3c\nauthor   z6MkSTRANGER\ndate     now\n\n    {\n      \"type\": \"label\",\n      \"labels\": [\"ci-approved:ddc2204\", \"unrelated\", \"mine\"]\n    }\n\n";
    let appliers = appliers_from_log(&format!("{stranger}{log}"), "ci-approved:ddc2204");
    assert_eq!(appliers, vec!["did:key:z6MkDELEGATE".to_string()]);
}

/// The audit's negative case: a delegate's approval removed and then re-added by the patch's author is credited to the author, who is not a delegate.
#[test]
fn a_label_removed_and_re_added_by_someone_else_is_theirs() {
    // Oldest first: a delegate adds the approval; the delegate removes it; the stranger adds it back. Printed newest first.
    let log = "commit   c3\nparent   c2\nauthor   z6MkSTRANGER\ndate     d\n\n    {\"type\":\"label\",\"labels\":[\"ci-approved:x\"]}\n\n\
               commit   c2\nparent   c1\nauthor   z6MkDELEGATE\ndate     d\n\n    {\"type\":\"label\",\"labels\":[]}\n\n\
               commit   c1\nparent   c0\nauthor   z6MkDELEGATE\ndate     d\n\n    {\"type\":\"label\",\"labels\":[\"ci-approved:x\"]}\n";
    assert_eq!(
        appliers_from_log(log, "ci-approved:x"),
        vec!["did:key:z6MkSTRANGER".to_string()]
    );
}

/// A history that merged (an operation with two parents) has no single order, so nothing is approved.
#[test]
fn a_merged_history_approves_nothing() {
    let log = "commit   c2\nparent   c1a\nparent   c1b\nauthor   z6MkDELEGATE\ndate     d\n\n    {\"type\":\"label\",\"labels\":[\"ci-approved:x\"]}\n";
    assert!(appliers_from_log(log, "ci-approved:x").is_empty());
}

/// Anything the reader cannot understand approves nothing: garbage, a block with no author, an operation that is not JSON.
#[test]
fn unreadable_logs_approve_nothing() {
    for bad in [
        "",
        "garbage\n",
        "commit c1\nparent c0\ndate d\n\n    {\"type\":\"label\",\"labels\":[\"a\"]}\n",
        "commit c1\nparent c0\nauthor k\n\n    {not json\n",
    ] {
        assert!(appliers_from_log(bad, "a").is_empty(), "{bad}");
    }
}

/// A fake `rad` that prints a fixed log: the command is built with the arguments `rad cob log` needs, and a failing `rad` approves nothing.
#[test]
fn the_rad_command_is_run_with_fixed_arguments_and_a_failure_approves_nothing() {
    let dir = std::env::temp_dir().join(format!("ci-adapter-rad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fixture = dir.join("log.txt");
    std::fs::write(&fixture, REAL).unwrap();
    let script = dir.join("rad");
    // The fake checks the arguments it is given (a wrong one fails) and prints the fixture.
    std::fs::write(
        &script,
        format!("#!/bin/sh\n[ \"$1 $2 $3 $5 $6 $7\" = \"cob log --repo --type xyz.radicle.patch --object\" ] || exit 3\n[ \"$4\" = \"rad:z3test\" ] || exit 4\n[ -n \"$RAD_HOME\" ] || exit 5\ncat {}\n", fixture.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let patch = "a2ccb1152fc805d968086107704be376a13d65f0";
    let ok = RadApprovals {
        rad: script.clone(),
        home: dir.clone(),
        rid: "rad:z3test".into(),
    };
    assert_eq!(
        ok.label_appliers(patch, "ci-approved:ddc2204"),
        vec![format!("did:key:{KEY}")]
    );
    // A repository id or patch id that is not plain never reaches the command line.
    let bad_rid = RadApprovals {
        rad: script.clone(),
        home: dir.clone(),
        rid: "rad:z3;rm -rf".into(),
    };
    assert!(
        bad_rid
            .label_appliers(patch, "ci-approved:ddc2204")
            .is_empty()
    );
    assert!(
        ok.label_appliers("--help", "ci-approved:ddc2204")
            .is_empty()
    );
    assert!(ok.label_appliers("abc", "ci-approved:ddc2204").is_empty());
    // A program that is not there gives nobody.
    let missing = RadApprovals {
        rad: dir.join("nope"),
        home: dir.clone(),
        rid: "rad:z3test".into(),
    };
    assert!(
        missing
            .label_appliers(patch, "ci-approved:ddc2204")
            .is_empty()
    );
    std::fs::remove_dir_all(dir).unwrap();
}
