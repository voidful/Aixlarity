//! Checks that cannot work must not cost one try after the other.

use super::tests::{within, world, World};
use super::*;
use crate::goals::journal::Without;
use crate::goals::spec::Edit;
use serde_json::json;

fn change_check(engine: &Engine, run: &str) -> Command {
    let mut ticket = engine.board().spec.tickets[0].clone();
    ticket.checks[0].run = run.into();
    Command::Edit {
        edit: Box::new(Edit {
            change: vec![ticket],
            ..Edit::default()
        }),
    }
}

fn detail(engine: &Engine) -> String {
    let failure = engine.board().tickets[0].last_failure.clone();
    failure.unwrap().to_string()
}

#[tokio::test]
async fn nobody_begins_what_cannot_be_judged_here() {
    let world = world(
        json!({}),
        &[
            (
                "a",
                &[],
                "a",
                "cost 1\nwrite a/x 1",
                "no-such-program --all",
            ),
            ("b", &[], "b", "write b/x 1", "python3 -c 1 && test -f b/x"),
        ],
    )
    .await;
    let (mut engine, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Waiting(Stuck::NeedsYou));
    assert_eq!(world.failures(), [Cause::NoProgram]);
    let said = detail(&engine);
    assert!(said.contains("needs `no-such-program`"), "{said}");
    assert!(said.contains("No agent was started"), "{said}");
    let board = engine.board();
    assert_eq!(board.tickets[0].spent_usd(), 0.0);
    assert!(board.tickets[1].is_integrated(), "others went on");
    assert!(!board.tickets[0].can_be_judged_again(), "there is no work");

    // The same agent script as if nothing had happened.
    world.tell(change_check(&engine, "test -f a/x"));
    world.tell(Command::Retry {
        tickets: vec!["a".into()],
        fresh: false,
        note: None,
    });
    assert_eq!(within(engine.run()).await, Outcome::Done);
    assert_eq!(world.failures().len(), 1);
}

#[tokio::test]
async fn a_module_that_a_ticket_could_make_is_not_missed() {
    // The first cannot be there yet, and the other one never will be.
    let world = world(
        json!({"limits": {"tries": 1}}),
        &[
            (
                "a",
                &[],
                "made_here",
                "write made_here/__main__.py pass",
                "python3 -m made_here",
            ),
            ("b", &[], "b", "write b/x 1", "python3 -m never_made"),
        ],
    )
    .await;
    let (engine, _) = world.start().await;
    assert!(
        engine.board().tickets[0].is_integrated(),
        "{}",
        world.story()
    );
    assert_eq!(world.failures(), [Cause::NoProgram]);
}

/// How the failed checks went without the change, in order.
fn comparisons(world: &World) -> Vec<Option<Without>> {
    let events = world.events();
    let checks = events.iter().filter_map(|record| match &record.event {
        Event::Checked { evidence, .. } => Some(&evidence.checks),
        _ => None,
    });
    checks
        .flatten()
        .filter(|check| !check.passed)
        .map(|check| check.without)
        .collect()
}

#[tokio::test]
async fn a_check_that_never_sees_the_work_stops_the_second_time() {
    let flag = std::env::temp_dir().join(format!("flag-{}", uuid::Uuid::new_v4()));
    let check = format!(
        "test -f {} || {{ echo \"no server, asked $$ times\"; exit 1; }}",
        flag.display()
    );
    let script = "write a/x 1\n[2] write a/x 2\n[3] write a/x 3\n[4] write a/x 4";
    let world = world(
        json!({"limits": {"tries": 5}}),
        &[("a", &[], "a", script, &check)],
    )
    .await;
    let (mut engine, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Waiting(Stuck::NeedsYou));
    assert_eq!(comparisons(&world), [Some(Without::Same); 2]);
    assert_eq!(engine.board().tickets[0].turn, 2, "three tries are left");
    let said = detail(&engine);
    assert!(said.contains("says the same without the change"), "{said}");
    assert!(said.contains("Perhaps they cannot work here"), "{said}");

    // The user starts the server. No agent has to work for that.
    let recheck = || Command::Recheck {
        tickets: vec!["a".into()],
    };
    world.tell(recheck());
    within(engine.run()).await;
    assert_eq!(engine.board().tickets[0].turn, 2, "still not there");
    assert!(engine.board().tickets[0].can_be_judged_again());
    std::fs::write(&flag, "").unwrap();
    world.tell(recheck());
    assert_eq!(within(engine.run()).await, Outcome::Done);
    assert_eq!(engine.board().tickets[0].turn, 2);
    assert_eq!(world.file("a/x"), "2");
    std::fs::remove_file(flag).unwrap();

    let refused = recheck().fit(engine.board());
    assert!(refused.is_err(), "it is integrated");
}

#[tokio::test]
async fn a_check_that_answers_to_the_work_gets_every_try() {
    let world = world(
        json!({"limits": {"tries": 3}}),
        &[
            (
                "broke",
                &[],
                "a",
                "write a/x bad\n[2] write a/x worse\n[3] write a/x good",
                "if grep -qs -e bad -e worse a/x; then echo broken; exit 1; fi",
            ),
            (
                "silent",
                &[],
                "b",
                "write b/x 1\n[2] write b/x 2\n[3] write b/x 3",
                "grep -q 3 b/x",
            ),
        ],
    )
    .await;
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let mut seen = comparisons(&world);
    seen.sort_by_key(|without| without.is_none());
    let passed = Some(Without::Passed);
    assert_eq!(seen, [passed, passed, None, None]);
}
