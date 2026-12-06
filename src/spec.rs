//! A repository's `.radicle/ci.yaml`: what it asks for, checked against what the operator allows.
//!
//! Role: the file is **untrusted input** (it comes from the commit being tested). It can choose from a short menu, never widen it: the image must be one of
//! the operator's allowed images (by digest), the resource class is one of three, shell lines are passed to the shell inside the job and nowhere else, and
//! the names become Kubernetes object names so they are restricted to DNS labels.
//!
//! Main exports: [`RunSpec`], [`JobSpec`], [`Resources`], [`Network`], [`RunSpec::parse`], [`is_digest_pinned`].

use serde::Deserialize;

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
pub struct RunSpec {
    /// The jobs, run one after another.
    pub jobs: Vec<JobSpec>,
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
        let spec: RunSpec = serde_yaml_ng::from_str(text)
            .map_err(|e| format!(".radicle/ci.yaml is not valid: {e}"))?;
        if spec.jobs.is_empty() || spec.jobs.len() > 8 {
            return Err("ci.yaml must define between 1 and 8 jobs".into());
        }
        let mut seen = std::collections::HashSet::new();
        for job in &spec.jobs {
            if !is_label(&job.name) {
                return Err(format!(
                    "job name '{}' must be 1 to 20 lower-case letters, digits or dashes",
                    job.name
                ));
            }
            if !seen.insert(job.name.as_str()) {
                return Err(format!("job name '{}' is used twice", job.name));
            }
            if !allowed_images.iter().any(|a| a == &job.image) {
                return Err(format!(
                    "job '{}': image '{}' is not one the operator allows (images are pinned by digest)",
                    job.name, job.image
                ));
            }
            if job.run.is_empty()
                || job.run.len() > 64
                || job.run.iter().any(|l| l.len() > 2000 || l.contains('\0'))
            {
                return Err(format!(
                    "job '{}': run needs 1 to 64 lines of at most 2000 characters",
                    job.name
                ));
            }
        }
        Ok(spec)
    }
}
