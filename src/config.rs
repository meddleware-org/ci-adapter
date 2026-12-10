//! The adapter's own configuration: where jobs run and which images they may use.
//!
//! Role: read once at start from the YAML file named by `CI_ADAPTER_CONFIG`. Nothing in a repository's `.radicle/ci.yaml` can widen this: the repository
//! may ask for an image, but only one the operator listed here, by digest, is run.
//!
//! Main exports: [`Config`], [`Config::from_yaml`].

use serde::Deserialize;

/// Operator settings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Config {
    /// Namespace of the hardened pods for delegates (`ci-jobs`).
    #[serde(default = "default_jobs_namespace")]
    pub jobs_namespace: String,
    /// Namespace of the sandboxed pods for approved strangers (`ci-sandbox`).
    #[serde(default = "default_sandbox_namespace")]
    pub sandbox_namespace: String,
    /// The RuntimeClass of the sandbox (`kata`; `gvisor` when Kata cannot be used).
    #[serde(default = "default_runtime_class")]
    pub sandbox_runtime_class: String,
    /// Images a job may use, each `registry/path@sha256:<64 hex>`. A job naming anything else is refused.
    pub allowed_images: Vec<String>,
    /// The Radicle home (`RAD_HOME`) whose `storage/` holds the repositories; needed to read `.radicle/ci.yaml` and to archive the commit.
    #[serde(default)]
    pub radicle_home: Option<String>,
    /// The base URL of the report pages (`https://source.meddleware.dev/ci`), for the broker's link.
    #[serde(default)]
    pub info_base_url: Option<String>,
}

/// The namespace for a delegate's jobs unless the operator names another (ADR-0017).
fn default_jobs_namespace() -> String {
    "ci-jobs".into()
}
/// The namespace for approved foreign code unless the operator names another.
fn default_sandbox_namespace() -> String {
    "ci-sandbox".into()
}
/// The VM-grade runtime class for sandboxed jobs (Kata Containers; D159).
fn default_runtime_class() -> String {
    "kata".into()
}

impl Config {
    /// Parse the YAML, checking that every allowed image is pinned by digest.
    ///
    /// # Errors
    /// A message naming the problem (never the file's contents).
    pub fn from_yaml(text: &str) -> Result<Self, String> {
        let cfg: Config = serde_yaml_ng::from_str(text)
            .map_err(|e| format!("the adapter configuration is not valid: {e}"))?;
        for image in &cfg.allowed_images {
            if !crate::spec::is_digest_pinned(image) {
                return Err(format!(
                    "allowed image '{image}' is not pinned by sha256 digest"
                ));
            }
        }
        if cfg.allowed_images.is_empty() {
            return Err("allowed_images is empty: no job could run".into());
        }
        Ok(cfg)
    }
}
