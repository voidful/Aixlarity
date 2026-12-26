//! A waiting ticket must not appear to be working in the timeline.
use super::*;
use crate::goals::forecast::{forecast, STEP_MS};

#[test]
fn an_exhausted_provider_cannot_finish_four_pinned_tickets() {
    let mut b = team();
    b.automatic.clear();
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 0.0;
    let prediction = forecast(&b, 4, 10000);
    assert!(prediction.plan.is_empty(), "{:?}", prediction.plan);
    assert_eq!(prediction.unaffordable, 4);
}

#[test]
fn a_single_seat_is_reused_after_each_turn_not_before_it() {
    let mut b = team();
    b.automatic.clear();
    b.spec.limits.quotas.get_mut("claude").unwrap().workers = 1;
    let mut plan = forecast(&b, 4, 10000).plan;
    plan.sort();
    assert_eq!(plan.len(), 4);
    for (i, start, _) in plan {
        assert_eq!(start, STEP_MS * i as u64);
    }
}

#[test]
fn a_returning_service_can_start_a_ticket_between_two_completions() {
    let mut b = team();
    b.automatic.clear();
    b.spec.tickets[0].executor = Some("codex".into());
    b.resting.insert("claude".into(), (20_000, "wait".into()));
    let plan = forecast(&b, 4, 10_000).plan;
    assert_eq!(plan.len(), 4);
    for (i, start, _) in plan {
        assert_eq!(start, if i == 0 { 0 } else { 10_000 });
    }
}

#[test]
fn a_review_has_to_fit_the_other_program_even_after_an_automatic_reassignment() {
    use crate::goals::spec::Reviewer;
    let mut b = team();
    b.spec.reviewer = Some(Reviewer {
        executor: "codex".into(),
        model: None,
    });
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 0.0;
    assert_eq!(turns_to_start(&b, 4, 10_000)[0].route, Some(1));
    // Automatic work can all move to Codex, which leaves the lead to review.
    // No reviewed ticket can finish until the lead has funds again.
    assert!(forecast(&b, 4, 10_000).plan.is_empty());
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 4.0;
    let plan = forecast(&b, 4, 10_000).plan;
    assert_eq!(plan.len(), 4);
    assert!(plan
        .iter()
        .all(|(_, start, end)| end - start >= 2 * STEP_MS));
}

#[test]
fn completing_live_work_does_not_restore_spending_the_owner_disallowed() {
    let mut b = team();
    b.automatic.clear();
    start(&mut b, "a");
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 0.0;
    let forecast = forecast(&b, 4, 10_000);
    assert_eq!(forecast.plan.len(), 1);
    assert_eq!(forecast.plan[0].0, 0);
    assert_eq!(forecast.unaffordable, 3);
}

#[test]
fn draining_never_predicts_untouched_work_even_if_money_and_seats_are_free() {
    let mut b = team();
    start(&mut b, "a");
    b.mode = Mode::Draining;
    let prediction = forecast(&b, 4, 10_000);
    assert_eq!(prediction.plan.len(), 1);
    assert_eq!(prediction.plan[0].0, 0);
}
