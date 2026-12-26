use super::*;
use aixlarity_core::goals::journal::Record;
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
    assert_eq!(pairing_code("abc-12 34-xyz\r\n").unwrap(), "ABC1234XYZ");
    for invalid in [
        "A2345678",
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
                        (running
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
