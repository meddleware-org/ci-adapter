//! A repository's `.radicle/ci.yaml`: what it asks for, checked against what the operator allows.
//!
//! Role: the file is **untrusted input** (it comes from the commit being tested). It can choose from a short menu, never widen it: the image must be one of
//! the operator's allowed images (by digest), the resource class is one of three, shell lines are passed to the shell inside the job and nowhere else, and
//! the names become Kubernetes object names so they are restricted to DNS labels.
//!
//! Main exports: [`RunSpec`], [`JobSpec`], [`Resources`], [`Network`], [`RunSpec::parse`], [`is_digest_pinned`].

use serde::Deserialize;
use serde_saphyr::{Budget, Options};

/// How much a job may use; the limits are fixed in [`crate::job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resources {
    /// 1 CPU, 2 GiB, 30 minutes.
    Small,
    /// 2 CPU, 4 GiB, 60 minutes.
    Medium,
    /// 4 CPU, 8 GiB, 120 minutes.
    Large,
}

/// Network a trusted job may have. The sandbox ignores this and has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    /// No network.
    #[default]
    None,
    /// DNS and the package mirrors the operator allows.
    Mirrors,
}

/// One job of a run.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobSpec {
    /// A DNS label: becomes part of the Kubernetes Job's name.
    pub name: String,
    /// The image, which must be one of the operator's allowed images.
    pub image: String,
    /// Shell lines, run in order with `set -e`.
    pub run: Vec<String>,
    /// The resource class.
    pub resources: Resources,
    /// The network the job wants (a delegate's job only).
    #[serde(default)]
    pub needs_network: Network,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunSpec {
    /// The format version of the file: `1` (the only one), and the default when the key is absent. A later version is refused, not guessed at.
    #[serde(default = "first_version")]
    pub version: u32,
    /// The jobs, run one after another.
    pub jobs: Vec<JobSpec>,
}

/// The format version a file without a `version` key means.
fn first_version() -> u32 {
    1
}

/// The limits the YAML parser enforces on an untrusted spec: shallow nesting, no anchors or aliases, a few thousand nodes, one document. The format is a short list of
/// small objects, so these are far above any real file and far below anything that costs time or memory (audit F4).
pub fn parser_options() -> Options {
    let mut budget = Budget::default();
    // A spec is `jobs` > a job > `run` > a line: four levels; twelve leaves room for flow style without allowing a deep attack.
    budget.max_depth = 12;
    budget.flow_nesting_limit = 12;
    // Anchors and aliases have no use here and are how a small file expands into a huge one.
    budget.max_aliases = 0;
    budget.max_anchors = 0;
    budget.max_events = 20_000;
    budget.max_nodes = 5_000;
    budget.max_total_scalar_bytes = 128 * 1024;
    budget.max_documents = 1;
    let mut options = Options::default();
    options.budget = Some(budget);
    options
}

/// Read `text` as YAML into `T` with the limits above; the error names a position at most, never the text.
///
/// # Errors
/// A fixed sentence, with the line and column when the parser knows them.
pub fn from_yaml<T: serde::de::DeserializeOwned>(text: &str, what: &str) -> Result<T, String> {
    serde_saphyr::from_str_with_options(text, parser_options()).map_err(|e| match e.location() {
        Some(at) => format!(
            "{what} is not valid (or exceeds the parser's limits) at line {}, column {}",
            at.line(),
            at.column()
        ),
        None => format!("{what} is not valid (or exceeds the parser's limits)"),
    })
}

/// True for `…@sha256:` followed by exactly 64 lower-case hex digits.
pub fn is_digest_pinned(image: &str) -> bool {
    match image.rsplit_once("@sha256:") {
        Some((name, hex)) => {
            !name.is_empty()
                && hex.len() == 64
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }
        None => false,
    }
}

/// True for a Kubernetes-safe DNS label of at most 20 characters (the run id and the name share the 63 allowed).
fn is_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 20
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

impl RunSpec {
    /// Parse and validate `.radicle/ci.yaml`.
    ///
    /// # Errors
    /// A message for the broker's report: what is wrong, never the file's text.
    pub fn parse(text: &str, allowed_images: &[String]) -> Result<Self, String> {
        let spec: RunSpec = from_yaml(text, ".radicle/ci.yaml")?;
        if spec.version != 1 {
            return Err("ci.yaml: this adapter reads format version 1 only".into());
        }
        if spec.jobs.is_empty() || spec.jobs.len() > 8 {
            return Err("ci.yaml must define between 1 and 8 jobs".into());
        }
        let mut seen = std::collections::HashSet::new();
        // Jobs are named by position in every message: a name or an image is the file's own text and is never repeated.
        for (n, job) in spec.jobs.iter().enumerate() {
            let at = n + 1;
            if !is_label(&job.name) {
                return Err(format!(
                    "job {at}: the name must be 1 to 20 lower-case letters, digits or dashes"
                ));
            }
            if !seen.insert(job.name.as_str()) {
                return Err(format!("job {at}: the name is used by an earlier job"));
            }
            if !allowed_images.iter().any(|a| a == &job.image) {
                return Err(format!(
                    "job {at}: the image is not one the operator allows (images are pinned by digest)"
                ));
            }
            if job.run.is_empty()
                || job.run.len() > 64
                || job.run.iter().any(|l| l.len() > 2000 || l.contains('\0'))
            {
                return Err(format!(
                    "job {at}: run needs 1 to 64 lines of at most 2000 characters"
                ));
            }
        }
        Ok(spec)
    }
}
