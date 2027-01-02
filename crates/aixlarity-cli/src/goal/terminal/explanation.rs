//! A report for the owner. Escape terminal control codes in file names
//! and titles without modifying the machine-readable records.
use super::{dispatch_reason, goal_state, notice, ticket_state, tr};
use aixlarity_core::goals::checks::quality::Gap;
use aixlarity_core::goals::explain::{Checkpoint, Checks, Report, Ticket, Verdict};
use aixlarity_core::goals::models::ModelCheck;
use aixlarity_core::goals::spec::{DesignDecision, Reversibility, Reviewer};
use aixlarity_core::local_format;

fn line(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn proof(checks: &Checks, label: &str) -> String {
    let status = if checks.passed {
        tr("通過", "passed")
    } else if checks.failed > 0 || checks.commit.is_none() {
        tr("未通過", "did not pass")
    } else {
        tr("紀錄不足", "incomplete evidence")
    };
    let commit = checks
        .commit
        .as_deref()
        .map(|c| format!(" · {}", line(c)))
        .unwrap_or_default();
    local_format!(
        "{label} #{} {status} · 預計 {} 項，執行 {} 項，沿用 {} 項，失敗 {} 項{commit}",
        "{label} #{} {status} · {} expected, {} executed, {} cached, {} failed{commit}",
        checks.seq,
        checks.expected,
        checks.executed,
        checks.cached,
        checks.failed,
    )
}

fn actor(role: &Reviewer, check: Option<&ModelCheck>) -> String {
    let mut value = line(&role.executor);
    if role.model.is_some() || check.is_some() {
        let model = role
            .model
            .as_deref()
            .unwrap_or(tr("工具預設值", "tool default"));
        value += &local_format!(" · 要求使用 {}", " · requested {}", line(model));
    }
    if let Some(metadata) = check {
        let reported = &metadata.observed.reported;
        let seen = if reported.is_empty() {
            tr("未回報", "not reported").to_owned()
        } else {
            line(&reported.join(" → "))
        };
        value += &local_format!(" · 回報的模型 · {seen}", " · reported model · {seen}");
        if metadata.mismatch {
            value += tr("（不符或無法核對）", " (unexpected or invalid)");
        }
    }
    value
}

fn describe_decision(decision: &DesignDecision, mut add: impl FnMut(String)) {
    let reversal = match decision.reversibility {
        Reversibility::Reversible => tr("可復原", "reversible"),
        Reversibility::HardToReverse => tr("復原成本較高", "hard to reverse"),
        Reversibility::Irreversible => tr("無法復原", "irreversible"),
        Reversibility::Unknown => tr("能否復原待確認", "reversibility uncertain"),
    };
    for (label, text) in [
        (
            tr("規劃決策", "Planning decision"),
            decision.choice.as_str(),
        ),
        (
            tr("考慮過的做法", "Alternative considered"),
            &decision.alternative,
        ),
        (tr("選擇理由", "Why this choice"), &decision.reason),
        (tr("影響範圍", "Who or what it affects"), &decision.impact),
        (tr("能否復原", "Reversibility"), reversal),
    ] {
        add(format!("{label} · {}", line(text)));
    }
}

fn describe(ticket: &Ticket, lines: &mut Vec<String>) {
    let mut add = |text: String| lines.push(format!("  {text}"));
    if let Some(decision) = &ticket.decision {
        describe_decision(decision, &mut add);
    }
    if let Some(author) = &ticket.author {
        add(local_format!(
            "上次啟動 #{} · {} · 第 {} 次嘗試，第 {} 輪",
            "Last start #{} · {} · attempt {}, turn {}",
            author.seq,
            actor(&author.by, author.model_check.as_ref()),
            author.attempt,
            author.turn
        ));
    }
    if ticket
        .author
        .as_ref()
        .is_none_or(|author| author.by != ticket.assigned)
    {
        add(local_format!(
            "目前指派給 {}",
            "Assigned to {}",
            line(&ticket.assigned.to_string())
        ));
    }
    for (label, names) in [
        (tr("須先整合", "Requires integration"), &ticket.depends_on),
        (
            tr("可依約定先開始", "May start on a promise"),
            &ticket.relies_on,
        ),
        (
            tr("開始時尚未整合", "Missing from starting revision"),
            &ticket.began_without,
        ),
    ] {
        if !names.is_empty() {
            add(format!("{label} · {}", names.join(", ")));
        }
    }
    if let Some(source) = &ticket.follow_up_of {
        add(local_format!(
            "修正任務 · 原任務 {source}",
            "Follow-up to {source}"
        ));
    }
    if let Some(seq) = ticket.claim {
        add(local_format!(
            "代理回報完成 #{seq}",
            "Agent reported completion #{seq}"
        ));
    }
    if let Some(alone) = &ticket.alone {
        add(proof(alone, tr("單獨檢查", "Isolated checks")));
    }
    if let Some(review) = &ticket.review {
        let status = match review.verdict {
            Verdict::Approved => tr("互審通過", "approved"),
            Verdict::Flagged => tr("提出疑慮", "flagged"),
            Verdict::Rejected => tr("要求修改", "requested changes"),
            Verdict::Interrupted => tr("審查中斷", "interrupted"),
            Verdict::Incomplete => tr("審查未完成", "incomplete"),
            Verdict::Withheld => tr("已攔下交接內容", "handoff blocked"),
            Verdict::Running => tr("互審中", "in review"),
        };
        let record = review.decided.unwrap_or(review.started);
        add(local_format!(
            "互審 #{record} · {} · {status}",
            "Peer review #{record} · {} · {status}",
            actor(&review.by, review.model_check.as_ref())
        ));
        if let Some(seq) = review.confirmed {
            add(local_format!(
                "使用者確認 #{seq}",
                "Confirmed by owner #{seq}"
            ));
        }
    } else if let Some(peer) = &ticket.reviewer {
        add(local_format!(
            "預定由 {} 審查",
            "Planned reviewer · {}",
            line(&peer.to_string())
        ));
    } else {
        add(tr("未設定互審", "No peer review configured").into());
    }
    if let Some(merged) = &ticket.merged {
        add(proof(merged, tr("整合檢查", "Integration checks")));
    }
    if let Some(order) = ticket.order {
        add(local_format!(
            "第 {order} 項整合",
            "Integration order · {order}"
        ));
        if !ticket.proven {
            add(tr(
                "整合紀錄存在，驗證資料不足。",
                "Integrated with incomplete evidence.",
            )
            .into());
        }
    }
    if let Some(gap) = ticket.check_gap {
        add(match gap {
            Gap::Constant => tr("有一項檢查永遠會成功。", "A check always succeeds."),
            Gap::OutputOnly => tr(
                "有一項檢查只顯示文字，未核對成果。",
                "A check only prints text.",
            ),
            Gap::MaskedFailure => tr("有一項檢查會忽略失敗。", "A check ignores failures."),
        }
        .into());
    }
    for changed in &ticket.changed_again {
        add(local_format!(
            "檢查後又有變更 · {} · 最後由 {} 修改（第 {} 項整合）",
            "Edited after this check · {} · last changed by {} (integration {})",
            line(&changed.file),
            line(&changed.ticket),
            changed.order
        ));
    }
    if !ticket.files.is_empty() {
        let label = if ticket.order.is_some() {
            tr("已整合的變更", "Integrated changes")
        } else {
            tr("送檢的變更", "Proposed changes")
        };
        add(format!(
            "{label} · {}",
            ticket
                .files
                .iter()
                .map(|s| line(s))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if ticket.ignored + ticket.restored > 0 {
        add(local_format!(
            "已還原 {} 個檔案，已略過 {} 個",
            "{} files restored, {} ignored",
            ticket.restored,
            ticket.ignored
        ));
    }
    let h = &ticket.history;
    if let Some(problem) = &ticket.last_failure {
        if Some(problem.seq) != ticket.failure_seq {
            let checkpoint = match problem.checkpoint {
                Checkpoint::Agent => tr("代理執行", "Agent"),
                Checkpoint::Isolation => tr("單獨檢查", "Isolated checks"),
                Checkpoint::Review => tr("模型互審", "Peer review"),
                Checkpoint::Integration => tr("整合檢查", "Integration checks"),
            };
            add(local_format!(
                "先前遇到的問題 · {checkpoint} #{} · {}",
                "Earlier issue · {checkpoint} #{} · {}",
                problem.seq,
                notice(problem.cause.describe())
            ));
        }
    }
    if h.failures + h.interrupted + h.reassigned > 0 {
        add(local_format!(
            "歷次紀錄 · 失敗 {} 次，中斷 {} 次，改派 {} 次，攔下交接 {} 次",
            "Failures {} · Interruptions {} · Reassignments {} · Blocked handoffs {}",
            h.failures,
            h.interrupted,
            h.reassigned,
            h.withheld
        ));
    }
    if let Some(cause) = ticket.cause {
        add(local_format!(
            "等你處理 · {}",
            "Needs attention · {}",
            notice(cause.describe())
        ));
    }
    if let Some(dispatch) = &ticket.dispatch {
        let reason = dispatch_reason(dispatch.reason);
        let other = dispatch
            .other
            .as_deref()
            .map(|id| format!(" · {id}"))
            .unwrap_or_default();
        add(local_format!(
            "派工預覽 · {reason}{other}",
            "Dispatch preview · {reason}{other}"
        ));
    }
    if ticket.manual > 0 {
        add(local_format!(
            "另有 {} 項需人工檢視",
            "{} manual checks listed separately",
            ticket.manual
        ));
    }
}

pub(in crate::goal) fn explain(report: &Report) -> String {
    let totals = &report.totals;
    let state = goal_state(report.state);
    let title = line(&report.title);
    let mut lines = vec![
        local_format!(
            "協作說明 · {title} · {state} · 紀錄 #{}",
            "Team report · {title} · {state} · record #{}",
            report.sequence
        ),
        local_format!(
            "已整合 {} / {} 項任務 · 互審通過 {} 項 · 使用者確認 {} 項",
            "{} / {} tickets integrated · {} approved by peers · {} confirmed by owner",
            totals.integrated,
            totals.tickets,
            totals.approved,
            totals.confirmed
        ),
        local_format!(
            "執行 {} 項檢查 · 沿用 {} 項 · 整合後缺少驗證資料 {} 項 · 人工檢視項目 {} 項",
            "Checks executed {} · Cached {} · Integrations missing evidence {} · Manual items {}",
            totals.executed,
            totals.cached,
            totals.missing,
            totals.manual
        ),
        format!(
            "{} · {}",
            if report.accepted {
                tr("已套用到專案", "Applied to project")
            } else {
                tr("尚未套用到專案", "Not applied to project")
            },
            line(&report.result_revision)
        ),
    ];
    for proposed in &report.plan_decisions {
        if report.tickets.iter().any(|ticket| {
            ticket.id == proposed.ticket && ticket.decision.as_ref() == Some(&proposed.decision)
        }) {
            continue;
        }
        lines.push(local_format!(
            "\n待確認的計畫 · {} · {}",
            "\nProposed plan · {} · {}",
            line(&proposed.ticket),
            line(&proposed.title)
        ));
        describe_decision(&proposed.decision, |text| lines.push(format!("  {text}")));
    }
    for ticket in &report.tickets {
        lines.push(format!(
            "\n{} · {} · {}",
            line(&ticket.id),
            line(&ticket.title),
            ticket_state(ticket.state)
        ));
        describe(ticket, &mut lines);
    }
    lines.push(String::from(if report.complete {
        tr(
            "\n已核對整合與檢查紀錄。請另行確認人工檢視項目。",
            "\nIntegration and check records verified. Review any manual items separately.",
        )
    } else {
        tr(
            "\n仍有任務尚未整合或缺少驗證資料。",
            "\nSome tickets are unfinished or lack evidence.",
        )
    }));
    lines.push(format!("aixlarity goal status {}\n", line(&report.goal)));
    lines.join("\n")
}
