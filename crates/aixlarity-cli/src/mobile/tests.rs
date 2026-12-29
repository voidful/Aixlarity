use super::*;
use aixlarity_core::goals::journal::Step;
use serde_json::json;

fn board() -> Board {
    let created: Record = serde_json::from_value(json!({
        "seq": 1, "at": 2000, "event": {
            "type":"created", "goal":"private-goal", "workspace":"private-repo",
            "spec":{"executor":"fake", "title":"private-title", "tickets":[{
                "id":"private-ticket", "title":"private-work", "instructions":"write report private-text",
                "mandate":{"write":["report"]}, "checks":[{"name":"private-check","run":"test -s report"}]
            }]}, "base":"private-commit", "untracked":[], "left_out":[]
        }
    })).unwrap();
    Board::new(&created).unwrap()
}

fn request(action: &str) -> Request {
    Request {
        id: Uuid::new_v4().to_string(),
        action: action.into(),
        sequence: 10,
        expires_at: 100,
    }
}

#[test]
fn codes_and_ids_are_strict() {
    assert_eq!(pairing_code("abc-23 45-xyz\r\n").unwrap(), "ABC2345XYZ");
    for invalid in [
        "A2345678",
        "ABCDE01234",
        "ABCDE12345",
        "ABCDE02345",
        "ABCDEFGHIJK",
        "123456789!",
        "12345678é",
        "12345\n67890",
    ] {
        assert!(pairing_code(invalid).is_err());
    }
    assert!(uuid(&request("pause").id).is_ok());
    for invalid in ["../path", "", "00000000-0000-0000-0000-000000000000"] {
        assert!(uuid(invalid).is_err());
    }
}

#[test]
fn require_both_the_shared_and_the_current_revision_and_an_unexpired_command() {
    let r = request("pause");
    assert!(!r.stale(10, 10, 99_999));
    assert!(r.stale(10, 10, 100_000));
    assert!(r.stale(10, 11, 99_999));
    assert!(r.stale(9, 10, 99_999));
}

fn advance(board: &mut Board, event: Event) -> Record {
    let record = Record {
        seq: board.sequence + 1,
        at: board.updated_at + 1,
        event,
    };
    board.apply(&record).unwrap();
    record
}

fn mode(mode: Mode, id: &str) -> Event {
    Event::Mode {
        mode,
        command: Some(id.into()),
        reason: None,
    }
}

#[test]
fn progress_updates_counters_without_revoking_a_stop_for_the_same_run() {
    let mut b = board();
    let shared = advance(&mut b, mode(Mode::Running, "start")).seq;
    let step = Step {
        ticket: "private-ticket".into(),
        attempt: 1,
        turn: 1,
    };
    advance(
        &mut b,
        Event::TurnStarted {
            step,
            base: "private-commit".into(),
            session: "private-session".into(),
            deadline: 12_000,
            reserved_usd: 1.0,
        },
    );
    let v = view::goal(&b, true, b.updated_at);
    let next = Status::snapshot(&b, &v, b.updated_at);
    assert!(v.sequence > shared);
    assert_eq!((next.working, next.sequence), (1, shared));
    for action in ["pause", "drain"] {
        let mut r = request(action);
        r.sequence = shared;
        assert!(!r.stale(next.sequence, b.control_sequence, 3_000));
        assert!(r.mode(&v, true, false).is_some());
    }
    // Every user decision, limit and change of runner cuts this window short.
    for event in [
        Event::Opened,
        mode(Mode::Running, "continue"),
        mode(Mode::Draining, "finish"),
        Event::Workers {
            command: "local".into(),
            count: 3,
            exactly: true,
        },
        Event::Budget {
            command: "spending".into(),
            usd: 10.,
        },
        Event::UsageLimit {
            executor: None,
            until: 90_000,
            reason: "wait".into(),
        },
        Event::Said {
            command: "instruction".into(),
            tickets: vec![],
            text: "look first".into(),
        },
    ] {
        let mut changed = b.clone();
        advance(&mut changed, event);
        assert_eq!(changed.control_sequence, changed.sequence);
    }
    advance(&mut b, mode(Mode::Paused, "stop"));
    assert_eq!(b.control_sequence, b.sequence);
    // A late automatic update cannot silently change a resume's snapshot.
    advance(
        &mut b,
        Event::Availability {
            executor: "fake".into(),
            window: aixlarity_core::goals::allocation::Window {
                percent_left: 30.0,
                until: 90_000,
            },
        },
    );
    assert_eq!(b.control_sequence, b.sequence);
}

#[test]
fn pause_needs_its_own_receipt_even_if_the_desktop_also_paused() {
    let mut b = board();
    let local = advance(&mut b, mode(Mode::Paused, "desktop"));
    assert_eq!(
        pause_receipt(std::slice::from_ref(&local), "phone", Mode::Paused),
        None
    );
    let denied = advance(
        &mut b,
        Event::Refused {
            command: "phone".into(),
            why: "stale".into(),
        },
    );
    assert_eq!(
        pause_receipt(&[local, denied], "phone", Mode::Paused),
        Some(Outcome::Stale)
    );
    let drain = advance(&mut b, mode(Mode::Draining, "phone"));
    let paused = advance(
        &mut b,
        Event::Mode {
            mode: Mode::Paused,
            command: None,
            reason: None,
        },
    );
    assert_eq!(
        pause_receipt(&[drain, paused], "phone", Mode::Draining),
        Some(Outcome::Applied)
    );
}

#[test]
fn three_controls_only_and_no_untyped_command_fields() {
    let mut view = view::goal(&board(), false, 0);
    for state in [
        State::Draft,
        State::Planning,
        State::Running,
        State::Finishing,
        State::Stopping,
        State::NeedsYou,
        State::Interrupted,
        State::Paused,
        State::Stopped,
        State::Finished,
        State::Accepted,
    ] {
        view.state = state;
        for running in [false, true] {
            view.running = running;
            for pro in [false, true] {
                for opt_in in [false, true] {
                    let mode = |action| request(action).mode(&view, pro, opt_in);
                    assert_eq!(
                        mode("pause"),
                        (pro && running
                            && matches!(
                                state,
                                State::Running | State::Finishing | State::NeedsYou
                            ))
                        .then_some(Mode::Paused)
                    );
                    assert_eq!(
                        mode("drain"),
                        (running && pro && state == State::Running).then_some(Mode::Draining)
                    );
                    assert_eq!(
                        mode("resume"),
                        (!running && pro && opt_in && state == State::Paused)
                            .then_some(Mode::Running)
                    );
                    for action in [
                        "",
                        "approve",
                        "accept",
                        "run",
                        "stop",
                        "push",
                        "goals/command",
                        "resume ",
                    ] {
                        assert_eq!(mode(action), None);
                    }
                }
            }
        }
    }
    assert!(serde_json::from_value::<Request>(json!({
        "id":request("pause").id,"action":"pause","sequence":1,"expiresAt":5,
        "command":{"do":"answer","allowed":true}
    }))
    .is_err());
}

#[test]
fn private_fields_are_never_part_of_the_status() {
    let board = board();
    let view = view::goal(&board, false, 0);
    let workers = view.workers;
    assert_eq!(
        serde_json::to_value(Status::snapshot(&board, &view, 0)).unwrap(),
        json!({
            "sequence":1,"state":"draft","running":false,"total":1,"integrated":0,
            "working":0,"waiting":1,"blocked":0,"needs":0,"workers":workers,
            "spentUsd":0.0,"budgetUsd":null,"dispatch":{"ready":1}
        })
    );
}

#[test]
fn remote_resume_cannot_override_a_local_safety_decision() {
    let mut board = board();
    board.mode = Mode::Paused;
    let allowed = |board: &Board| safe_to_resume(board, &view::goal(board, false, 10), 10);
    assert!(allowed(&board));
    board.mode_reason = Some("local error".into());
    assert!(!allowed(&board));
    board.mode_reason = None;
    board.resting.insert("fake".into(), (11, "cooldown".into()));
    assert!(!allowed(&board));
    board.resting.clear();
    board.budget_usd = Some(0.0);
    assert!(!allowed(&board));
    board.budget_usd = None;
    board.tickets[0].held = true;
    assert!(!allowed(&board));
    board.tickets[0].held = false;
    board.spec.allow_unsandboxed_checks = true;
    assert!(!allowed(&board));
}
