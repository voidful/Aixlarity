use super::*;
use crate::goals::board::{tests::board, Board, Phase};
use crate::goals::journal::{Ask, Journal};
use crate::goals::view;
use serde_json::json;
use std::fs;
use std::io::Write;

struct Goal(Store);

impl Drop for Goal {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0.dir);
    }
}

fn asking() -> Goal {
    let store = Store {
        dir: std::env::temp_dir().join(format!("aixlarity-recap-{}", uuid::Uuid::new_v4())),
    };
    fs::create_dir(&store.dir).unwrap();
    let (mut journal, _) = Journal::open(&store.journal()).unwrap();
    let setup = board(&[("a", &[], "a")]);
    let step = setup.next_step(0);
    let events = [
        Event::Created {
            goal: "g".into(),
            workspace: "private-workspace".into(),
            spec: Box::new(setup.spec),
            base: "base".into(),
            untracked: vec![],
            left_out: vec![],
            submodules: vec![],
            rules: vec![],
        },
        Event::TurnStarted {
            step: step.clone(),
            base: "base".into(),
            session: "private-session".into(),
            deadline: 999,
            reserved_usd: 1.0,
        },
        Event::TurnEnded {
            step,
            models: Default::default(),
            outcome: TurnOutcome::Asked {
                ask: Ask {
                    call: "private-call".into(),
                    tool: "private-tool".into(),
                    action: "private-command".into(),
                    cause: "private-reason".into(),
                },
            },
            session_usd: 0.0,
            estimated: false,
        },
    ];
    for event in events {
        let mut record = journal.draft(event);
        record.at = 123; // Timestamps need not be unique.
        journal.write(&record).unwrap();
    }
    Goal(store)
}

#[test]
fn a_late_acknowledgment_leaves_newer_work_unread_and_never_answers_a_request() {
    let goal = asking();
    let store = &goal.0;
    let _writer = store.lock().unwrap().unwrap();
    let original = fs::read(store.journal()).unwrap();
    let records = store.read().unwrap();
    let mut board = Board::new(&records[0]).unwrap();
    assert_eq!(view::goal(&board, true, 123).sequence, 1);
    board.apply(&records[1]).unwrap();
    let shown = view::goal(&board, true, 123).sequence;
    assert_eq!(shown, 2);
    let recap = store.recap(shown).unwrap();
    assert_eq!(recap.after_at, None);
    assert_eq!(recap.through_at, 123);
    assert_eq!(recap.tickets[0].started, 1);
    assert_eq!(recap.tickets[0].asked, 0);
    assert_eq!(store.recap(shown).unwrap(), recap, "reading is passive");
    assert_eq!(store.mark_seen(shown).unwrap(), 2);
    let reopened = Store {
        dir: store.dir.clone(),
    };
    let next = reopened.recap(3).unwrap();
    assert_eq!(next.after, 2);
    assert_eq!(next.after_at, Some(123));
    assert_eq!(
        next.tickets,
        [TicketRecap {
            id: "a".into(),
            asked: 1,
            ..Default::default()
        }]
    );
    assert!(!serde_json::to_string(&next).unwrap().contains("private"));
    assert_eq!(reopened.mark_seen(3).unwrap(), 3);
    assert_eq!(reopened.mark_seen(1).unwrap(), 3);
    let stale = reopened.recap(2).unwrap();
    assert_eq!((stale.after, stale.through), (2, 2));
    assert!(stale.tickets.is_empty());
    assert_eq!(fs::read(store.journal()).unwrap(), original);
    assert!(store.commands().unwrap().is_empty());
    let replayed = Board::replay(&store.read().unwrap()).unwrap();
    assert_eq!(replayed.sequence, 3);
    assert!(matches!(replayed.tickets[0].phase, Phase::Asking(_)));
}

#[test]
fn partial_or_missing_records_are_not_acknowledged() {
    let goal = asking();
    let store = &goal.0;
    store.mark_seen(1).unwrap();
    let mut writer = File::options().append(true).open(store.journal()).unwrap();
    let fourth = Record {
        seq: 4,
        at: 100,
        event: Event::Opened,
    };
    writer
        .write_all(&serde_json::to_vec(&fourth).unwrap())
        .unwrap();
    for seq in [0, 4, u64::MAX] {
        assert!(store.recap(seq).is_err());
        assert!(store.mark_seen(seq).is_err());
    }
    assert_eq!(store.recap(3).unwrap().after, 1);
    writeln!(writer).unwrap();
    let next = store.recap(4).unwrap();
    assert_eq!((next.after_at, next.through_at), (Some(123), 100));
    assert_eq!(next.tickets[0].asked, 1);
    // Duplicate sequence. An earlier complete window can still be opened.
    writeln!(writer, "{}", serde_json::to_string(&fourth).unwrap()).unwrap();
    assert!(store.mark_seen(5).is_err());
    assert_eq!(store.recap(4).unwrap(), next);
}

#[test]
fn damaged_positions_do_not_hide_work_or_replace_the_bad_file() {
    let goal = asking();
    let store = &goal.0;
    let position = store.dir.join("seen.json");
    for invalid in [
        "not a number".to_string(),
        json!({"seq":2,"offset":1}).to_string(),
        json!({"seq":999,"offset":0}).to_string(),
    ] {
        fs::write(&position, &invalid).unwrap();
        assert!(store.recap(3).is_err());
        assert!(store.unread_progress(&store.read().unwrap()).is_err());
        assert!(store.mark_seen(3).is_err());
        assert_eq!(fs::read_to_string(&position).unwrap(), invalid);
    }
}

#[test]
fn concurrent_readers_and_writers_do_not_lose_the_furthest_position() {
    let goal = asking();
    let store = &goal.0;
    let other = asking();
    let (mut writer, _) = Journal::open(&store.journal()).unwrap();
    for _ in 4..=16 {
        writer.append(Event::Opened).unwrap();
    }
    std::thread::scope(|threads| {
        for seq in (1..=16).rev() {
            threads.spawn(move || {
                assert!(store.mark_seen(seq).unwrap() >= seq);
                assert!(store.recap(16).unwrap().after >= seq);
            });
        }
    });
    assert_eq!(store.recap(16).unwrap().after, 16);
    assert_eq!(other.0.recap(3).unwrap().after, 0);
}

#[test]
fn automatic_handoffs_show_up_even_if_the_new_agent_has_not_started() {
    let mut rows = BTreeMap::new();
    count(
        &mut rows,
        &Event::Routed {
            ticket: "a".into(),
            executor: "codex".into(),
        },
    )
    .unwrap();
    assert_eq!(rows["a"].reassigned, 1);
    assert_eq!(rows["a"].started, 0);
}

#[test]
fn guard_counts_only_typed_failures_without_copying_their_text_or_double_counting() {
    use crate::goals::journal::{Failure, Next};

    let owner = asking();
    let store = &owner.0;
    let step = board(&[("a", &[], "a")]).next_step(0);
    let failure = |cause| Failure {
        cause,
        detail: "private handoff was blocked".into(),
        next: Next::Fresh { hint: None },
        gave_up: true,
    };
    let review = |cause| Event::ReviewEnded {
        step: step.clone(),
        models: Default::default(),
        commit: "private commit".into(),
        outcome: ReviewOutcome::Failed {
            failure: failure(cause),
        },
        usd: 0.0,
        estimated: false,
    };
    let (mut writer, _) = Journal::open(&store.journal()).unwrap();
    for event in [
        review(Cause::ReviewIncomplete),
        Event::TurnEnded {
            step: step.clone(),
            models: Default::default(),
            outcome: TurnOutcome::Failed {
                failure: failure(Cause::ContextBlocked),
            },
            session_usd: 0.0,
            estimated: false,
        },
        Event::Checked {
            step: step.clone(),
            outcome: CheckOutcome::Failed {
                failure: failure(Cause::ContextBlocked),
            },
            evidence: Default::default(),
        },
        review(Cause::ContextBlocked),
        Event::Merged {
            step: step.clone(),
            outcome: MergeOutcome::Failed {
                failure: failure(Cause::ContextBlocked),
            },
            checks: vec![],
        },
        Event::Merged {
            step: step.clone(),
            outcome: MergeOutcome::Integrated {
                commit: "private result".into(),
            },
            checks: vec![],
        },
    ] {
        writer.append(event).unwrap();
    }
    let plain = store.recap(4).unwrap();
    assert_eq!(plain.tickets[0].withheld, 0);
    assert!(json!(plain.tickets[0]).get("withheld").is_none());
    let full = store.recap(9).unwrap();
    let ticket = &full.tickets[0];
    assert_eq!((ticket.failures, ticket.withheld), (5, 4));
    assert_eq!((ticket.incomplete, ticket.review_withheld), (2, 1));
    assert!(!serde_json::to_string(&full).unwrap().contains("private"));
    let records = store.read().unwrap();
    let summary = store.unread_progress(&records).unwrap().1;
    assert_eq!(summary, Unread::from_tickets(&full.tickets));
    assert_eq!(
        json!(summary),
        json!({
            "updated":1, "problems":1, "reviews":1, "integrated":1, "recovered":1, "withheld":1
        })
    );
    store.mark_seen(8).unwrap();
    let newer = store.unread_progress(&records).unwrap().1;
    assert_eq!(newer.integrated, 1);
    assert_eq!((newer.withheld, newer.recovered), (0, 0));
    assert!(json!(newer).get("withheld").is_none());
}

#[test]
fn progress_counts_recovery_once_and_only_in_the_unread_interval() {
    use crate::goals::journal::{Failure, Next};
    let owner = asking();
    let store = &owner.0;
    let initial = store.read().unwrap();
    assert_eq!(
        store.unread_progress(&initial[..1]).unwrap().1,
        Unread::default()
    );
    let step = board(&[("a", &[], "a")]).next_step(0);
    let (mut writer, _) = Journal::open(&store.journal()).unwrap();
    for outcome in [
        MergeOutcome::Failed {
            failure: Failure {
                cause: Cause::Conflict,
                detail: "private diff".into(),
                next: Next::Fresh { hint: None },
                gave_up: false,
            },
        },
        MergeOutcome::Failed {
            failure: Failure {
                cause: Cause::ChecksFailed,
                detail: "private failure".into(),
                next: Next::Fresh { hint: None },
                gave_up: false,
            },
        },
        MergeOutcome::Integrated {
            commit: "private commit".into(),
        },
    ] {
        let record = writer.draft(Event::Merged {
            step: step.clone(),
            outcome,
            checks: vec![],
        });
        writer.write(&record).unwrap();
    }
    let records = store.read().unwrap();
    let result = store.unread_progress(&records).unwrap().1;
    assert_eq!(
        result,
        Unread {
            updated: 1,
            problems: 1,
            recovered: 1,
            withheld: 0,
            integrated: 1,
            reviews: 0
        }
    );
    assert_eq!(
        result,
        Unread::from_tickets(&store.recap(6).unwrap().tickets)
    );
    assert_eq!(store.last_seen(), Some(0));
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({"updated":1,"problems":1,"recovered":1,"integrated":1,"reviews":0})
    );
    store.mark_seen(5).unwrap();
    assert_eq!(
        store.unread_progress(&initial).unwrap().1,
        Unread::default()
    );
    assert_eq!(
        store.unread_progress(&records).unwrap().1,
        Unread {
            updated: 1,
            integrated: 1,
            ..Unread::default()
        }
    );
    store.mark_seen(6).unwrap();
    assert_eq!(
        store.unread_progress(&records).unwrap().1,
        Unread::default()
    );
}

#[test]
fn interrupted_reviews_and_later_integration_belong_to_both_filters() {
    let tickets = [
        TicketRecap {
            id: "a".into(),
            interrupted: 2,
            review_interrupted: 1,
            approved: 1,
            integrated: true,
            ..Default::default()
        },
        TicketRecap {
            id: "b".into(),
            failures: 3,
            rejected: 2,
            ..Default::default()
        },
        TicketRecap {
            id: "c".into(),
            asked: 2,
            ..Default::default()
        },
    ];
    assert_eq!(
        Unread::from_tickets(&tickets),
        Unread {
            updated: 3,
            problems: 2,
            recovered: 1,
            withheld: 0,
            reviews: 2,
            integrated: 1
        }
    );
}
