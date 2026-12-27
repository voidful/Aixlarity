//! A verdict, a proposed plan and a worker's claim are all untrusted.
//! Screen them before journaling, parsing findings, retrying or integrating.
//! A blocked return retains billing and model observations, not its text.
use super::*;
use crate::goals::journal::Failure;
use crate::oversight::context::{self, Guard, Reason, Source};

/// Run even without a reviewer. Otherwise an innocent claim could put an
/// instruction into the very next agent's starting files. A reviewer's
/// shortened, human-readable diff cannot stand in for this full check.
pub(super) async fn additions(hub: &Hub, from: &str, to: &str) -> io::Result<Option<Reason>> {
    let mut patch = context::AddedText::default();
    let early = hub
        .audit_git()
        .args([
            "diff-tree",
            "-r",
            "-p",
            "--no-commit-id",
            "--no-renames",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--unified=0",
            from,
            to,
            "--",
        ])
        .stream(|chunk| patch.feed(chunk))
        .await?;
    Ok(early.or_else(|| patch.finish().err()))
}

pub(super) fn failure(detail: String) -> Failure {
    Failure {
        cause: Cause::ContextBlocked,
        detail,
        next: Next::Fresh { hint: None },
        gave_up: true,
    }
}

pub(super) async fn screen(
    guard: &Guard,
    source: Source,
    task: &str,
    mut report: Report,
) -> Report {
    let result = match &mut report.end {
        End::Claimed { summary } => guard
            .text(source, task, summary, source != Source::Worker)
            .await
            .map(|clean| *summary = clean),
        // Never shorten an approval request. The user must see the entire
        // original action or no permission may be granted.
        End::Asked(ask) => context::scan_value(&serde_json::json!(ask)),
        End::Failed { detail, .. } | End::NotReady { detail } | End::RateLimited { detail, .. } => {
            context::scan(detail)
        }
        End::Interrupted | End::SessionLost => Ok(()),
    };
    if let Err(reason) = result {
        report.end = End::withheld(reason);
    }
    report
}

// User-authored prompts and notes are never run through this filter. Only
// the proposal, tool diagnostics and generated messages cross this boundary.
async fn diagnostics(guard: &Guard, task: &str, checks: &mut [CheckResult]) -> Result<(), Reason> {
    for check in checks {
        if check.passed {
            // Successful logs are retained on disk as local evidence only.
            if context::scan(&check.output).is_err() {
                check.output.clear();
            }
        } else {
            check.output = guard
                .text(Source::Check, task, &check.output, false)
                .await?;
        }
    }
    Ok(())
}

pub(super) async fn checked(guard: &Guard, task: &str, result: &mut Checked) -> Result<(), Reason> {
    let evidence = match result {
        Checked::Withheld(r) => return Err(*r),
        Checked::Unreadable(detail) => return context::scan(detail),
        Checked::OutOfScope(files, evidence) => {
            context::scan(&files.join("\n"))?;
            evidence
        }
        Checked::Conflict {
            files,
            diff,
            evidence,
        } => {
            context::scan(&files.join("\n"))?;
            context::scan(diff)?;
            evidence
        }
        Checked::Nothing(e) | Checked::Failed(e, _) | Checked::Passed { evidence: e, .. } => e,
    };
    context::scan(&evidence.files.join("\n"))?;
    context::scan(&evidence.restored.join("\n"))?;
    diagnostics(guard, task, &mut evidence.checks).await
}

pub(super) async fn merged(guard: &Guard, task: &str, result: &mut Merged) -> Result<(), Reason> {
    match result {
        Merged::Withheld(r) => Err(*r),
        Merged::Conflict { files, diff } => {
            context::scan(&files.join("\n"))?;
            context::scan(diff)
        }
        Merged::Broken { checks, diff, .. } => {
            context::scan(diff)?;
            diagnostics(guard, task, checks).await
        }
        Merged::Integrated(_, checks) => diagnostics(guard, task, checks).await,
    }
}
