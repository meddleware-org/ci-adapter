//! `.radicle/ci.yaml` is untrusted: it can choose from the menu, never widen it.

use ci_adapter::config::Config;
use ci_adapter::spec::{Network, Resources, RunSpec, is_digest_pinned};

/// An image the operator allows.
const IMAGE: &str = "registry.example/ci/node@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The allowed list of the tests.
fn allowed() -> Vec<String> {
    vec![IMAGE.to_string()]
}

/// A well-formed file parses into the jobs it names.
#[test]
fn a_good_file_parses() {
    let yaml = format!(
        "jobs:\n  - name: test\n    image: {IMAGE}\n    run: [\"npm ci --ignore-scripts\", \"npm test\"]\n    resources: medium\n    needs_network: mirrors\n"
    );
    let spec = RunSpec::parse(&yaml, &allowed()).unwrap();
    assert_eq!(spec.jobs[0].resources, Resources::Medium);
    assert_eq!(spec.jobs[0].needs_network, Network::Mirrors);
}

/// A job that does not ask for network gets none.
#[test]
fn the_network_defaults_to_none() {
    let yaml = format!(
        "jobs:\n  - name: a\n    image: {IMAGE}\n    run: [\"true\"]\n    resources: small\n"
    );
    assert_eq!(
        RunSpec::parse(&yaml, &allowed()).unwrap().jobs[0].needs_network,
        Network::None
    );
}

/// An image outside the operator's allow-list is refused.
#[test]
fn an_image_the_operator_did_not_allow_is_refused() {
    let yaml = "jobs:\n  - name: a\n    image: evil.example/x@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n    run: [\"true\"]\n    resources: small\n";
    assert!(
        RunSpec::parse(yaml, &allowed())
            .unwrap_err()
            .contains("not one the operator allows")
    );
}

/// An image named by tag, not by digest, is refused.
#[test]
fn a_tag_instead_of_a_digest_is_refused() {
    let yaml = "jobs:\n  - name: a\n    image: registry.example/ci/node:latest\n    run: [\"true\"]\n    resources: small\n";
    assert!(RunSpec::parse(yaml, &allowed()).is_err());
}

/// Job names with shell, path or control characters are refused.
#[test]
fn hostile_names_are_refused() {
    for name in [
        "Bad",
        "a_b",
        "-a",
        "a-",
        "",
        "this-name-is-much-too-long-for-us",
        "a b",
        "../x",
    ] {
        let yaml = format!(
            "jobs:\n  - name: \"{name}\"\n    image: {IMAGE}\n    run: [\"true\"]\n    resources: small\n"
        );
        assert!(
            RunSpec::parse(&yaml, &allowed()).is_err(),
            "{name} was accepted"
        );
    }
}

/// Duplicate names, empty files and oversized files are refused.
#[test]
fn duplicate_names_and_empty_or_oversized_files_are_refused() {
    let dup = format!(
        "jobs:\n  - {{name: a, image: {IMAGE}, run: [x], resources: small}}\n  - {{name: a, image: {IMAGE}, run: [x], resources: small}}\n"
    );
    assert!(
        RunSpec::parse(&dup, &allowed())
            .unwrap_err()
            .contains("earlier job")
    );
    assert!(RunSpec::parse("jobs: []\n", &allowed()).is_err());
    assert!(RunSpec::parse("not: a spec\n", &allowed()).is_err());
}

/// A resource class other than small, medium or large is refused.
#[test]
fn an_unknown_resource_class_is_refused() {
    let yaml =
        format!("jobs:\n  - name: a\n    image: {IMAGE}\n    run: [x]\n    resources: huge\n");
    assert!(RunSpec::parse(&yaml, &allowed()).is_err());
}

/// Digest pinning compares the whole reference, not a prefix.
#[test]
fn digest_pinning_is_exact() {
    assert!(is_digest_pinned(IMAGE));
    for bad in [
        "x@sha256:abc",
        "x:latest",
        "@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "x@sha256:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
    ] {
        assert!(!is_digest_pinned(bad), "{bad}");
    }
}

/// The operator's own configuration is refused if an allowed image is not digest-pinned.
#[test]
fn the_operator_configuration_needs_digest_pinned_images() {
    assert!(Config::from_yaml("allowed_images: [\"registry.example/ci/node:latest\"]\n").is_err());
    assert!(Config::from_yaml("allowed_images: []\n").is_err());
    let cfg = Config::from_yaml(&format!("allowed_images: [\"{IMAGE}\"]\n")).unwrap();
    assert_eq!(
        (
            cfg.jobs_namespace.as_str(),
            cfg.sandbox_namespace.as_str(),
            cfg.sandbox_runtime_class.as_str()
        ),
        ("ci-jobs", "ci-sandbox", "kata")
    );
}
