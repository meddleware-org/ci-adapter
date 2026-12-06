//! The adapter binary: the broker starts it once per trigger.
//!
//! Role: read the broker's one line from standard input, decide (classify, read `.radicle/ci.yaml`, render the Jobs) and answer with `triggered` and
//! `finished` lines on standard output; everything else goes to standard error. With `--print-jobs` it prints the Jobs it would create instead of answering
//! the broker (for review and for the tests of the manifests). Creating Jobs on a cluster, attaching the source stream and following the pods is the
//! cluster mode (feature `cluster`, built and rehearsed in W3.7 of the plan); without it a run that would start a Job finishes as a failure that says so.
//!
//! Environment: `CI_ADAPTER_CONFIG` (path of the operator's YAML), `CI_ADAPTER_CI_YAML` (path of a `.radicle/ci.yaml` to use instead of reading the commit, for
//! `--print-jobs`). Exit codes: 0 after answering the broker (a failed run is a `finished: failure` line, not an exit code); 2 for a misuse of the command line.

use ci_adapter::classify::{Approvals, Decision, Lane, Tier, classify};
use ci_adapter::config::Config;
use ci_adapter::event::Request;
use ci_adapter::job::{JobContext, job_name, render_job};
use ci_adapter::response::Response;
use ci_adapter::spec::RunSpec;
use std::io::{Read, Write};

/// The approvals source until the patch collaborative objects can be read (W3.7): no label counts, so no stranger's patch runs.
struct NoApprovals;

impl Approvals for NoApprovals {
    fn label_appliers(&self, _patch_id: &str, _label: &str) -> Vec<String> {
        Vec::new()
    }
}

/// Answer the broker with a skipped run: a `triggered` line and a `finished: failure` line, the reason on standard error (and so in the broker's log).
fn answer_skip(out: &mut impl Write, reason: &str) {
    eprintln!("ci-adapter: not run: {reason}");
    let _ = out.write_all(Response::triggered("skipped", None).to_line().as_bytes());
    let _ = out.write_all(Response::finished(false).to_line().as_bytes());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let print_jobs = match args.as_slice() {
        [] => false,
        [a] if a == "--print-jobs" => true,
        _ => {
            eprintln!(
                "usage: ci-adapter [--print-jobs]   (reads the broker's request line on standard input)"
            );
            std::process::exit(2);
        }
    };
    let mut line = String::new();
    let _ = std::io::stdin().read_to_string(&mut line);
    let mut out = std::io::stdout();
    let config_path = std::env::var("CI_ADAPTER_CONFIG").unwrap_or_default();
    let config = match std::fs::read_to_string(&config_path)
        .map_err(|e| format!("cannot read CI_ADAPTER_CONFIG: {e}"))
        .and_then(|t| Config::from_yaml(&t))
    {
        Ok(c) => c,
        Err(e) => return answer_skip(&mut out, &e),
    };
    let request = match Request::parse(line.trim()) {
        Ok(r) => r,
        Err(e) => return answer_skip(&mut out, &e.to_string()),
    };
    let (tier, lane, commit) = match classify(&request, &NoApprovals) {
        Decision::Run { tier, lane, commit } => (tier, lane, commit),
        Decision::Skip(reason) => return answer_skip(&mut out, &reason),
    };
    if lane == Lane::Release {
        return answer_skip(
            &mut out,
            "a delegate's tag belongs to the release lane, which this adapter does not run",
        );
    }
    let spec_text = match std::env::var("CI_ADAPTER_CI_YAML")
        .ok()
        .map(std::fs::read_to_string)
    {
        Some(Ok(t)) => t,
        _ => {
            return answer_skip(
                &mut out,
                "reading .radicle/ci.yaml from the commit is part of the cluster mode (W3.7)",
            );
        }
    };
    let spec = match RunSpec::parse(&spec_text, &config.allowed_images) {
        Ok(s) => s,
        Err(e) => return answer_skip(&mut out, &e),
    };
    let ctx = JobContext {
        tier,
        rid: &request.repository.id,
        commit: &commit,
        config: &config,
    };
    if print_jobs {
        for job in &spec.jobs {
            println!(
                "{}",
                serde_json::to_string_pretty(&render_job(&ctx, job)).expect("a Job serialises")
            );
        }
        return;
    }
    let first = spec
        .jobs
        .first()
        .map(|j| job_name(&commit, &j.name))
        .unwrap_or_default();
    let tier_name = if tier == Tier::Sandboxed {
        "sandboxed"
    } else {
        "trusted"
    };
    eprintln!(
        "ci-adapter: would start {} job(s) in the {tier_name} tier, first {first}: the cluster mode is not built yet",
        spec.jobs.len()
    );
    answer_skip(
        &mut out,
        "the cluster mode (creating Jobs) is built in W3.7 of the plan",
    );
}
