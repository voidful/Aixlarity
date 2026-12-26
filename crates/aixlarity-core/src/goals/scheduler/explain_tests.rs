//! Every named executor is compared with the actual route, including review.
use super::*;
use crate::goals::board::tests::{board, claimed, end, integrate, put, start};
use crate::goals::board::{Planning, Request};
use crate::goals::journal::{Ask, CheckOutcome, Event, Evidence, TurnOutcome};
use crate::goals::spec::{Edit, Reviewer};
use serde_json::json;

fn report(b: &Board, workers: usize, now: u64) -> Vec<Option<Dispatch>> {
    let rows = explain(b, workers, now);
    let starts = preview(b, workers, now);
    assert_eq!(rows.len(), b.tickets.len());
    assert_eq!(
        rows.iter()
            .flatten()
            .filter(|d| d.reason == Reason::Ready)
            .count(),
        starts.len()
    );
    let allocations = b.allocations(now);
    for start in &starts {
        let expected = start.route.map_or_else(
            || b.next_executor(start.ticket),
            |i| &allocations[i].executor,
        );
        let row = rows[start.ticket].as_ref().unwrap();
        assert_eq!(row.reason, Reason::Ready);
        assert_eq!(row.executor.as_deref(), Some(expected));
        assert_eq!((row.until, row.other), (None, None));
    }
    if matches!(b.mode, Mode::Running | Mode::Draining) {
        assert_eq!(starts, turns_to_start(b, workers, now));
    }
    rows
}

fn reasons(rows: &[Option<Dispatch>]) -> Vec<Option<Reason>> {
    rows.iter().map(|d| d.as_ref().map(|d| d.reason)).collect()
}

fn team() -> Board {
    let mut b = board(&[
        ("a", &[], "a"),
        ("b", &[], "b"),
        ("c", &[], "c"),
        ("d", &[], "d"),
    ]);
    b.mode = Mode::Running;
    b.spec.executor = "claude".into();
    b.spec.team = vec!["codex".into()];
    b.spec.limits.quotas = serde_json::from_value(json!({
        "claude":{"usd": 3, "workers": 2}, "codex":{"usd": 1, "workers": 1}
    }))
    .unwrap();
    b.spec.limits.budget_usd = Some(4.0);
    b.budget_usd = Some(4.0);
    b.automatic = b.spec.tickets.iter().map(|t| t.id.clone()).collect();
    b.spec.validate().unwrap();
    b
}

#[test]
fn queued_work_respects_priority_held_dependencies_and_the_parallel_limit() {
    use Reason::*;
    let mut b = board(&[
        ("short", &[], "a"),
        ("first", &[], "b"),
        ("later", &["first"], "c"),
        ("held", &[], "d"),
    ]);
    b.tickets[3].held = true;
    for mode in [Mode::Draft, Mode::Paused, Mode::Running] {
        b.mode = mode;
        let rows = report(&b, 1, 10);
        assert_eq!(
            reasons(&rows),
            [Some(Workers), Some(Ready), Some(Prerequisite), Some(Held)]
        );
        assert_eq!(rows[2].as_ref().unwrap().other, Some(1));
    }
    start(&mut b, "first");
    assert_eq!(
        reasons(&report(&b, 1, 10)),
        [Some(Workers), None, Some(Prerequisite), Some(Held)]
    );
    assert_eq!(reasons(&report(&b, 2, 10))[0], Some(Ready));
}

#[test]
fn names_current_and_planned_file_holders_in_both_directions() {
    for (held, other) in [
        ("src", "Src/sub/file.rs"),
        ("src/sub/file.rs", "SRC/*.rs"),
        ("**/*.rs", "src/lib.rs"),
    ] {
        let mut b = board(&[("a", &[], held), ("b", &[], other)]);
        let check = |b: &Board| {
            let rows = report(b, 3, 100);
            assert_eq!(
                serde_json::to_value(&rows[1]).unwrap(),
                json!({
                    "reason":"overlap","executor":null,"until":null,"other":0
                })
            );
        };
        check(&b);
        let step = start(&mut b, "a");
        check(&b);
        let ask = Ask {
            call: "x".into(),
            tool: "Bash".into(),
            action: "x".into(),
            cause: "x".into(),
        };
        end(&mut b, &step, TurnOutcome::Asked { ask }).unwrap();
        check(&b);
        b.spec.allow_overlap = true;
        assert_eq!(reasons(&report(&b, 3, 100)), [None, Some(Reason::Ready)]);
    }
}

fn promised(scope: &str) -> Board {
    let mut b = board(&[("maker", &[], "api"), ("user", &[], scope)]);
    let mut change = b.spec.tickets.clone();
    change[0].promise = Some("load()".into());
    change[1].relies_on = vec!["maker".into()];
    put(
        &mut b,
        Event::Edited {
            command: "c".into(),
            edit: Box::new(Edit {
                change,
                ..Edit::default()
            }),
        },
    )
    .unwrap();
    b
}

#[test]
fn promises_only_block_judgment_unless_the_dependent_would_lock_its_own_prerequisite() {
    let mut overlap = promised("api/test");
    overlap.tickets[0].held = true;
    let rows = report(&overlap, 2, 10);
    assert_eq!(reasons(&rows), [Some(Reason::Held), Some(Reason::Overlap)]);
    assert_eq!(rows[1].as_ref().unwrap().other, Some(0));

    let mut b = promised("docs");
    assert_eq!(reasons(&report(&b, 2, 10)), [Some(Reason::Ready); 2]);
    let step = start(&mut b, "user");
    end(&mut b, &step, claimed()).unwrap();
    let rows = report(&b, 2, 10);
    assert_eq!(
        serde_json::to_value(&rows[1]).unwrap(),
        json!({
            "reason":"check_dependency","executor":null,"until":null,"other":0
        })
    );
    integrate(&mut b, "maker").unwrap();
    assert_eq!(reasons(&report(&b, 2, 10)), [None, None]);
}

#[test]
fn a_reviewer_waits_for_its_own_service_and_uses_a_worker() {
    let mut b = team();
    let reviewer = Reviewer {
        executor: "codex".into(),
        model: None,
    };
    b.spec.reviewer = Some(reviewer.clone());
    let step = start(&mut b, "a");
    end(&mut b, &step, claimed()).unwrap();
    put(
        &mut b,
        Event::Checked {
            step: step.clone(),
            outcome: CheckOutcome::Passed {
                commit: "p".into(),
                onto: None,
            },
            evidence: Evidence::default(),
        },
    )
    .unwrap();
    b.resting.insert("codex".into(), (7000, "limit".into()));
    b.resting.insert("other".into(), (6000, "unrelated".into()));
    let rows = report(&b, 2, 5000);
    assert_eq!(
        serde_json::to_value(&rows[0]).unwrap(),
        json!({
            "reason":"cooldown","executor":"codex","until":7000,"other":null
        })
    );
    let rows = report(&b, 2, 7000);
    assert_eq!(rows[0].as_ref().unwrap().executor.as_deref(), Some("codex"));
    put(
        &mut b,
        Event::ReviewStarted {
            step,
            commit: "p".into(),
            reviewer,
            reserved_usd: 0.5,
            deadline: 20_000,
        },
    )
    .unwrap();
    assert_eq!(
        reasons(&report(&b, 1, 7000)),
        [
            None,
            Some(Reason::Workers),
            Some(Reason::Workers),
            Some(Reason::Workers)
        ]
    );
}

#[test]
fn rerouting_and_pinned_limits_explain_the_actual_provider() {
    let mut b = team();
    b.spec.tickets[1].model = Some("pinned".into());
    b.resting.insert("claude".into(), (500, "wait".into()));
    let rows = report(&b, 4, 499);
    assert_eq!(rows[0].as_ref().unwrap().executor.as_deref(), Some("codex"));
    assert_eq!(rows[1].as_ref().unwrap().until, Some(500));
    b.resting.insert("codex".into(), (400, "wait".into()));
    let rows = report(&b, 4, 399);
    assert_eq!(rows[0].as_ref().unwrap().until, Some(400));
    assert_eq!(rows[1].as_ref().unwrap().until, Some(500));
    let rows = report(&b, 4, 500);
    assert_eq!(
        reasons(&rows),
        [
            Some(Reason::Ready),
            Some(Reason::Ready),
            Some(Reason::Ready),
            Some(Reason::ProviderCapacity)
        ]
    );
    for q in b.spec.limits.quotas.values_mut() {
        q.usd = 0.0;
    }
    assert_eq!(reasons(&report(&b, 4, 500)), [Some(Reason::Quota); 4]);
    b.spec.limits.quotas.clear();
    b.budget_usd = Some(0.1);
    assert_eq!(reasons(&report(&b, 4, 500)), [Some(Reason::Budget); 4]);
}

#[test]
fn planning_and_drain_are_distinct_from_workers_and_cooldowns() {
    let mut b = team();
    b.request = Some(Request {
        id: 1,
        at: 1,
        text: "plan".into(),
        about: vec![],
        before: None,
        state: Planning::Busy {
            since: 1,
            deadline: 100,
            reserved_usd: 0.25,
        },
    });
    assert_eq!(reasons(&report(&b, 2, 10)), [Some(Reason::Planning); 4]);
    b.request = None;
    let step = start(&mut b, "a");
    end(
        &mut b,
        &step,
        TurnOutcome::Interrupted {
            next: Next::Continue {
                message: "resume".into(),
                base: None,
                tree: None,
            },
            why: "pause".into(),
        },
    )
    .unwrap();
    b.mode = Mode::Draining;
    let rows = report(&b, 2, 10);
    assert_eq!(
        reasons(&rows),
        [
            Some(Reason::Ready),
            Some(Reason::Draining),
            Some(Reason::Draining),
            Some(Reason::Draining)
        ]
    );
}

#[test]
fn predictions_match_real_starts_across_budgets_capacity_and_provider_switches() {
    let mut b = team();
    b.resting.insert("claude".into(), (100, "wait".into()));
    b.resting.insert("codex".into(), (200, "wait".into()));
    for case in 0..500 {
        b.budget_usd = Some((case % 13) as f64 / 4.0);
        b.tickets[3].held = case % 7 == 0;
        for (i, q) in b.spec.limits.quotas.values_mut().enumerate() {
            q.workers = 1 + (case / 9 + i) % 3;
            q.usd = ((case + i * 3) % 7) as f64 / 2.0;
        }
        let rows = report(&b, case % 5, (case % 3) as u64 * 100);
        assert!(rows.iter().all(Option::is_some));
    }
}

#[test]
fn flexible_work_does_not_count_down_to_a_provider_with_no_room() {
    let mut b = team();
    b.resting.insert("claude".into(), (100, "rest".into()));
    b.resting.insert("codex".into(), (200, "rest".into()));
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 0.0;
    for now in [50, 100, 199] {
        let rows = report(&b, 2, now);
        let wait = rows[0].as_ref().unwrap();
        assert_eq!(
            (wait.reason, wait.executor.as_deref(), wait.until),
            (Reason::Cooldown, Some("codex"), Some(200))
        );
    }
    assert_eq!(
        report(&b, 2, 200)[0].as_ref().unwrap().reason,
        Reason::Ready
    );
    let q = b.spec.limits.quotas.get_mut("claude").unwrap();
    q.usd = 3.0;
    q.workers = 1;
    start(&mut b, "a");
    let rows = report(&b, 2, 50);
    assert_eq!(rows[1].as_ref().unwrap().until, Some(200));
}

#[test]
fn pinned_and_flexible_tickets_only_count_down_to_an_affordable_provider() {
    let mut b = team();
    b.automatic.remove("a"); // Only this ticket must stay with Claude.
    b.resting.insert("claude".into(), (100, "wait".into()));
    b.resting.insert("codex".into(), (200, "wait".into()));
    b.spec.limits.quotas.get_mut("claude").unwrap().usd = 0.0;
    b.spec.validate().unwrap();

    for now in [50, 100, 199] {
        let rows = report(&b, 4, now);
        let pinned = rows[0].as_ref().unwrap();
        assert_eq!(
            (pinned.reason, pinned.executor.as_deref(), pinned.until),
            (Reason::Quota, Some("claude"), None)
        );
        let flexible = rows[1].as_ref().unwrap();
        assert_eq!(
            (
                flexible.reason,
                flexible.executor.as_deref(),
                flexible.until
            ),
            (Reason::Cooldown, Some("codex"), Some(200))
        );
        assert_eq!(why_stuck(&b, now), Stuck::UsageLimit(200));
    }
    let starts = turns_to_start(&b, 4, 200);
    assert_eq!(starts.len(), 1);
    assert_eq!((starts[0].ticket, starts[0].route), (1, Some(1)));
    let rows = report(&b, 4, 200);
    assert_eq!(rows[0].as_ref().unwrap().reason, Reason::Quota);
    assert_eq!(rows[1].as_ref().unwrap().reason, Reason::Ready);
}

#[test]
fn a_shared_budget_shortfall_outlasts_both_service_cooldowns() {
    let mut b = team();
    b.automatic.remove("a");
    b.resting.insert("claude".into(), (200, "wait".into()));
    b.resting.insert("codex".into(), (100, "wait".into()));
    b.budget_usd = Some(0.1);
    for now in [50, 100, 200] {
        let rows = report(&b, 4, now);
        assert_eq!(reasons(&rows), [Some(Reason::Budget); 4]);
        assert!(rows
            .iter()
            .flatten()
            .all(|d| d.until.is_none() && d.executor.is_none()));
        assert_eq!(why_stuck(&b, now), Stuck::Budget);
    }
}

#[test]
fn a_provider_without_configured_quotas_still_has_seats_and_usage_limits() {
    let names: Vec<_> = (0..=most_workers("copilot"))
        .map(|n| format!("t{n}"))
        .collect();
    let rows: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), &[][..], name.as_str()))
        .collect();
    let mut b = board(&rows);
    b.spec.executor = "copilot".into();
    b.resting.insert("copilot".into(), (100, "rest".into()));
    b.resting.insert("claude".into(), (50, "unrelated".into()));
    let rows = report(&b, names.len(), 20);
    assert!(rows
        .iter()
        .flatten()
        .all(|d| d.until == Some(100) && d.executor.as_deref() == Some("copilot")));
    let rows = report(&b, names.len(), 100);
    let last = rows.last().unwrap().as_ref().unwrap();
    assert_eq!(
        (last.reason, last.executor.as_deref(), last.until),
        (Reason::ProviderCapacity, Some("copilot"), None)
    );
}
