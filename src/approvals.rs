//! Who applied a label to a patch, read from the patch's collaborative object with `rad cob log`.
//!
//! Role: the broker's message lists a patch's labels but not who put them there, and a stranger can label their own patch. The adapter therefore reads the
//! patch's operation log from the node's Radicle storage and decides, for one label, who applied it. Format (verified against `rad` 1.10.3, 2026-12-10): `rad cob
//! log` prints one block per operation, newest first: `commit <id>`, `parent <id>` lines, `author <key>` (a bare ed25519 key, `z6Mk...`; a DID is `did:key:` plus it),
//! then the operation(s) as indented JSON. A label operation is `{"type":"label","labels":[...]}` and **replaces the whole label set**, so a label belongs to the
//! author of the operation that first added it, and a later operation that leaves it out removes it (a re-add by someone else makes them the applier).
//!
//! Fail closed: a log with a merge (an operation with more than one parent, so no single order), an unreadable block or any failure of `rad` gives no approval.
//! The caller also requires the label to be on the patch in the broker's message (its current state) before it asks here.
//!
//! Main exports: [`appliers_from_log`], [`RadApprovals`].

use crate::classify::Approvals;
use crate::proc::run_limited;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// The most of `rad cob log` that is read (a patch with a very long history is refused, not buffered).
const MAX_LOG_BYTES: usize = 4 * 1024 * 1024;
/// How long `rad` may take before it is killed.
const RAD_TIMEOUT: Duration = Duration::from_secs(20);

/// One operation of the log: who made it and the label set it wrote, when it is a label operation.
struct Op {
    /// The author key as printed by `rad` (without `did:key:`).
    author: String,
    /// The label set this operation wrote (`None` for operations that are not about labels).
    labels: Option<Vec<String>>,
    /// How many parents the operation lists (more than one means the history merged).
    parents: usize,
}

/// Split the text of `rad cob log` into operations, newest first as printed. `None` when a block cannot be read.
fn parse(log: &str) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    let mut cur: Option<(String, usize, String)> = None;
    // Close the block being read: its body is a stream of JSON actions.
    let finish = |cur: &mut Option<(String, usize, String)>, ops: &mut Vec<Op>| -> Option<()> {
        if let Some((author, parents, body)) = cur.take() {
            let mut labels = None;
            for action in serde_json::Deserializer::from_str(&body).into_iter::<serde_json::Value>()
            {
                let action = action.ok()?;
                if action.get("type").and_then(|t| t.as_str()) == Some("label") {
                    let set = action.get("labels")?.as_array()?;
                    labels = Some(
                        set.iter()
                            .map(|l| l.as_str().map(str::to_string))
                            .collect::<Option<Vec<_>>>()?,
                    );
                }
            }
            ops.push(Op {
                author,
                labels,
                parents,
            });
        }
        Some(())
    };
    for line in log.lines() {
        if line.starts_with("commit ") {
            finish(&mut cur, &mut ops)?;
            cur = Some((String::new(), 0, String::new()));
        } else if let Some((author, parents, body)) = cur.as_mut() {
            if let Some(a) = line.strip_prefix("author ") {
                *author = a.trim().to_string();
            } else if line.starts_with("parent ") {
                *parents += 1;
            } else if let Some(text) = line.strip_prefix("    ") {
                body.push_str(text);
                body.push('\n');
            }
        }
    }
    finish(&mut cur, &mut ops)?;
    Some(ops)
}

/// The DIDs that applied `label` and still have it on the patch, from the text of `rad cob log` (empty when the log is unreadable or merged).
pub fn appliers_from_log(log: &str, label: &str) -> Vec<String> {
    let Some(mut ops) = parse(log) else {
        return Vec::new();
    };
    // More than one parent anywhere: the operations have no single order, and "who applied it last" has no answer. No approval.
    if ops.iter().any(|o| o.parents > 1) || ops.iter().any(|o| o.author.is_empty()) {
        return Vec::new();
    }
    // The log prints newest first; the walk goes oldest first.
    ops.reverse();
    // label -> the author of the operation that added it, for the labels present now.
    let mut applied: BTreeMap<String, String> = BTreeMap::new();
    for op in &ops {
        let Some(set) = &op.labels else { continue };
        applied.retain(|l, _| set.contains(l));
        for l in set {
            applied
                .entry(l.clone())
                .or_insert_with(|| op.author.clone());
        }
    }
    applied
        .get(label)
        .map(|key| vec![format!("did:key:{key}")])
        .unwrap_or_default()
}

/// The approvals source that asks the node: `rad cob log` for one patch of one repository.
pub struct RadApprovals {
    /// The `rad` program.
    pub rad: PathBuf,
    /// The Radicle home (`RAD_HOME`) of the node.
    pub home: PathBuf,
    /// The repository id (`rad:...`), already checked to be `rad:` and letters and digits.
    pub rid: String,
}

/// Is `s` a repository id (`rad:` then letters and digits) or a patch id (hexadecimal)? Only these ever reach a command line.
fn plain(s: &str, hex: bool) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| {
            if hex {
                b.is_ascii_hexdigit()
            } else {
                b.is_ascii_alphanumeric()
            }
        })
}

impl Approvals for RadApprovals {
    /// Ask `rad` for the patch's operation log and read the label's applier from it; any failure is "nobody".
    fn label_appliers(&self, patch_id: &str, label: &str) -> Vec<String> {
        let rid_ok = self
            .rid
            .strip_prefix("rad:")
            .is_some_and(|r| plain(r, false));
        if !rid_ok || !plain(patch_id, true) || patch_id.len() < 40 {
            return Vec::new();
        }
        let mut cmd = Command::new(&self.rad);
        // An empty environment but the Radicle home and a PATH (for the helper programs `rad` starts).
        cmd.env_clear()
            .env("RAD_HOME", &self.home)
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .args([
                "cob",
                "log",
                "--repo",
                &self.rid,
                "--type",
                "xyz.radicle.patch",
                "--object",
                patch_id,
            ]);
        match run_limited(&mut cmd, MAX_LOG_BYTES, RAD_TIMEOUT) {
            Ok(out) if out.status.success() => {
                appliers_from_log(&String::from_utf8_lossy(&out.stdout), label)
            }
            _ => Vec::new(),
        }
    }
}
