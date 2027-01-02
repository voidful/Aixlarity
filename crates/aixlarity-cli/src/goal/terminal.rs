//! Render only the terminal view. JSON and JSON Lines use the original data,
//! including the exact approval command, model response and user input.
use super::{bullets, LONGEST_LIST};
use crate::messages::notice;
use aixlarity_core::goals::activity::Slot;
use aixlarity_core::goals::board::About;
use aixlarity_core::goals::recap::{Recap, Unread};
use aixlarity_core::goals::scheduler::Reason;
use aixlarity_core::goals::view::{
    describe_check, Corrections, FindingView, GoalView, Need, NeedKind, State, TicketView,
    WaitReport, WaitTrace,
};
use aixlarity_core::local_format;
use aixlarity_core::locale::{chinese, text as tr};
use colored::Colorize;

mod explanation;
pub(super) use explanation::explain;

fn elapsed(ms: u64) -> String {
    let seconds = ms / 1000;
    let minutes = seconds / 60;
    if minutes >= 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        local_format!("{h} 小時 {m} 分鐘", "{h} h {m} min")
    } else if minutes > 0 {
        local_format!("{minutes} 分鐘", "{minutes} min")
    } else {
        local_format!("{seconds} 秒", "{seconds} s")
    }
}

pub(super) fn quiet(row: &crate::overview::Summary) -> String {
    let id = &row.id;
    let title: String = row.title.chars().filter(|c| !c.is_control()).collect();
    let summary = row.quiet.unwrap_or_default();
    let (working, reviewing) = (summary.working, summary.reviewing);
    let gap = elapsed(summary.longest_ms);
    let detail = local_format!(
        "超過 3 分鐘沒新動態 · 執行中 {working} 項 · 互審中 {reviewing} 項 · 最久 {gap}",
        "No update for over 3 min · Working {working} · Reviewing {reviewing} · Longest gap {gap}"
    );
    format!("{id}  {title}\\n  {detail}\\n  aixlarity goal status {id} --activity")
}

pub(super) fn activity(slots: &[Slot<'_>], now: u64) -> String {
    if slots.is_empty() {
        return tr(
            "目前沒有執行中或互審中的任務。",
            "No tickets are running or under review.",
        )
        .into();
    }
    let mut lines = Vec::new();
    for slot in slots {
        let title: String = slot.title.chars().filter(|c| !c.is_control()).collect();
        let role = if slot.reviewing {
            tr("互審中", "Reviewing")
        } else {
            tr("執行中", "Working")
        };
        let gap = elapsed(slot.gap_ms);
        let update = if slot.last_update_at.is_some() {
            local_format!("{gap}前更新", "Updated {gap} ago")
        } else {
            local_format!(
                "已開始 {gap}，尚無新動態",
                "Started {gap} ago, no updates yet"
            )
        };
        let mut parts = vec![
            format!("{}  {title}", slot.ticket),
            format!("{} {role}", slot.executor),
            update,
        ];
        if let Some(deadline) = slot.deadline {
            parts.push(if deadline > now {
                let left = elapsed(deadline - now);
                local_format!("本回合剩餘 {left}", "{left} until turn limit")
            } else {
                tr("已達本回合時限", "Turn limit reached").to_owned()
            });
        }
        lines.push(parts.join(" · "));
    }
    if slots.iter().any(|slot| slot.quiet) {
        lines.push(
            tr(
                "超過 3 分鐘沒新動態，編譯或互審可能還在進行。",
                "Over 3 minutes without an update. A build or review may still be running.",
            )
            .into(),
        );
    }
    lines.join("\\n")
}

pub(super) fn attention(row: &crate::overview::Summary, now: u64) -> String {
    let mut labels = Vec::new();
    if row.state == State::Interrupted {
        labels.push(tr("執行中斷", "Run interrupted"));
    }
    if row.corrections.is_some() {
        labels.push(tr("成果需要修正", "Changes requested"));
    }
    if row.checks_unavailable {
        labels.push(tr("無法讀取指示核對紀錄", "Instruction checks unavailable"));
    }
    for group in &row.needs {
        let label = match group.kind {
            NeedKind::Approve => tr("等你核准", "Permission needed"),
            NeedKind::Look if group.context_blocked => tr("已攔下交接內容", "Handoff blocked"),
            NeedKind::Look if group.review_pending => {
                tr("互審需要你確認", "Review needs your attention")
            }
            NeedKind::Look => tr("查看失敗原因", "Check a failure"),
            NeedKind::Budget => tr("確認預算", "Check the budget"),
            NeedKind::Quotas => tr("調整各家額度", "Adjust allocation"),
            NeedKind::NoPlan => tr("規劃已中止", "Planning stopped"),
            NeedKind::Held => tr("有任務暫緩", "Work on hold"),
            NeedKind::Paused => tr("確認暫停原因", "Check the pause"),
            NeedKind::Accept | NeedKind::Suggestion => continue,
        };
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    if labels.is_empty() {
        labels.push(tr("等你處理", "Needs you"));
    }
    let mut parts = vec![labels.join(" · ")];
    let n = row.impact();
    if n == 1 {
        parts.push(tr("影響後續 1 項任務", "Holds up 1 ticket").into());
    } else if n > 1 {
        parts.push(local_format!("影響後續 {n} 項任務", "Holds up {n} tickets"));
    }
    if let Some(since) = row.oldest_since().filter(|at| *at <= now) {
        let wait = elapsed(now - since);
        parts.push(local_format!("最久已等候 {wait}", "Longest wait {wait}"));
    }
    if let Some(group) = row.corrections {
        parts.push(progress(group));
    }
    let mut text = format!(
        "{}  {}\n  {}\n  aixlarity goal status {}",
        row.id.bold(),
        row.title,
        parts.join(" · "),
        row.id
    );
    if row.corrections.is_some() || row.checks_unavailable {
        text.push_str(&format!(
            "\n  aixlarity goal deliveries --issues --goal {}",
            row.id
        ));
    }
    text
}

fn unread_counts(counts: Unread) -> String {
    let Unread {
        updated,
        problems,
        recovered,
        withheld,
        reviews,
        integrated,
    } = counts;
    let mut items = vec![local_format!(
        "{updated} 項任務有動態",
        "Updated tickets {updated}"
    )];
    if problems > 0 {
        items.push(local_format!(
            "曾失敗或中斷 {problems} 項",
            "Had setbacks {problems}"
        ));
    }
    if recovered > 0 {
        items.push(local_format!(
            "其中 {recovered} 項後來已整合",
            "Later integrated {recovered}"
        ));
    }
    if withheld > 0 {
        items.push(local_format!(
            "交接曾遭攔截 {withheld} 項",
            "Tickets with blocked handoffs {withheld}"
        ));
    }
    if reviews > 0 {
        items.push(local_format!(
            "有互審紀錄 {reviews} 項",
            "Peer reviews {reviews}"
        ));
    }
    if integrated > 0 {
        items.push(local_format!(
            "已整合 {integrated} 項",
            "Integrated {integrated}"
        ));
    }
    items.join(" · ")
}

pub(super) fn unread(row: &crate::overview::Summary) -> String {
    let id = &row.id;
    let title: String = row.title.chars().filter(|c| !c.is_control()).collect();
    let state = goal_state(row.state);
    let progress = row
        .unread
        .map(unread_counts)
        .unwrap_or_else(|| tr("無法讀取進度回顧。", "Could not load the recap.").into());
    format!("{id}  {title} · {state}\n  {progress}\n  aixlarity goal recap --goal {id}")
}

pub(super) fn recap(goal: &str, recap: &Recap) -> String {
    if recap.through <= recap.after {
        return tr("目前沒有新動態。", "You’re up to date.").into();
    }
    let start = recap.after + 1;
    let end = recap.through;
    let mut lines = vec![local_format!(
        "進度回顧 · 第 {start} 至 {end} 筆紀錄",
        "Catch up · records {start}–{end}"
    )];
    if recap.tickets.is_empty() {
        lines.push(
            tr(
                "這段期間沒有新的任務動態。",
                "No new ticket activity in this period.",
            )
            .into(),
        );
    } else {
        lines.push(unread_counts(Unread::from_tickets(&recap.tickets)));
    }
    for ticket in &recap.tickets {
        let mut items = Vec::new();
        // Review failures and interruptions are subsets. Name the reason
        // without presenting a second failed attempt for the same event.
        let withheld = ticket.withheld - ticket.review_withheld;
        let failures = ticket.failures - ticket.rejected - ticket.incomplete - withheld;
        let incomplete = ticket.incomplete - ticket.review_withheld;
        let interrupted = ticket.interrupted - ticket.review_interrupted;
        for (n, tw, en) in [
            (ticket.reassigned, "自動改派", "Reassigned"),
            (ticket.started, "執行回合", "Work started"),
            (ticket.asked, "請求授權", "Permission requested"),
            (ticket.claimed, "送驗", "Submitted for checks"),
            (failures, "失敗", "Failed attempts"),
            (withheld, "交接遭攔截", "Handoffs blocked"),
            (interrupted, "中斷", "Interrupted"),
            (ticket.checked, "通過檢查", "Checks passed"),
            (ticket.review_started, "開始互審", "Peer review started"),
            (ticket.review_interrupted, "互審中斷", "Review interrupted"),
            (ticket.rejected, "退回修改", "Changes requested"),
            (incomplete, "互審未完成", "Incomplete reviews"),
            (
                ticket.review_withheld,
                "互審交接遭攔截",
                "Review handoffs blocked",
            ),
            (ticket.flagged, "等你確認", "Held for inspection"),
            (ticket.confirmed, "你已確認", "Confirmed by you"),
            (ticket.approved, "通過互審", "Review passed"),
        ] {
            if n > 0 {
                items.push(format!("{} ×{n}", tr(tw, en)));
            }
        }
        if ticket.integrated {
            items.push(tr("已整合", "Integrated").into());
        }
        lines.push(format!("  {}  {}", ticket.id, items.join(" · ")));
    }
    lines.push(
        tr(
            "將這批動態標示為已讀，不會核准任何請求。",
            "Mark this recap as read without approving any requests.",
        )
        .into(),
    );
    lines.push(format!(
        "  aixlarity goal recap --goal {goal} --through {end} --mark-read"
    ));
    lines.join("\n")
}

fn progress(group: Corrections) -> String {
    let Corrections {
        ready,
        no_ticket,
        held,
        pending,
    } = group;
    local_format!(
        "待核對 {ready}、未開修正任務 {no_ticket}、暫緩中 {held}、尚未整合 {pending}",
        "Ready to verify {ready}, no follow-up {no_ticket}, on hold {held}, pending integration {pending}"
    )
}

pub(super) fn corrections(
    id: &str,
    groups: &std::collections::BTreeMap<u64, Corrections>,
) -> String {
    if groups.is_empty() {
        return tr(
            "目前沒有需要修正的紀錄。\n",
            "No outstanding corrections.\n",
        )
        .into();
    }
    // An integrated fix can be verified immediately. Within a group keep
    // instructions in the order they were given, as on the team page.
    let mut rows: Vec<_> = groups.iter().collect();
    rows.sort_by_key(|(_, n)| n.ready == 0);
    let mut text = String::new();
    for (note, group) in rows {
        text.push_str(&format!(
            "#{note}  {}\n  aixlarity goal deliveries --goal {id} --note {note}\n",
            progress(*group)
        ));
    }
    text
}

/// `3/12 integrated, 1 passed alone, 2 reported done, 4 working, ...`
pub(super) fn numbers(view: &GoalView) -> String {
    let counts = &view.counts;
    let mut parts = vec![match counts.total {
        0 => tr("還沒有任務", "no tickets yet").to_string(),
        total => local_format!(
            "已整合 {}/{total} 項任務",
            "{}/{total} integrated",
            counts.integrated
        ),
    }];
    if counts.late > 0 {
        parts.push(local_format!(
            "開始後新增 {} 項",
            "{} added since the start",
            counts.late
        ));
    }
    for (count, text) in [
        (counts.verified, tr("單獨檢查通過", "passed alone")),
        (counts.claimed, tr("代理回報完成", "reported done")),
        (counts.working, tr("執行中", "working")),
        (counts.waiting, tr("排隊中", "queued")),
        (counts.held, tr("暫緩", "on hold")),
        (counts.blocked, tr("等你處理", "waiting for you")),
    ] {
        if count > 0 {
            parts.push(local_format!("{count} 項{text}", "{count} {text}"));
        }
    }
    let about = if view.estimated {
        tr("約 ", "about ")
    } else {
        tr(" ", "")
    };
    let limit = view.budget_usd.map_or(String::new(), |budget| {
        local_format!("／預算 US${budget:.2}", " of ${budget:.2}")
    });
    parts.push(local_format!(
        "已用{about}US${:.2}{limit}",
        "{about}${:.2}{limit}",
        view.spent_usd
    ));
    parts.join(tr("，", ", "))
}

fn goal_state(state: State) -> &'static str {
    match state {
        State::Draft => tr("尚未開始", "not started"),
        State::Planning => tr("規劃中", "being planned"),
        State::Running => tr("執行中", "running"),
        State::Finishing => tr("收尾中", "finishing what is started"),
        State::Stopping => tr("停止中", "stopping"),
        State::NeedsYou => tr("等你處理", "waiting for you"),
        State::Interrupted => tr("執行中斷", "not running"),
        State::Paused => tr("已暫停", "paused"),
        State::Stopped => tr("已停止", "stopped"),
        State::Finished => tr("已完成", "finished"),
        State::Accepted => tr("已套用到專案", "finished"),
    }
}

pub(super) fn describe(view: &GoalView) -> String {
    let state = goal_state(view.state);
    let mut text = local_format!(
        "{}（{}）{state}\n  {}\n",
        "{} ({}), {state}\n  {}\n",
        view.title.bold(),
        view.id,
        numbers(view)
    );
    for q in &view.quotas {
        let mut usage = q.window.map_or_else(
            || tr("無法取得方案用量", "plan usage unknown").to_owned(),
            |w| {
                local_format!(
                    "本期剩餘用量 {:.0}%",
                    "{:.0}% left in usage window",
                    w.percent_left
                )
            },
        );
        if q.resting_until.is_some() {
            usage = tr("用量暫時受限", "rate limited").into();
        }
        text += &local_format!(
            "  {}  執行中 {}/{}  已用 US${:.2}  已預留 US${:.2}  剩餘 US${:.2}  {usage}\n",
            "  {}  {}/{} active  ${:.2} used  ${:.2} reserved  ${:.2} left  {usage}\n",
            q.executor,
            q.active,
            q.capacity,
            q.spent_usd,
            q.reserved_usd,
            q.remaining_usd
        );
    }
    if view.weak_checks {
        text += &local_format!(
            "  部分檢查無法驗證成果。套用前請先查看紀錄，執行 aixlarity goal explain {} --require-checks\n",
            "  Some checks cannot verify the result. Before applying, run aixlarity goal explain {} --require-checks\n",
            view.id
        );
    }
    let says_why = view.running || view.state == State::Draft;
    if let Some(bottleneck) = view.bottleneck.as_ref().filter(|_| says_why) {
        text += &format!("  {}\n", notice(bottleneck));
    }
    for need in &view.needs {
        text += &describe_need(need, &view.id);
    }
    for said in &view.guidance {
        let unread = match said.unread {
            0 => String::new(),
            1 => tr("，還有 1 個代理尚未讀取", ", 1 agent has not read it yet").to_string(),
            many => local_format!(
                "，還有 {many} 個代理尚未讀取",
                ", {many} agents have not read it yet"
            ),
        };
        let words = said.text.replace('\n', "\n      ");
        text += &local_format!(
            "  給所有代理的補充說明（編號 {}{unread}）\n      {words}\n",
            "  Everyone was told (number {}{unread}):\n      {words}\n",
            said.id
        );
    }
    if view.findings > 0 {
        text += &local_format!(
            "  代理分享了 {} 筆發現，請執行 aixlarity goal findings --goal {}\n",
            "  Agents told each other {} things: aixlarity goal findings --goal {}\n",
            view.findings,
            view.id
        );
    }
    if let Some((_, why)) = &view.refused {
        let why = notice(why);
        text += &local_format!(
            "  上一項請求未完成：{why}\n",
            "  The last thing you wanted could not be done: {why}\n"
        );
    }
    let has_tickets = view.counts.total > 0;
    let resting = matches!(
        view.state,
        State::Draft | State::Interrupted | State::Paused | State::Stopped
    ) && has_tickets;
    // A goal that stopped itself says how to go on next to the reason.
    let is_told = view.needs.iter().any(|need| need.kind == NeedKind::Paused);
    if resting && !is_told {
        text += &local_format!(
            "  若要繼續，請執行 aixlarity goal resume {}\n",
            "  To go on: aixlarity goal resume {}\n",
            view.id
        );
    }
    if view.accepted {
        text += &local_format!(
            "  成果已套用到專案。若要復原，請執行 aixlarity goal undo {}\n",
            "  The result is in your project. To take it out: aixlarity goal undo {}\n",
            view.id
        );
    }
    if let Some(sent) = &view.published {
        let when = if sent.newest {
            ""
        } else {
            tr("，未包含最新的任務", ", without the newest tickets")
        };
        text += &local_format!(
            "  已推送到分支 {}{when}。\n",
            "  It was sent as the branch {}{when}.\n",
            sent.branch
        );
        if let Some(page) = &sent.page {
            text += &local_format!(
                "  建立合併請求：{page}\n",
                "  To open a pull request: {page}\n"
            );
        }
    }
    text
}

pub(super) fn describe_need(need: &Need, goal: &str) -> String {
    let is_done = need.kind == NeedKind::Accept;
    let count = match need.items.len() {
        2.. if !is_done => local_format!("（{} 項任務）", " ({} tickets)", need.items.len()),
        _ => String::new(),
    };
    let mut text = format!(
        "{} {}{count}\n",
        tr("等你處理：", "Needs you:").yellow().bold(),
        notice(&need.title)
    );
    if need.holds_up > 0 {
        text += &local_format!(
            "  有 {} 項後續任務在等候這項決定。\n",
            "  {} downstream tickets are waiting on this decision.\n",
            need.holds_up
        );
    }
    if is_done && !need.items.is_empty() {
        text += tr("  請親自確認下列項目。\n", "  Only you can judge this:\n");
    }
    for item in need.items.iter().take(LONGEST_LIST) {
        let first = item.detail.lines().next().unwrap_or("");
        let first = item.said.as_deref().unwrap_or(first);
        // A command is shown whole, or the user would allow what they cannot see.
        let detail = match need.kind {
            NeedKind::Approve | NeedKind::Accept => item.detail.replace('\n', "\n      "),
            NeedKind::Suggestion => {
                let change = match item.detail.as_str() {
                    "new" => tr("新增", "new"),
                    "changed" => tr("修改", "changed"),
                    "removed" => tr("移除", "removed"),
                    other => other,
                };
                local_format!("{change}：{}", "{change}: {}", item.title)
            }
            _ => first.chars().take(160).collect(),
        };
        text += &format!("    {}  {detail}\n", item.ticket.bold());
    }
    if need.items.len() > LONGEST_LIST {
        text += &local_format!(
            "    還有 {} 項任務\n",
            "    and {} more\n",
            need.items.len() - LONGEST_LIST
        );
    }
    let shown = need.items.iter().take(LONGEST_LIST);
    let tickets: Vec<&str> = shown.map(|item| item.ticket.as_str()).collect();
    let tickets = tickets.join(" ");
    let first = need.items.first().map_or("", |item| item.ticket.as_str());
    let commands = match need.kind {
        NeedKind::Approve => vec![
            format!("approve {tickets} --goal {goal}"),
            local_format!(
                "deny {tickets} --goal {goal} --note \"請改用其他做法\"",
                "deny {tickets} --goal {goal} --note \"what to do instead\""
            ),
        ],
        NeedKind::Look => {
            let mut ways = vec![
                format!("ticket {first} --goal {goal}"),
                local_format!(
                    "retry {tickets} --goal {goal} --note \"給代理的提示\"",
                    "retry {tickets} --goal {goal} --note \"a hint\""
                ),
            ];
            // Never suggest a batch operation on a ticket omitted from the preview.
            let checkable = need
                .items
                .iter()
                .take(LONGEST_LIST)
                .filter(|item| item.can_be_checked);
            let checkable: Vec<&str> = checkable.map(|item| item.ticket.as_str()).collect();
            if !checkable.is_empty() {
                ways.push(format!("recheck {} --goal {goal}", checkable.join(" ")));
            }
            ways
        }
        NeedKind::Suggestion => vec![
            format!("adopt {goal}"),
            local_format!(
                "plan \"希望調整的地方\" --goal {goal}",
                "plan \"what should be different\" --goal {goal}"
            ),
            format!("dismiss {goal}"),
        ],
        NeedKind::NoPlan => vec![
            local_format!(
                "plan \"希望完成的工作\" --goal {goal}",
                "plan \"what should be done\" --goal {goal}"
            ),
            format!("dismiss {goal}"),
        ],
        NeedKind::Held => vec![format!("release --goal {goal}")],
        NeedKind::Quotas => vec![format!(
            "quotas --goal {goal} --quota <executor>=<usd>,<agents> ..."
        )],
        NeedKind::Budget => vec![format!("budget <usd> --goal {goal}")],
        NeedKind::Paused => vec![format!("resume {goal}")],
        NeedKind::Accept => vec![format!("diff {goal}"), format!("accept {goal}")],
    };
    for command in commands {
        text += &format!("    {}\n", format!("aixlarity goal {command}").dimmed());
    }
    text
}

pub(super) fn describe_findings(findings: &[FindingView]) -> String {
    if findings.is_empty() {
        return tr(
            "代理還沒有分享任何發現。\n",
            "No agent has found out anything that others should know.\n",
        )
        .to_string();
    }
    let mut text = tr(
        "以下為代理分享的發現，尚未經過驗證。\n",
        "Agents said this, and nobody has checked it.\n",
    )
    .to_string();
    for finding in findings {
        let what = if finding.failed {
            tr("此做法未奏效：", "Did not work: ")
        } else {
            ""
        };
        let state = match &finding.outdated_by {
            Some(ticket) => local_format!(
                "，自 {ticket} 變更後便不再轉交",
                "; not passed on since {ticket} changed that"
            ),
            None if !finding.holds => tr(
                "，任務整合後才會分享",
                "; passed on once its ticket is integrated",
            )
            .to_string(),
            None => String::new(),
        };
        let from = local_format!(
            "來自任務 {}，請參閱 {}{state}",
            "from {}, see {}{state}",
            finding.ticket,
            finding.files.join(", ")
        );
        text += &format!(
            "  {}  {what}{}\n      {}\n",
            finding.id,
            finding.text,
            from.dimmed()
        );
    }
    text
}

fn ticket_state(state: &str) -> &str {
    if !chinese() {
        return state;
    }
    match state {
        "integrated" => "已整合",
        "removed" => "已移除",
        "on hold" => "暫緩",
        "waiting" => "排隊中",
        "working" => "執行中",
        "under peer review" => "互審中",
        "waiting for peer review" => "等候互審",
        "says it is done" => "代理回報完成",
        "passed alone" => "單獨檢查通過",
        "waits for your answer" => "等你核准",
        "needs a look" => "等你確認",
        other => other,
    }
}

fn dispatch_reason(why: Reason) -> &'static str {
    match why {
        Reason::Ready => tr("可排入下一批", "eligible for the next batch"),
        Reason::Prerequisite => tr("等候前置任務完成", "waiting for a prerequisite"),
        Reason::CheckDependency => tr(
            "等候其他任務交付約定成果後再驗收",
            "waiting for promised work before verification",
        ),
        Reason::Held => tr("暫緩", "on hold"),
        Reason::Draining => tr(
            "正在收尾，暫不接新任務",
            "no new work while finishing current tickets",
        ),
        Reason::Planning => tr("等候規劃完成", "waiting for the planner"),
        Reason::Workers => tr("等候空出的代理名額", "waiting for an agent slot"),
        Reason::ProviderCapacity => tr(
            "等候服務商有可用名額",
            "waiting for an available provider slot",
        ),
        Reason::Cooldown => tr("服務商暫時限制用量", "provider cooldown"),
        Reason::Quota => tr(
            "扣除已預留的額度後，服務商可用額度不足",
            "insufficient unreserved provider budget",
        ),
        Reason::Budget => tr(
            "扣除已預留的預算後，剩餘預算不足",
            "insufficient unreserved budget",
        ),
        Reason::Overlap => tr("可修改的檔案範圍重疊", "overlapping write scope"),
    }
}

// Small reservations may differ by less than one cent. A comparison that
// rounds both to the same amount would hide the only effect of the edit.
fn preview_usd(amount: f64) -> String {
    let value = format!("{amount:.9}");
    let Some((whole, fraction)) = value.split_once('.') else {
        return value;
    };
    let digits = fraction.trim_end_matches('0').len().max(2);
    format!("{whole}.{}", &fraction[..digits])
}

pub(super) fn describe_allocation(preview: &aixlarity_core::goals::allocation::Preview) -> String {
    use aixlarity_core::goals::allocation::Effect;
    use aixlarity_core::goals::view::TicketDispatch;
    let (before, after) = (&preview.before, &preview.after);
    let mut text = local_format!(
        "試算下一批派工，未變更額度或啟動代理。\n  可派工 {} → {} 項，這一批預留上限 US${} → US${}。\n",
        "Next batch preview. No limits changed or agents started.\n  {} → {} tickets, up to ${} → ${} reserved for this batch.\n",
        before.starts, after.starts, preview_usd(before.reserve_usd), preview_usd(after.reserve_usd)
    );
    for (a, b) in before.providers.iter().zip(&after.providers) {
        text += &local_format!(
            "  {}  可派工 {} → {} 項，執行中 {} 個代理，已預留 US${}。\n",
            "  {}  {} → {} tickets, {} active, ${} already reserved.\n",
            b.executor,
            a.next.unwrap_or_default(),
            b.next.unwrap_or_default(),
            b.active,
            preview_usd(b.reserved_usd)
        );
    }
    if preview.changes.is_empty() {
        text.push_str(tr(
            "  下一批派工不變。\n",
            "  The next batch is unchanged.\n",
        ));
    }
    let describe = |d: &TicketDispatch, cap: Option<f64>| {
        let executor = d.executor.as_deref().unwrap_or_default();
        if let Some(cap) = cap {
            format!("{executor} US${}", preview_usd(cap))
        } else {
            format!("{} {executor}", dispatch_reason(d.reason))
                .trim_end()
                .to_string()
        }
    };
    for change in preview.changes.iter().take(LONGEST_LIST) {
        let effect = match change.effect {
            Effect::Wait => tr("改為等候", "Now waiting"),
            Effect::Switch => tr("改派", "Reassigned"),
            Effect::Start => tr("可開始執行", "Newly eligible"),
            Effect::Resize => tr("預留金額變更", "Reservation changed"),
        };
        let review = if change.review {
            tr("（審查）", " (review)")
        } else {
            ""
        };
        text += &format!(
            "  {effect}{review} · {} {} · {} → {}\n",
            change.ticket,
            change.title,
            describe(&change.before, change.before_usd),
            describe(&change.after, change.after_usd)
        );
    }
    let more = preview.changes.len().saturating_sub(LONGEST_LIST);
    if more > 0 {
        text += &local_format!(
            "  另有 {} 項任務，加入 --json 可查看全部。\n",
            "  {} more tickets. Add --json to see them all.\n",
            more
        );
    }
    if !before.waiting.is_empty() || !after.waiting.is_empty() {
        text.push_str(tr(
            "等候原因與任務數（目前 → 調整後）\n",
            "Waiting tickets by reason (current → proposed)\n",
        ));
        let reasons: std::collections::BTreeSet<_> =
            before.waiting.keys().chain(after.waiting.keys()).collect();
        for why in reasons {
            let was = before.waiting.get(why).copied().unwrap_or_default();
            let next = after.waiting.get(why).copied().unwrap_or_default();
            text += &format!("  {was} → {next} · {}\n", dispatch_reason(*why));
        }
    }
    text
}

pub(super) fn describe_waits(report: &WaitReport) -> String {
    let mut text = local_format!(
        "等待總覽 · {} · {}\n",
        "Wait overview · {} · {}\n",
        report.goal,
        goal_state(report.state)
    );
    if report.counts.waiting > 0 && !matches!(report.state, State::Running | State::Finishing) {
        text += tr(
            "派工預覽，目標目前沒有執行任務。\n",
            "Dispatch preview. The goal is not running tickets.\n",
        );
    }
    let counts = &report.counts;
    if counts.waiting == 0 {
        text += tr(
            "目前沒有任務在等其他任務。\n",
            "No tickets are waiting on other tickets.\n",
        );
        return text;
    }
    text += &local_format!(
        "共 {} 項任務在等其他任務，找到 {} 個來源。\n",
        "Waiting tickets · {}   Sources · {}\n",
        counts.waiting,
        report.source_count
    );
    if counts.shared > 0 {
        text += &local_format!(
            "其中 {} 項同時在等多個來源，總數只算一次。\n",
            "Waiting on multiple sources · {} (counted once in the total)\n",
            counts.shared
        );
    }
    if counts.unresolved > 0 {
        text += &local_format!(
            "有 {} 項任務互相等待或缺少資料，無法追查所有來源。\n",
            "Incomplete paths · {} tickets affected by a cycle or missing link.\n",
            counts.unresolved
        );
    }
    if counts.overlaps > 0 {
        text += tr(
            "檔案範圍重疊時，每項任務只列出一個衝突對象。\n",
            "Only one conflicting ticket is shown per overlapping write scope.\n",
        );
    }
    let mut more = report.sources.len().saturating_sub(LONGEST_LIST);
    for row in report.sources.iter().take(LONGEST_LIST) {
        let item = &row.source;
        let status = row
            .reason
            .map(dispatch_reason)
            .unwrap_or_else(|| ticket_state(row.state));
        text += &format!(
            "\n{} · {} · {} · {status}\n",
            item.ticket,
            row.title,
            if row.executor == "fake" {
                tr("模擬代理", "Simulated agent")
            } else {
                &row.executor
            }
        );
        text += &local_format!(
            "  共 {} 項在等，其中 {} 項直接等這項任務。",
            "  Waiting · {}   Direct · {}",
            item.waiting,
            item.direct
        );
        if item.shared > 0 {
            text += &local_format!(
                "有 {} 項也在等其他來源。",
                "   Also waiting on other sources · {}",
                item.shared
            );
        }
        text.push('\n');
        if let Some(affected) = &row.affected {
            for t in affected.iter().take(LONGEST_LIST) {
                let shared = if t.shared {
                    tr(" · 還有其他來源", " · also waiting on other sources")
                } else {
                    ""
                };
                text += &format!(
                    "  {} → {} · {} · {}{shared}\n",
                    t.ticket,
                    t.via,
                    t.title,
                    dispatch_reason(t.reason)
                );
            }
            more += affected.len().saturating_sub(LONGEST_LIST);
        }
    }
    if more > 0 {
        text += &local_format!(
            "還有 {more} 筆，請加上 --json 查看完整清單。\n",
            "{more} more. Add --json for the full list.\n"
        );
    }
    if let Some(first) = report.sources.first() {
        if first.affected.is_some() {
            text += tr(
                "\n箭頭指向下一項要等的任務，每項只列出一條最短路徑的第一步。\n",
                "\nEach arrow shows the first step on one shortest path to this source.\n",
            );
        } else {
            text += &local_format!(
                "\n查看哪些任務在等 {}，請執行 aixlarity goal waits {} --source {}\n",
                "\nSee what is waiting on {} with aixlarity goal waits {} --source {}\n",
                first.source.ticket,
                report.goal,
                first.source.ticket
            );
        }
    }
    text
}

fn show_trace(trace: &WaitTrace) -> String {
    let mut text = tr(
        "  追查等待原因（箭頭指向要等的任務）\n",
        "  Wait paths (each arrow points to the ticket being waited on)\n",
    )
    .to_owned();
    for &root in trace.roots.iter().take(LONGEST_LIST) {
        let last = &trace.steps[root];
        let mut path = Vec::new();
        let mut cursor = Some(root);
        while let Some(index) = cursor {
            let step = &trace.steps[index];
            path.push(step.ticket.as_str());
            cursor = step.parent;
        }
        path.reverse();
        let route = if path.len() > 7 {
            let middle = path.len() - 6;
            local_format!(
                "{} → …略過 {middle} 項… → {}",
                "{} → …{middle} more… → {}",
                path[..3].join(" → "),
                path[path.len() - 3..].join(" → ")
            )
        } else {
            path.join(" → ")
        };
        let why = last
            .reason
            .map_or_else(|| ticket_state(last.state), dispatch_reason);
        text += &format!("    {route} · {why}\n");
    }
    if trace.roots.len() > LONGEST_LIST {
        let more = trace.roots.len() - LONGEST_LIST;
        text += &local_format!(
            "    還有 {more} 項原因，可加上 --json 查看完整路徑。\n",
            "    {more} more causes. Use --json for all paths.\n"
        );
    }
    if trace.incomplete {
        text += tr(
            "    部分關聯無法確認，請查看最新的任務狀態。\n",
            "    Some links are unavailable. Check the latest ticket status.\n",
        );
    }
    text
}

pub(super) fn describe_ticket(ticket: &TicketView) -> String {
    let mut text = local_format!(
        "{} {}\n  狀態：{}（第 {} 次，最多 {} 次。已用 US${:.2}，上限 US${:.2}）\n  可修改的範圍：{}\n",
        "{} {}\n  State: {} (try {} of {}, ${:.2} of ${:.2})\n  {}\n",
        ticket.id.bold(),
        ticket.title,
        ticket_state(ticket.state),
        (ticket.failures + 1).min(ticket.tries),
        ticket.tries,
        ticket.spent_usd,
        ticket.budget_usd,
        ticket.scope.replace('\n', "\n  "),
    );
    if let Some(dispatch) = &ticket.dispatch {
        let reason = dispatch_reason(dispatch.reason);
        text += &local_format!("  派工預覽：{reason}", "  Dispatch preview — {reason}");
        if let Some(name) = &dispatch.executor {
            text += &format!(" · {name}");
        }
        if let Some(other) = &dispatch.other {
            text += &local_format!(" · 請查看任務 {other}", " · see ticket {other}");
        }
        if let Some(until) = dispatch.until {
            let left = until.saturating_sub(aixlarity_core::goals::journal::now_ms());
            text += &local_format!(
                " · 還有 {} 秒",
                " · {} seconds remaining",
                left.div_ceil(1000)
            );
        }
        text.push('\n');
        if let Some(trace) = &dispatch.trace {
            text += &show_trace(trace);
        }
    }
    let mut list = |title: &str, items: &[String]| {
        if !items.is_empty() {
            text += &format!("  {title}\n{}", bullets(items));
        }
    };
    list(tr("前置任務", "Begins after:"), &ticket.depends_on);
    list(
        tr(
            "依據下列任務約定的成果先行開發，待任務完成後驗收",
            "Goes by what these promise, and is judged after them:",
        ),
        &ticket.relies_on,
    );
    let promise: Vec<String> = ticket.promise.iter().cloned().collect();
    list(tr("對其他任務的交付約定", "Promises to others:"), &promise);
    list(tr("已修改的檔案", "Changed files:"), &ticket.evidence.files);
    list(
        tr(
            "曾變更但已還原的受保護檔案",
            "Protected files it changed, put back:",
        ),
        &ticket.evidence.restored,
    );
    list(
        tr(
            "Git 忽略的檔案，不納入成果",
            "Files git ignores, not part of the result:",
        ),
        &ticket.evidence.ignored,
    );
    let checks: Vec<String> = ticket
        .evidence
        .checks
        .iter()
        .map(|check| {
            if !chinese() {
                return describe_check(check);
            }
            if check.known {
                return format!("{}：先前已在相同檔案上通過", check.name);
            }
            let result = if check.passed { "通過" } else { "未通過" };
            format!("{}：{result}（{} 秒）", check.name, check.seconds)
        })
        .collect();
    list(tr("檢查結果", "Checks:"), &checks);
    for (role, observed) in [
        (tr("開發代理", "Author"), &ticket.author_model),
        (tr("審查代理", "Reviewer"), &ticket.review_model),
    ] {
        if let Some(m) = observed {
            let selected = m
                .requested
                .as_deref()
                .unwrap_or(tr("工具預設值", "tool default"));
            let seen = if m.observed.reported.is_empty() {
                tr("未回報", "not reported").to_owned()
            } else {
                m.observed.reported.join(" → ")
            };
            let state = if m.mismatch {
                tr(
                    "（名稱不符或無法核對，任務已暫停）",
                    " (unexpected or invalid model, ticket stopped)",
                )
            } else {
                ""
            };
            let selected = aixlarity_core::oversight::visible_path(selected);
            text += &local_format!(
                "  {role} · {} 要求使用 {selected}，工具回報 {seen}{state}\n",
                "  {role} · {} requested {selected}, tool reported {seen}{state}\n",
                m.executor
            );
        }
    }
    if let Some(audit) = &ticket.evidence.audit {
        text += &local_format!(
            "  完整性檢查涵蓋 {} 個檔案，發現 {} 項疑慮。\n",
            "  Integrity check covered {} files with {} findings.\n",
            audit.files,
            audit.findings.len()
        );
        if let Some(notice) = audit.omission_notice(chinese()) {
            for row in notice.lines() {
                text += &format!("  {row}\n");
            }
        }
        for finding in &audit.findings {
            let (title, hint) = finding.signal.explain(chinese());
            let when = if finding.before {
                tr("修改前", "before")
            } else {
                tr("修改後", "after")
            };
            let mut location = finding.path.clone();
            if finding.line > 0 {
                location += &format!(":{} ({when})", finding.line);
            }
            text += &format!(
                "  [{}] {title} ×{}  {location}\n    {hint}\n",
                finding.severity.name(chinese()),
                finding.count
            );
        }
    }
    if let Some(pending) = &ticket.pending_review {
        text += &local_format!(
            "  審查代理同意這項變更，仍需你確認。\n    {}\n",
            "  The reviewer agrees. Your confirmation is still required.\n    {}\n",
            aixlarity_core::oversight::visible_path(&pending.reason)
        );
    }
    if let Some(peer) = &ticket.reviewer {
        text += &local_format!("  審查代理：{peer}\n", "  Peer reviewer: {peer}\n");
        if let Some(reason) = &ticket.approval {
            text += &local_format!("  已核准：{reason}\n", "  Approved: {reason}\n");
        }
    }
    if let Some(failure) = &ticket.last_failure {
        let detail = failure.detail.replace('\n', "\n    ");
        text += &local_format!(
            "  上次失敗的原因：{}\n    {detail}\n",
            "  Last failure: {}\n    {detail}\n",
            notice(failure.text)
        );
    }
    if !ticket.summary.is_empty() {
        let summary = ticket.summary.replace('\n', "\n    ");
        text += &local_format!(
            "  代理回報\n    {summary}\n",
            "  The agent says:\n    {summary}\n"
        );
    }
    for note in &ticket.notes {
        let state = if note.heard {
            tr("已讀", "read")
        } else {
            tr("未讀", "not read yet")
        };
        let said = note.text.replace('\n', "\n    ");
        text += &match note.about {
            About::Work => local_format!(
                "  你的補充說明（編號 {}，{state}）\n    {said}\n",
                "  You said (number {}, {state}):\n    {said}\n",
                note.id
            ),
            About::TakenBack => local_format!(
                "  你已撤回的說明（{state}）\n    {said}\n",
                "  You took back ({state}):\n    {said}\n"
            ),
            About::Change => local_format!(
                "  你已修改這項任務（{state}）。\n",
                "  You changed the ticket ({state}).\n"
            ),
            About::News => local_format!(
                "  其他任務的進度通知（{state}）\n    {said}\n",
                "  Told about others' work ({state}):\n    {said}\n"
            ),
        };
    }
    if let Some(directory) = &ticket.directory {
        text += &local_format!("  工作目錄：{directory}\n", "  Directory: {directory}\n");
    }
    text
}

pub(super) fn verdict(result: aixlarity_core::goals::view::Verdict) -> &'static str {
    use aixlarity_core::goals::view::Verdict;
    match result {
        Verdict::Matches => tr("符合指示", "Matches instruction"),
        Verdict::NeedsChanges => tr("需要修正", "Needs changes"),
        Verdict::Resolved => tr("已確認修正", "Correction verified"),
        Verdict::Clear => tr("待核對", "Not checked yet"),
    }
}

pub(super) fn describe_deliveries(report: &aixlarity_core::goals::view::Deliveries<'_>) -> String {
    use aixlarity_core::goals::view::Delivery;
    use std::fmt::Write;
    let mut text = tr("指示追蹤\n", "Track instructions\n").to_owned();
    let safe = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    for m in &report.messages {
        let scope = if m.everyone {
            tr("所有代理", "Everyone")
        } else {
            tr("選取的任務", "Selected tickets")
        };
        let mark = if report.selected == Some(m.id) {
            ">"
        } else {
            " "
        };
        let _ = writeln!(text, "{mark} #{} · {scope} · {}", m.id, safe(&m.preview));
    }
    if report.selected.is_none() {
        text.push_str(tr(
            "目前沒有這則指示。\n",
            "No active instruction selected.\n",
        ));
        return text;
    }
    text.push_str(tr(
        "請核對實際成果，交付紀錄無法證明代理已照做。\n",
        "Check the work separately. Delivery alone does not prove compliance.\n",
    ));
    if report.checks_unavailable {
        text.push_str(tr(
            "無法讀取這則指示的核對紀錄。\n",
            "Cannot read the saved instruction checks.\n",
        ));
    }
    for r in &report.recipients {
        let status = match r.delivery {
            Delivery::Received => tr("已交付", "Delivered"),
            Delivery::AtStart => tr("啟動時已附上", "Included at start"),
            Delivery::Sent => tr("本回合已附上", "Included in this turn"),
            Delivery::Queued if r.closed => tr("交付前已結束", "Closed before delivery"),
            Delivery::Queued => tr("待交付", "Awaiting delivery"),
        };
        let need = if r.blocked {
            tr(" · 已攔下交接內容", " · Handoff blocked")
        } else if r.needs_user {
            tr(" · 等你處理", " · Needs you")
        } else if r.held && !r.closed {
            tr(" · 暫緩", " · On hold")
        } else {
            ""
        };
        let _ = writeln!(text, "  {} · {status}{need}", safe(r.ticket));
        if let Some(work) = &r.work {
            let _ = writeln!(
                text,
                "    {} {} · {} {}/{} · {} {}",
                tr("整合版本", "Integrated commit"),
                safe(work.commit),
                tr("任務檢查通過", "Ticket checks passed"),
                work.passed,
                work.checks,
                tr("沿用先前結果", "Reused"),
                work.reused
            );
            if !report.checks_unavailable {
                let current = work
                    .assessment
                    .map_or(aixlarity_core::goals::view::Verdict::Clear, |a| a.verdict);
                let _ = writeln!(
                    text,
                    "    {} · {} {}",
                    verdict(current),
                    tr("核對紀錄版本", "Check revision"),
                    work.assessment.map_or(0, |a| a.revision)
                );
                if let Some(fix) = &work.follow_up {
                    use aixlarity_core::goals::view::FollowUpState;
                    let state = match fix.state {
                        FollowUpState::Available => tr("可建立草稿", "Ready to draft"),
                        FollowUpState::Held => tr("暫緩", "On hold"),
                        FollowUpState::Active => tr("尚未整合", "Awaiting integration"),
                        FollowUpState::Integrated => tr("已整合", "Integrated"),
                    };
                    let _ = writeln!(
                        text,
                        "    {} {} · {state}",
                        tr("修正任務 ID", "Follow-up ID"),
                        safe(&fix.id)
                    );
                    if let Some(commit) = fix.commit {
                        let _ = writeln!(
                            text,
                            "    {} {} · {} {}/{} · {} {}",
                            tr("修正版本", "Follow-up commit"),
                            safe(commit),
                            tr("任務檢查通過", "Ticket checks passed"),
                            fix.passed,
                            fix.checks,
                            tr("沿用先前結果", "Reused"),
                            fix.reused
                        );
                    }
                }
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::preview_usd;

    #[test]
    fn reservations_keep_cents_and_distinguish_subcent_edits() {
        assert_eq!(preview_usd(0.0), "0.00");
        assert_eq!(preview_usd(12.5), "12.50");
        assert_eq!(preview_usd(2.01), "2.01");
        assert_eq!(preview_usd(2.010_000_001), "2.010000001");
        assert_eq!(preview_usd(0.000_001), "0.000001");
        assert_eq!(preview_usd(0.1 + 0.2), "0.30");
    }
}
