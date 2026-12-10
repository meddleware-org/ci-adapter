//! What the adapter prints back to the broker.
//!
//! Role: the broker reads at most two lines of JSON from standard output: `triggered` (with the run id and, optionally, a link for the report page), then
//! `finished` with a result. Nothing else may be written to standard output (the broker would read it as a response); logs go to standard error.
//! `radicle-ci-broker` 0.32.1 knows only the results `success` and `failure` (no `error`), so a crash is reported as a failure.
//!
//! Main exports: [`Response`], [`Response::to_line`].

use serde::Serialize;

/// The identifier of a run, as the broker stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunId {
    /// The adapter's own id for the run (the Kubernetes Job's name).
    pub id: String,
}

/// The two kinds of line the broker accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "response", rename_all = "lowercase")]
pub enum Response {
    /// The run started (or was recorded): the broker shows `info_url` on its report page.
    Triggered {
        /// The run.
        run_id: RunId,
        /// A page about the run, when there is one.
        #[serde(skip_serializing_if = "Option::is_none")]
        info_url: Option<String>,
    },
    /// The run ended.
    Finished {
        /// `success` or `failure`.
        result: &'static str,
    },
}

impl Response {
    /// A `triggered` line.
    pub fn triggered(id: &str, info_url: Option<String>) -> Self {
        Response::Triggered {
            run_id: RunId { id: id.to_string() },
            info_url,
        }
    }

    /// A `finished` line: `success` when `ok`, otherwise `failure`.
    pub fn finished(ok: bool) -> Self {
        Response::Finished {
            result: if ok { "success" } else { "failure" },
        }
    }

    /// The line to print, newline included.
    pub fn to_line(&self) -> String {
        // Serialising these plain types cannot fail.
        let mut s = serde_json::to_string(self).expect("response serialises");
        s.push('\n');
        s
    }
}

/// A reason made safe to write to the log: control characters (escape sequences, newlines that would forge a log line) become `?` and the text is cut at 300 characters.
pub fn printable(s: &str) -> String {
    s.chars()
        .take(300)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
