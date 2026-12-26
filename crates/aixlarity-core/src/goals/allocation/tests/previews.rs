//! A comparison must agree with the running scheduler, even for a work mix
//! that hides a changed assignment behind an unchanged total.
use super::*;
use crate::goals::journal::{CheckOutcome, Evidence};
use crate::goals::scheduler::Reason;
use crate::goals::spec::Reviewer;
use crate::goals::{throttle, view};

#[test]
fn equal_totals_can_hide_a_ticket_that_loses_its_place() {
    let mut b = team();
    b.workers = 2;
    b.automatic.clear();
    b.spec.tickets[1].executor = Some("codex".into());
    b.tickets[2].held = true;
    b.tickets[3].held = true;
    b.spec.limits.quotas.get_mut("codex").unwrap().usd = 0.0;
    let mut next = b.spec.limits.quotas.clone();
    next.get_mut("claude").unwrap().usd = 0.0;
    next.get_mut("codex").unwrap().usd = 3.0;
    let result = compare(b.clone(), next, 5000).unwrap();
    assert_eq!((result.before.starts, result.after.starts), (1, 1));
    assert_eq!(result.changes.len(), 2);
    let lost = &result.changes[0];
    assert_eq!((lost.ticket.as_str(), lost.effect), ("a", Effect::Wait));
    assert_eq!(lost.after.reason, Reason::Quota);
    assert_eq!(lost.after_usd, None);
    let gain = &result.changes[1];
    assert_eq!((gain.ticket.as_str(), gain.effect), ("b", Effect::Start));
    assert_eq!(gain.after.executor.as_deref(), Some("codex"));
    assert!(gain.after_usd.unwrap() > 0.0);
    assert_eq!(result.after.waiting[&Reason::Held], 2);
    assert_eq!(result.sequence, b.sequence);
    assert_eq!(result.at, 5000);
}

#[test]
fn reassignment_and_smaller_reservations_are_visible_even_with_one_worker() {
    let mut b = team();
    b.workers = 1;
    b.spec.limits.ticket_budget_usd = 2.0;
    let mut next = b.spec.limits.quotas.clone();
    next.get_mut("claude").unwrap().usd = 0.0;
    let result = compare(b.clone(), next.clone(), 5000).unwrap();
    assert_eq!(result.changes.len(), 1);
    let change = &result.changes[0];
    assert_eq!(change.effect, Effect::Switch);
    assert_eq!(change.before.executor.as_deref(), Some("claude"));
    assert_eq!(change.after.executor.as_deref(), Some("codex"));
    next.get_mut("claude").unwrap().usd = 1.5;
    let result = compare(b, next, 5000).unwrap();
    assert_eq!(result.changes.len(), 1);
    assert_eq!(result.changes[0].effect, Effect::Resize);
    assert_eq!(result.changes[0].before_usd, Some(2.0));
    assert_eq!(result.changes[0].after_usd, Some(1.5));
}

#[test]
fn a_review_cannot_be_reassigned_to_its_author() {
    let mut b = team();
    b.spec.reviewer = Some(Reviewer {
        executor: "codex".into(),
        model: None,
    });
    let step = start(&mut b, "a");
    end(&mut b, &step, claimed()).unwrap();
    put(
        &mut b,
        Event::Checked {
            step,
            outcome: CheckOutcome::Passed {
                commit: "p".into(),
                onto: None,
            },
            evidence: Evidence::default(),
        },
    )
    .unwrap();
    let mut next = b.spec.limits.quotas.clone();
    next.get_mut("codex").unwrap().usd = 0.0;
    let result = compare(b, next, 10_000).unwrap();
    let review = result.changes.iter().find(|c| c.review).unwrap();
    assert_eq!(review.ticket, "a");
    assert_eq!(review.effect, Effect::Wait);
    assert_eq!(review.after.executor.as_deref(), Some("codex"));
    assert_eq!(review.after.reason, Reason::Quota);
    assert_eq!(result.before.providers[1].next, Some(1));
    assert_eq!(result.after.providers[1].next, Some(0));
}

#[test]
fn cooldowns_and_usage_windows_expire_even_when_no_one_is_working() {
    let mut b = team();
    b.resting.insert("claude".into(), (11_000, "slow".into()));
    b.windows.insert(
        "codex".into(),
        Window {
            percent_left: 40.0,
            until: 12_000,
        },
    );
    let quotas = b.spec.limits.quotas.clone();
    for (now, until) in [
        (10_000, Some(11_000)),
        (11_000, Some(12_000)),
        (12_000, None),
    ] {
        let result = compare(b.clone(), quotas.clone(), now).unwrap();
        assert!(result.changes.is_empty());
        assert_eq!(result.valid_until, until);
        assert_eq!(result.before.providers, result.after.providers);
    }
}

#[test]
fn a_preview_does_not_grant_access_or_start_a_paused_goal() {
    let mut b = team();
    let quotas = b.spec.limits.quotas.clone();
    for mode in [Mode::Draft, Mode::Paused, Mode::Stopped, Mode::Draining] {
        b.mode = mode;
        let result = compare(b.clone(), quotas.clone(), 5000).unwrap();
        assert_eq!(result.mode, mode);
        assert_eq!(result.after.starts > 0, mode != Mode::Draining);
        assert!(turns_to_start(&b, 4, 5000).is_empty());
    }
    let mut invalid = quotas.clone();
    invalid.remove("codex");
    assert!(compare(b.clone(), invalid.clone(), 5000).is_err());
    invalid.insert("other".into(), quotas["codex"].clone());
    assert!(compare(b.clone(), invalid, 5000).is_err());
    let mut invalid = quotas.clone();
    invalid.get_mut("codex").unwrap().usd = f64::NAN;
    assert!(compare(b.clone(), invalid, 5000).is_err());
    b.spec.limits.quotas.clear();
    assert!(compare(b, quotas, 5000).is_err());
}

#[test]
fn only_limits_guard_the_edit_ordinary_progress_does_not_block_it() {
    let mut b = team();
    let previous = b.spec.limits.quotas.clone();
    let mut quotas = previous.clone();
    quotas.get_mut("codex").unwrap().workers = 5;
    let command: Command = serde_json::from_value(json!({
        "do":"adjust_quotas", "previous":previous, "quotas": quotas
    }))
    .unwrap();
    assert!(!command.may_overtake());
    start(&mut b, "a");
    assert_eq!(command.clone().fit(&b).unwrap(), Command::Quotas { quotas });
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 0.0;
    assert!(command.fit(&b).unwrap_err().contains("changed"));
}

#[test]
fn each_proposed_batch_matches_actual_dispatch_and_draft_across_500_combinations() {
    let now = 10_000;
    for case in 0..500 {
        let mut b = team();
        b.workers = case % 7 + 1;
        b.spec.limits.exactly = case % 3 == 0;
        b.budget_usd = Some((case % 14 + 1) as f64 / 2.0);
        if case % 3 == 1 {
            start(&mut b, "a");
        }
        if case % 4 == 2 {
            b.spec.tickets[1].model = Some("pinned".into());
        }
        b.tickets[2].held = case % 5 == 3;
        if case % 8 == 3 {
            b.resting.insert("claude".into(), (11000, "busy".into()));
        }
        if case % 11 == 0 {
            b.windows.insert(
                "codex".into(),
                Window {
                    percent_left: 5.0,
                    until: 13000,
                },
            );
        }
        let mut proposal = b.spec.limits.quotas.clone();
        for (i, q) in proposal.values_mut().enumerate() {
            q.workers = 1 + (case / 5 + i) % 4;
            q.usd = ((case + i * 4) % 12) as f64 / 2.0;
        }
        let comparison = compare(b.clone(), proposal.clone(), now).unwrap();
        let mut predicted = b.clone();
        predicted.spec.limits.quotas = proposal;
        for (board, batch) in [(b, comparison.before), (predicted, comparison.after)] {
            let room = throttle::room(&board, board.workers);
            let actual = turns_to_start(&board, room.agents, now);
            assert_eq!(batch.starts, actual.len(), "case {case}");
            assert_eq!(
                batch.reserve_usd,
                actual.iter().map(|s| s.cap_usd).sum::<f64>()
            );
            let predicted = crate::goals::forecast::forecast(&board, room.agents, now);
            for (index, row) in board.tickets.iter().enumerate() {
                if matches!(row.phase, Phase::Working) {
                    continue;
                }
                let at_once = predicted
                    .plan
                    .iter()
                    .any(|&(i, start, _)| i == index && start == 0);
                assert_eq!(
                    at_once,
                    actual.iter().any(|s| s.ticket == index),
                    "timeline case {case}, row {index}"
                );
            }
            // Drafts cannot have working tickets. Once work has begun, the
            // board deducts live reservations that a draft has never made.
            if board.reserved_usd() == 0.0 {
                let mut draft = board.clone();
                draft.mode = Mode::Draft;
                assert_eq!(view::goal(&draft, false, now).quotas, batch.providers);
            }
            for (index, _) in board.tickets.iter().enumerate() {
                let row = view::dispatch(&board, index, now);
                assert_eq!(
                    row.is_some_and(|d| d.reason == Reason::Ready),
                    actual.iter().any(|s| s.ticket == index),
                    "case {case}, row {index}"
                );
            }
            for q in &batch.providers {
                let count = actual
                    .iter()
                    .filter(|s| {
                        let name = s.route.map_or_else(
                            || board.next_executor(s.ticket),
                            |i| batch.providers[i].executor.as_str(),
                        );
                        q.executor == name
                    })
                    .count();
                assert_eq!(q.next, Some(count), "case {case} on {}", q.executor);
            }
        }
    }
}
