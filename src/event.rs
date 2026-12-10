//! The broker's request: what happened in the repository and who asked for a run.
//!
//! Role: the Radicle CI broker writes one JSON line per trigger to the adapter's standard input (`radicle-ci-broker` 0.32.1, `msg::Request`). The wire
//! names come from the broker's adapter guide (<https://radicle-ci-broker.liw.fi/adapter-impl.html>); several patch and push fields are marked unfinished
//! there, so every field this crate does not need is optional and unknown fields are ignored: a field the broker adds later must not stop a run. The raw
//! line is never logged (it holds names and ids). `tests/fixtures/broker-push.json` and `broker-patch.json` are lines produced by the real `radicle-ci-broker` 0.32.1
//! (`cibtool trigger --message` and a queued patch event, 2026-12-10); the shapes the tests build inline in `tests/common/mod.rs` follow them.
//!
//! Main exports: [`Request`], [`EventType`], [`Author`], [`Repository`], [`Patch`], [`Revision`], [`Request::parse`].

use serde::Deserialize;

/// What kind of change the broker reports.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventType {
    /// A branch was pushed.
    Push,
    /// A patch (Radicle's pull request) was created or updated.
    Patch,
    /// A tag was pushed (`branch` then holds the tag name).
    Tag,
    /// Anything the broker may add later: never run.
    #[serde(other)]
    Other,
}

/// Who did it: a decentralised identifier, unique per person or bot, and an optional alias for display only.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Author {
    /// The DID (`did:key:z6Mk…`), the only thing compared.
    pub id: String,
    /// The alias the author chose; never trusted for anything.
    #[serde(default)]
    pub alias: Option<String>,
}

/// The value of `private` when the request omits it: private, so the request is skipped.
fn assume_private() -> bool {
    true
}

/// The repository the change is in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Repository {
    /// The repository id (`rad:z…`).
    pub id: String,
    /// Its short name.
    #[serde(default)]
    pub name: String,
    /// Its default branch.
    #[serde(default)]
    pub default_branch: String,
    /// True for a private repository (never run: Radicle's transport for those is not safe, D158).
    /// A request that does not say is treated as private: the safe answer when the field is missing is to run nothing (audit F1).
    #[serde(default = "assume_private")]
    pub private: bool,
    /// The repository's delegates: the people whose changes may run without approval.
    #[serde(default)]
    pub delegates: Vec<String>,
}

/// One revision of a patch: the commit it proposes and who proposed it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Revision {
    /// The revision id.
    #[serde(default)]
    pub id: String,
    /// The commit (full object id) of the revision's head.
    pub oid: String,
    /// The revision's author.
    #[serde(default)]
    pub author: Option<Author>,
}

/// A patch as the broker describes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Patch {
    /// The patch id.
    #[serde(default)]
    pub id: String,
    /// Who opened the patch.
    pub author: Author,
    /// The labels on the patch (a delegate approves a run with `ci-approved:<commit>`, see [`crate::classify`]).
    #[serde(default)]
    pub labels: Vec<String>,
    /// The commit the patch's newest revision proposes, when the broker says so.
    #[serde(default)]
    pub after: Option<String>,
    /// Every revision, oldest first.
    #[serde(default)]
    pub revisions: Vec<Revision>,
}

/// The broker's trigger request, the common fields flattened together with the push or patch ones.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Request {
    /// Always `trigger` today; anything else is refused.
    pub request: String,
    /// What happened.
    pub event_type: EventType,
    /// Where.
    pub repository: Repository,
    /// Push and tag events: who pushed.
    #[serde(default)]
    pub pusher: Option<Author>,
    /// Push and tag events: the commit now at the branch or tag.
    #[serde(default)]
    pub after: Option<String>,
    /// Push events: the branch name; tag events: the tag name.
    #[serde(default)]
    pub branch: Option<String>,
    /// Patch events: `created` or `updated`.
    #[serde(default)]
    pub action: Option<String>,
    /// Patch events: the patch.
    #[serde(default)]
    pub patch: Option<Patch>,
}

/// Why a request could not be read.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EventError {
    /// The line is not JSON of the expected shape (the message says which kind of fault and where, never what the line held).
    #[error("the broker's line is not a trigger request ({0})")]
    Malformed(String),
    /// The `request` field is not `trigger`.
    #[error("the broker's request is not of the kind `trigger`")]
    UnsupportedKind,
}

impl Request {
    /// Read one line of the broker's JSON.
    ///
    /// # Errors
    /// [`EventError::Malformed`] when the line is not a request, [`EventError::UnsupportedKind`] when it is a request of another kind.
    pub fn parse(line: &str) -> Result<Self, EventError> {
        // serde's own message quotes the offending value ("invalid type: string \"...\""), so only its category and position are kept.
        let req: Request = serde_json::from_str(line).map_err(|e| {
            let kind = match e.classify() {
                serde_json::error::Category::Syntax => "not valid JSON",
                serde_json::error::Category::Eof => "cut short",
                serde_json::error::Category::Data => "a field has the wrong shape",
                serde_json::error::Category::Io => "unreadable",
            };
            EventError::Malformed(format!("{kind}, line {} column {}", e.line(), e.column()))
        })?;
        if req.request != "trigger" {
            return Err(EventError::UnsupportedKind);
        }
        Ok(req)
    }

    /// The person who caused the event, if the broker named one.
    pub fn author(&self) -> Option<&Author> {
        match self.event_type {
            EventType::Patch => self.patch.as_ref().map(|p| &p.author),
            _ => self.pusher.as_ref(),
        }
    }

    /// The commit CI should run against: a push or tag's `after`, a patch's newest revision.
    pub fn commit(&self) -> Option<&str> {
        match self.event_type {
            EventType::Patch => self.patch.as_ref().and_then(|p| {
                p.revisions
                    .last()
                    .map(|r| r.oid.as_str())
                    .or(p.after.as_deref())
            }),
            _ => self.after.as_deref(),
        }
    }

    /// The author of the patch's newest revision, when the broker lists revisions and names one (the revision is the commit that runs, and may be someone else's than the patch's).
    pub fn revision_author(&self) -> Option<&Author> {
        self.patch
            .as_ref()
            .and_then(|p| p.revisions.last())
            .and_then(|r| r.author.as_ref())
    }

    /// Whether the change comes from a delegate. For a patch both the patch's author **and** the newest revision's author must be delegates: a stranger's
    /// revision on a delegate's patch, or a delegate's revision on a stranger's patch (which may carry the stranger's commits), is not trusted without approval.
    /// A revision the broker lists without an author is not trusted either (fail closed).
    pub fn author_is_delegate(&self) -> bool {
        let is = |a: &Author| self.repository.delegates.iter().any(|d| d == &a.id);
        match self.event_type {
            EventType::Patch => {
                let newest = self.patch.as_ref().and_then(|p| p.revisions.last());
                self.author().is_some_and(is)
                    && newest.is_none_or(|r| r.author.as_ref().is_some_and(is))
            }
            _ => self.author().is_some_and(is),
        }
    }
}
