//! A user who changes their mind, talks, and asks for more while agents work.

use super::tests::{within, world, World};
use super::*;
use crate::goals::board::{Request, Stage, Ticket};
use crate::goals::fake::FakeExecutor;
use crate::goals::spec::{Edit, TicketSpec};
use serde_json::{json, Value};

impl World {
    fn now(&self) -> Board {
        Board::replay(&self.events()).unwrap()
    }

    /// Wait like somebody who watches from another process.
    async fn until(&self, what: &str, reached: impl Fn(&Board) -> bool) {
        for _ in 0..2_000 {
            if reached(&self.now()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        panic!("never happened: {what}\n{}", self.story());
    }

    async fn until_stage(&self, ticket: &str, stage: Stage) {
        let reached = |board: &Board| board.ticket(ticket).phase.stage() == stage;
        self.until(&format!("{ticket} is {stage:?}"), reached).await;
    }

    /// Work on the goal while the user does something.
    async fn work(&self, user: impl Future<Output = ()>) -> (Engine, Outcome) {
        self.work_with(Arc::new(FakeExecutor), user).await
    }

    async fn work_with(
        &self,
        executor: Arc<dyn Executor>,
        user: impl Future<Output = ()>,
    ) -> (Engine, Outcome) {
        self.tell(Command::Mode {
            mode: Mode::Running,
        });
        let mut engine = self.open_with(executor).await;
        let (outcome, ()) = tokio::join!(within(engine.run()), user);
        (engine, outcome)
    }

    fn turns(&self, ticket: &str) -> usize {
        let started = |record: &&crate::goals::journal::Record| matches!(&record.event, Event::TurnStarted { step, .. } if step.ticket == ticket);
        self.events().iter().filter(started).count()
    }

    /// Tickets in the order in which agents started on them.
    fn order(&self) -> Vec<String> {
        let started = |record: &crate::goals::journal::Record| match &record.event {
            Event::TurnStarted { step, .. } => Some(step.ticket.clone()),
            _ => None,
        };
        self.events().iter().filter_map(started).collect()
    }
}

impl Board {
    fn ticket(&self, name: &str) -> &Ticket {
        &self.tickets[self.position(name).unwrap()]
    }
}

fn ticket(
    id: &str,
    depends_on: &[&str],
    write: &str,
    instructions: &str,
    check: &str,
) -> TicketSpec {
    let value: Value = json!({
        "id": id, "title": format!("Ticket {id}"), "instructions": instructions,
        "depends_on": depends_on, "mandate": {"write": [write]},
        "checks": [{"name": "check", "run": check, "timeout_seconds": 60}],
    });
    serde_json::from_value(value).unwrap()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn add(tickets: Vec<TicketSpec>) -> Command {
    let edit = Edit {
        add: tickets,
        ..Edit::default()
    };
    Command::Edit {
        edit: Box::new(edit),
    }
}

fn change(ticket: TicketSpec) -> Command {
    let edit = Edit {
        change: vec![ticket],
        ..Edit::default()
    };
    Command::Edit {
        edit: Box::new(edit),
    }
}

fn remove(tickets: &[&str]) -> Command {
    let edit = Edit {
        remove: names(tickets),
        ..Edit::default()
    };
    Command::Edit {
        edit: Box::new(edit),
    }
}

fn hold(tickets: &[&str], on: bool) -> Command {
    let tickets = names(tickets);
    Command::Hold { tickets, on }
}

fn say(tickets: &[&str], text: &str) -> Command {
    let (tickets, text) = (names(tickets), text.to_string());
    Command::Say { tickets, text }
}

fn request(text: &str) -> Command {
    Command::Request {
        text: text.to_string(),
        about: Vec::new(),
    }
}

#[tokio::test]
async fn a_ticket_can_join_while_others_are_at_work() {
    let rows = [
        ("first", &[][..], "a", "write a/x 1", "test -f a/x"),
        ("slow", &[][..], "b", "hang\nwrite b/x 1", "test -f b/x"),
    ];
    let world = world(json!({}), &rows).await;
    let (_, outcome) = world
        .work(async {
            world.until_stage("first", Stage::Integrated).await;
            world.until_stage("slow", Stage::Working).await;
            // It builds on work that is done, and on work that is not.
            let check = "grep -q 1 a/x && grep -q 1 b/x && grep -q 1 c/x";
            let late = ticket("late", &["first", "slow"], "c", "write c/x 1", check);
            world.tell(add(vec![late]));
            world
                .until("it is on the list", |board| board.tickets.len() == 3)
                .await;
            world.tell(say(&["slow"], "go on"));
            world.tell(say(&["slow"], "write b/y 1"));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.file("c/x"), "1");
    assert_eq!(world.failures(), []);
}

#[tokio::test]
async fn two_editors_cannot_overwrite_and_restart_each_others_work() {
    let rows = [("a", &[][..], "a", "write a/half old\nhang", "test -f a/x")];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("a", Stage::Working).await;
            let observed = world.now().version(0);
            let revise = |instructions| Command::Revise {
                versions: vec![observed.clone()],
                changes: vec![ticket(
                    "a",
                    &[],
                    "a",
                    instructions,
                    "test ! -f a/half && grep -q new a/x",
                )],
                restart: true,
            };
            world.tell(revise("write a/x new"));
            world.tell(revise("write a/x stale"));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let events = world.events();
    assert_eq!(
        events
            .iter()
            .filter(|r| matches!(r.event, Event::RevisedAndRestarted { .. }))
            .count(),
        1
    );
    assert!(!events
        .iter()
        .any(|r| matches!(r.event, Event::Retried { .. } | Event::Edited { .. })));
    assert!(events
        .iter()
        .any(|r| matches!(&r.event, Event::Refused { why, .. } if why.contains("changed"))));
    assert_eq!(engine.board().ticket("a").attempt, 2);
    assert_eq!(world.file("a/x"), "new");
}

#[tokio::test]
async fn an_agent_never_goes_on_with_a_ticket_that_changed() {
    let rows = [(
        "a",
        &[][..],
        "a",
        "cost 0.3\nwrite a/x old\nhang",
        "grep -q new a/x",
    )];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("a", Stage::Working).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            world.tell(change(ticket(
                "a",
                &[],
                "a",
                "cost 0.2\nwrite a/x new",
                "grep -q new a/x",
            )));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.file("a/x"), "new");
    assert_eq!(world.turns("a"), 2);
    assert_eq!(world.failures(), [], "nobody did anything wrong");
    let spent = engine.board().spent_usd();
    assert!((spent - 0.5).abs() < 1e-9, "both cost money: {spent}");
}

#[tokio::test]
async fn new_checks_judge_the_work_that_is_there() {
    let rows = [("a", &[][..], "a", "write a/x 1", "test -f a/never")];
    let world = world(json!({"limits": {"tries": 1}}), &rows).await;
    let (engine, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Waiting(Stuck::NeedsYou));
    drop(engine);
    world.tell(change(ticket("a", &[], "a", "write a/x 1", "test -f a/x")));
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.turns("a"), 1, "no agent was needed");
}

#[tokio::test]
async fn a_new_dependency_means_a_new_start() {
    let rows = [
        ("base", &[][..], "b", "write b/x 1", "test -f b/x"),
        ("a", &[][..], "a", "write a/half 1\nhang", "true"),
    ];
    let world = world(json!({"limits": {"workers": 2}}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("base", Stage::Integrated).await;
            world.until_stage("a", Stage::Working).await;
            let check = "test -f a/x && test -f b/x && test ! -e a/half";
            world.tell(change(ticket("a", &["base"], "a", "write a/x 1", check)));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(engine.board().ticket("a").attempt, 2);
    assert_eq!(world.failures(), []);
}

#[tokio::test]
async fn what_is_removed_is_neither_done_nor_missed() {
    let rows = [
        (
            "keep",
            &[][..],
            "a",
            "sleep 1500\nwrite a/x 1",
            "test -f a/x",
        ),
        ("drop", &[][..], "b", "write b/x 1\nhang", "test -f b/x"),
        ("behind", &["drop"][..], "c", "write c/x 1", "test -f c/x"),
    ];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("drop", Stage::Working).await;
            // Somebody still waits for it.
            world.tell(remove(&["drop"]));
            world
                .until("it says no", |board| board.refused.is_some())
                .await;
            world.tell(remove(&["drop", "behind"]));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let why = engine.board().refused.clone().unwrap().1;
    assert!(why.contains("'behind'") && why.contains("removed"), "{why}");
    let files = world.git(&["ls-tree", "-r", "--name-only", "integration"]);
    assert!(files.contains("a/x") && !files.contains("b/x"), "{files}");
    drop(engine);

    // Undo: it comes back, and no folder is used twice.
    world.tell(add(vec![ticket(
        "drop",
        &[],
        "b",
        "write b/x 2",
        "test -f b/x",
    )]));
    let (engine, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let back = engine.board().ticket("drop");
    assert_eq!((back.attempt, engine.board().tickets.len()), (2, 3));
    assert_eq!(world.file("b/x"), "2");

    // A replacement can reuse the ID. Keep the folder counter but don't
    // attribute the removed author's work to a different assignment.
    use crate::goals::explain::report;
    let records = world.events();
    let end = records
        .iter()
        .rposition(|r| matches!(r.event, Event::Edited { .. }))
        .unwrap();
    let pending = report(&records[..=end], false, 0, Some("drop")).unwrap();
    let row = &pending.tickets[0];
    assert!(row.author.is_none() && row.files.is_empty());
    assert_eq!(row.history.started, 0);
    let after = report(&records, false, 0, Some("drop")).unwrap();
    assert!(after.complete);
    assert_eq!(after.tickets[0].history.started, 1);
}

#[tokio::test]
async fn on_hold_means_nothing_moves_until_it_is_let_go() {
    let rows = [
        (
            "work",
            &[][..],
            "a",
            "write a/x 1\nsleep 2500",
            "test -f a/x",
        ),
        ("merge", &[][..], "b", "write b/x 1", "test -f b/x"),
        (
            "other",
            &[][..],
            "c",
            "sleep 2000\nwrite c/x 1",
            "test -f c/x",
        ),
    ];
    let slow = json!([{"name": "together", "run": "sleep 2"}]);
    let world = world(json!({ "integration_checks": slow }), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("work", Stage::Working).await;
            world.tell(hold(&["work"], true));
            world.until_stage("merge", Stage::Verified).await;
            world.tell(hold(&["merge"], true));
        })
        .await;
    assert_eq!(outcome, Outcome::Waiting(Stuck::NeedsYou));
    let board = engine.board();
    assert_eq!(board.ticket("other").phase.stage(), Stage::Integrated);
    assert_eq!(board.ticket("work").phase.stage(), Stage::Waiting);
    // The merge was running already, but its result does not count.
    assert_eq!(board.ticket("merge").phase.stage(), Stage::Verified);
    assert!(!world.git(&["ls-tree", "-r", "integration"]).contains("b/x"));
    drop(engine);

    world.tell(hold(&["work", "merge"], false));
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.turns("merge"), 1);
    assert_eq!(world.failures(), []);
}

#[tokio::test]
async fn the_user_decides_what_comes_first() {
    let rows = [
        ("a", &[][..], "a", "write a/x 1", "true"),
        ("b", &[][..], "b", "write b/x 1", "true"),
        ("c", &[][..], "c", "write c/x 1", "true"),
        ("d", &["c"][..], "d", "write d/x 1", "true"),
    ];
    let world = world(json!({"limits": {"workers": 1}}), &rows).await;
    let (tickets, on) = (names(&["d", "b"]), true);
    world.tell(Command::First { tickets, on });
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done);
    // `d` cannot start without `c`, so `c` is in a hurry as well.
    let order = world.order();
    assert_eq!(order[..2], ["c", "b"], "{order:?}");
}

#[tokio::test]
async fn an_agent_hears_the_user_while_it_works() {
    let rows = [("a", &[][..], "a", "write a/x 1\nhang", "grep -q please a/y")];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("a", Stage::Working).await;
            world.tell(say(&["a"], "One more thing:\nwrite a/y please"));
            let heard = |board: &Board| {
                !board.ticket("a").notes.is_empty() && !board.ticket("a").has_unread()
            };
            world.until("it was read", heard).await;
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.turns("a"), 1, "it was not interrupted for that");
    assert_eq!(engine.board().ticket("a").attempt, 1);
}

#[tokio::test]
async fn a_broadcast_has_distinct_receipts_for_running_and_future_tickets_on_replay() {
    use crate::goals::view::{deliveries, Delivery};

    // FakeExecutor interprets "cost" as a script instruction. Neither
    // ticket includes one initially. The exact sum independently verifies
    // both the live mailbox and the standing guidance in the next prompt.
    let rows = [
        ("first", &[][..], "a", "write a/x 1\nhang", "test -f a/x"),
        ("later", &["first"][..], "b", "write b/y 2", "test -f b/y"),
    ];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("first", Stage::Working).await;
            world.tell(say(&[], "One more thing:\ncost 0.125"));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let replay = world.now();
    for board in [engine.board(), &replay] {
        let report = deliveries(board, None);
        assert_eq!(report.messages.len(), 1);
        assert!(report.messages[0].everyone);
        assert_eq!(report.recipients.len(), 2);
        assert_eq!(report.recipients[0].ticket, "first");
        assert_eq!(report.recipients[0].delivery, Delivery::Received);
        assert_eq!(report.recipients[1].ticket, "later");
        assert_eq!(report.recipients[1].delivery, Delivery::AtStart);
        assert_eq!(board.spent_usd(), 0.25);
    }
}

/// Agents need more or less time to stop, depending on what they are doing.
struct Unhurried;

#[async_trait::async_trait]
impl Executor for Unhurried {
    fn id(&self) -> &'static str {
        "unhurried"
    }
    fn max_workers(&self) -> usize {
        8
    }
    fn survives_restart(&self) -> bool {
        false
    }
    async fn ready(&self) -> Result<String, crate::goals::executor::Obstacle> {
        Ok(String::new())
    }
    fn restrictions(&self) -> Option<String> {
        None
    }
    async fn run_turn(&self, turn: Turn, stop: watch::Receiver<bool>) -> Report {
        let is_slow = turn.step.ticket == "slow";
        let report = FakeExecutor.run_turn(turn, stop).await;
        if is_slow && report.end == End::Interrupted {
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
        report
    }
}

/// Otherwise a command for several tickets is never obeyed: whoever stops first
/// is sent back to work, is in the way again, and so on.
#[tokio::test]
async fn nobody_is_sent_back_to_work_while_a_command_waits() {
    let rows = [
        (
            "quick",
            &[][..],
            "a",
            "sleep 2000\nwrite a/x 1",
            "test -f a/x",
        ),
        (
            "slow",
            &[][..],
            "b",
            "sleep 2000\nwrite b/x 1",
            "test -f b/x",
        ),
        ("later", &["quick"][..], "c", "write c/x 1", "test -f c/x"),
    ];
    let world = world(json!({}), &rows).await;
    let (_, outcome) = world
        .work_with(Arc::new(Unhurried), async {
            world.until_stage("quick", Stage::Working).await;
            world.until_stage("slow", Stage::Working).await;
            world.tell(hold(&["quick", "slow"], true));
        })
        .await;
    assert_eq!(outcome, Outcome::Waiting(Stuck::NeedsYou));
    assert!(world.now().ticket("quick").held && world.now().ticket("slow").held);
    assert_eq!((world.turns("quick"), world.turns("slow")), (1, 1));

    world.tell(hold(&["quick", "slow"], false));
    let (_, outcome) = world.work(async {}).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!((world.turns("quick"), world.turns("slow")), (2, 2));
}

#[tokio::test]
async fn words_reach_every_ticket_wherever_it_stands() {
    let rows = [
        // Has handed in, and its checks take a while.
        (
            "done",
            &[][..],
            "a",
            "write a/x 1",
            "sleep 1.5; test -f a/x",
        ),
        ("working", &[][..], "b", "hang", "test -f b/x"),
        ("later", &["done"][..], "c", "write c/x 1", "test -f c/x"),
    ];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("done", Stage::Claimed).await;
            world.until_stage("working", Stage::Working).await;
            world.tell(say(&["done"], "write a/y more"));
            world.tell(say(&["working"], "write b/x 1"));
            world.tell(say(&["later"], "write c/y more"));
            world.tell(say(&[], "write notes-everyone x"));
        })
        .await;
    // What everyone was told is outside of every scope, so it is put back. That
    // proves that everybody has read it.
    let trespassed = world.failures();
    assert_eq!(trespassed, [Cause::OutOfScope; 3], "{}", world.story());
    assert_eq!(outcome, Outcome::Done);
    for (file, content) in [("a/y", "more"), ("b/x", "1"), ("c/y", "more")] {
        assert_eq!(world.file(file), content);
    }
    let board = engine.board();
    assert!(board.tickets.iter().all(|ticket| !ticket.has_unread()));
    let reopened =
        |record: &&crate::goals::journal::Record| matches!(record.event, Event::Reopened { .. });
    assert!(world.events().iter().filter(reopened).count() >= 1);
}

#[tokio::test]
async fn whoever_heard_what_the_user_takes_back_hears_that_too() {
    let check = "sleep 1.5; test -f a/x";
    let rows = [
        ("a", &[][..], "a", "write a/x 1\nhang", check),
        ("b", &["a"][..], "b", "write b/x 1", "test -f b/x"),
    ];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("a", Stage::Working).await;
            world.tell(say(&[], "write a/y 1"));
            world.until_stage("a", Stage::Claimed).await;
            let note = world.now().guidance[0].id;
            world.tell(Command::Unsay { note });
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.turns("a"), 2, "it had handed in, and went on");
    // `b` may not write there, so it would have failed if it had been told.
    assert_eq!(world.failures(), []);
    assert!(engine.board().guidance.is_empty());
}

#[tokio::test]
async fn starting_over_forgets_the_work_but_not_the_words() {
    let rows = [(
        "a",
        &[][..],
        "a",
        "write a/half 1\nhang",
        "test ! -e a/half; test -f a/x",
    )];
    let world = world(json!({}), &rows).await;
    let (engine, outcome) = world
        .work(async {
            world.until_stage("a", Stage::Working).await;
            world.tell(change(ticket(
                "a",
                &[],
                "a",
                "[again] write a/x 1",
                "test ! -e a/half && test -f a/x",
            )));
            world
                .until("it began anew", |board| board.ticket("a").attempt == 2)
                .await;
            world.tell(Command::Retry {
                tickets: names(&["a"]),
                fresh: true,
                note: Some("write a/y 1".into()),
            });
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert!(engine.board().ticket("a").attempt >= 2);
}

#[tokio::test]
async fn words_become_tickets_and_a_draft_waits_for_its_start() {
    let world = world(json!({}), &[]).await;
    world.tell(request("Write a guide\nWrite an index"));
    let mut engine = world.open().await;
    assert_eq!(within(engine.run()).await, Outcome::Paused);
    let board = engine.board();
    assert_eq!(board.mode, Mode::Draft);
    assert_eq!(board.tickets.len(), 2, "{:?}", board.request);
    assert_eq!(board.spec.title, "Write a guide");
    assert!(board.tickets.iter().all(|ticket| ticket.attempt == 0));
    assert!(matches!(
        board.request.as_ref().unwrap().state,
        Planning::Adopted { .. }
    ));
    // The copy that the planner read is gone.
    let trees = fs::read_dir(world.store.dir.join("trees")).unwrap();
    assert_eq!(trees.count(), 0);
    drop(engine);

    // More work does not rename the goal.
    world.tell(request("Write a glossary"));
    let mut engine = world.open().await;
    within(engine.run()).await;
    assert_eq!(engine.board().tickets.len(), 3);
    assert_eq!(engine.board().spec.title, "Write a guide");
    drop(engine);
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
}

fn plan(tickets: Value) -> Value {
    json!({"title": "Plan", "note": "", "add": tickets, "change": [], "remove": []})
}

fn draft(id: &str, depends_on: &[&str]) -> Value {
    json!({
        "id": id, "title": id, "instructions": format!("write {id}/x 1"),
        "depends_on": depends_on, "write": [id],
        "checks": [{"name": "there", "run": format!("test -f {id}/x")}],
    })
}

#[tokio::test]
async fn a_plan_that_does_not_work_goes_back_to_its_author() {
    let world = world(json!({}), &[]).await;
    let (wrong, right) = (
        plan(json!([draft("a", &["nobody"])])),
        plan(json!([draft("a", &[]), draft("b", &["a"])])),
    );
    let text = format!("cost 0.2\n[1] answer {wrong}\n[2] answer {right}");
    world.tell(request(&text));
    let mut engine = world.open().await;
    within(engine.run()).await;
    let board = engine.board();
    assert_eq!(board.tickets.len(), 2, "{:?}", board.request);
    assert!(board.planning_usd > 0.0);
    drop(engine);

    // Again and again something that cannot be used.
    world.tell(request(&format!(
        "answer {}",
        plan(json!([draft("a", &[])]))
    )));
    let mut engine = world.open().await;
    within(engine.run()).await;
    let state = &engine.board().request.as_ref().unwrap().state;
    let Planning::Failed { why } = state else {
        panic!("{state:?}");
    };
    assert!(why.contains("already a ticket 'a'"), "{why}");
    assert_eq!(engine.board().tickets.len(), 2, "nothing was taken from it");
}

#[tokio::test]
async fn a_plan_whose_checks_cannot_run_here_goes_back_too() {
    let world = world(json!({}), &[]).await;
    let mut lacking = draft("a", &[]);
    lacking["checks"][0]["run"] = json!("no-such-program a/x");
    let (wrong, right) = (
        plan(json!([lacking.clone()])),
        plan(json!([draft("a", &[])])),
    );
    let text = format!("[1] answer {wrong}\n[2] answer {right}");
    world.tell(request(&text));
    let mut engine = world.open().await;
    within(engine.run()).await;
    assert_eq!(engine.board().ticket_spec(0).checks[0].run, "test -f a/x");
    drop(engine);

    // Who insists gets their way. The user then hears what to install.
    lacking["id"] = json!("b");
    world.tell(request(&format!("answer {}", plan(json!([lacking])))));
    let mut engine = world.open().await;
    within(engine.run()).await;
    assert_eq!(engine.board().tickets.len(), 2);
}

#[tokio::test]
async fn one_small_change_is_not_divided_without_a_reason() {
    let ticket = |id: &str, depends_on: &[&str], write: &str| {
        let mut ticket = draft(id, depends_on);
        ticket["write"] = json!([write]);
        ticket
    };
    let one = plan(json!([draft("all", &[])]));
    let connected = plan(json!([
        ticket("a", &[], "src/**"),
        ticket("b", &["a"], "tests/**"),
        ticket("c", &["b"], "new/**"),
    ]));
    let apart = plan(json!([
        ticket("a", &[], "src/**"),
        ticket("b", &[], "tests/**"),
        ticket("c", &["b"], "notes.txt"),
    ]));
    // Nobody can see how much work it is.
    let new = plan(json!([
        draft("a", &[]),
        draft("b", &["a"]),
        draft("c", &["a"])
    ]));
    let cases = [
        (&connected, &one, 1),
        // Whoever insists has a reason: the user wanted it in parts, for example.
        (&connected, &connected, 3),
        (&apart, &one, 3),
        (&new, &one, 3),
    ];
    for (first, second, tickets) in cases {
        let world = world(json!({}), &[]).await;
        world.tell(request(&format!("[1] answer {first}\n[2] answer {second}")));
        let mut engine = world.open().await;
        within(engine.run()).await;
        assert_eq!(engine.board().tickets.len(), tickets, "{first}");
    }
}

#[tokio::test]
async fn suggestions_change_nothing_until_the_user_agrees() {
    let rows = [("busy", &[][..], "z", "hang", "test -f z/x")];
    let world = world(json!({}), &rows).await;
    let state = |board: &Board| board.request.as_ref().map(|request| request.state.clone());
    let ready = |board: &Board| matches!(state(board), Some(Planning::Ready { .. }));
    let (engine, outcome) = world
        .work(async {
            world.until_stage("busy", Stage::Working).await;
            world.tell(request(&format!(
                "answer {}",
                plan(json!([draft("a", &[])]))
            )));
            world.until("a suggestion", ready).await;
            assert_eq!(world.now().tickets.len(), 1);
            world.tell(Command::Dismiss);
            world
                .until("put away", |board| board.request.is_none())
                .await;

            let text = format!("answer {}", plan(json!([draft("b", &[])])));
            world.tell(request(&text));
            world.until("another one", ready).await;
            world.tell(Command::Adopt);
            world
                .until("on the list", |board| board.tickets.len() == 2)
                .await;

            // It can also be called off while it is written.
            world.tell(request("hang"));
            let busy = |board: &Board| matches!(state(board), Some(Planning::Busy { .. }));
            world.until("somebody plans", busy).await;
            world.tell(Command::Dismiss);
            world
                .until("called off", |board| board.request.is_none())
                .await;

            // Whatever becomes of the wish for a better one, the last suggestion
            // is there until a new one is.
            let text = format!("answer {}", plan(json!([draft("c", &[])])));
            world.tell(request(&text));
            world.until("a third one", ready).await;
            let last = |board: &Board| {
                let edit = board.request.as_ref().and_then(Request::suggestion);
                edit.is_some_and(|edit| edit.add[0].id == "c")
            };
            for text in ["hang", "crash"] {
                world.tell(request(text));
                let is_at_it = |board: &Board| busy(board) || !ready(board);
                world.until("it is worked on", is_at_it).await;
                assert!(last(&world.now()));
                world.tell(Command::Dismiss);
                world.until("it is back", ready).await;
                assert!(last(&world.now()));
            }
            let text = format!("answer {}", plan(json!([draft("d", &[])])));
            world.tell(request(&text));
            let better = |board: &Board| ready(board) && !last(board);
            world.until("a better one", better).await;
            world.tell(Command::Dismiss);
            world
                .until("all of it is gone", |board| board.request.is_none())
                .await;
            world.tell(say(&["busy"], "write z/x 1"));
        })
        .await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(engine.board().tickets.len(), 2);
    assert_eq!(world.file("b/x"), "1");
}

#[tokio::test]
async fn a_planner_that_fails_says_why_and_can_be_asked_again() {
    let world = world(json!({}), &[]).await;
    for (text, reason) in [
        ("crash", "the script says so"),
        (
            "answer {\"note\": \"Nothing to do here\"}",
            "Nothing to do here",
        ),
        ("answer no json", "it is not readable"),
    ] {
        world.tell(request(text));
        let mut engine = world.open().await;
        assert_eq!(within(engine.run()).await, Outcome::Paused);
        let state = &engine.board().request.as_ref().unwrap().state;
        let Planning::Failed { why } = state else {
            panic!("{state:?}");
        };
        assert!(why.contains(reason), "{why}");
    }
    // Without tickets there is nothing to start.
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let engine = world.open().await;
    drop(engine);
    let mut engine = world.open().await;
    within(engine.run()).await;
    assert_eq!(engine.board().mode, Mode::Draft);
    assert!(engine.board().refused.is_some());
}

/// The engine disappears again and again while the user gives orders. Whatever
/// the moment, every order takes effect once, and nothing is lost or doubled.
#[tokio::test]
async fn orders_survive_an_engine_that_is_cut_off() {
    let ids: Vec<String> = (0..12).map(|n| format!("t{n}")).collect();
    let text: Vec<(String, String)> = (0..12)
        .map(|n| {
            (
                format!("out/{n}.txt"),
                format!("sleep 120\nappend out/{n}.txt {n}"),
            )
        })
        .collect();
    let depends: Vec<Vec<&str>> = (0..12)
        .map(|n| {
            if n < 4 {
                vec![]
            } else {
                vec![ids[n - 4].as_str()]
            }
        })
        .collect();
    let rows: Vec<super::tests::Row<'_>> = (0..12)
        .map(|n| {
            (
                ids[n].as_str(),
                &depends[n][..],
                text[n].0.as_str(),
                text[n].1.as_str(),
                "true",
            )
        })
        .collect();
    let world = world(json!({"limits": {"workers": 4, "checkers": 2}}), &rows).await;
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let again = |ticket: &str| Command::Retry {
        tickets: names(&[ticket]),
        fresh: true,
        note: None,
    };
    let mut orders = vec![
        hold(&["t1", "t2"], true),
        again("t0"),
        request("One more file\nAnd another"),
        say(&["t5"], "write out/5.txt 5"),
        hold(&["t1", "t2"], false),
        add(vec![ticket(
            "late",
            &["t3"],
            "late",
            "append late/x 1",
            "true",
        )]),
        again("t4"),
        remove(&["t11"]),
        Command::Adopt,
        again("t9"),
    ]
    .into_iter();

    let mut cuts = 0;
    loop {
        if let Some(order) = orders.next() {
            world.tell(order);
        }
        let mut engine = world.open().await;
        let time = Duration::from_millis(250 + 83 * cuts);
        match tokio::time::timeout(time, engine.run()).await {
            Err(_) => cuts += 1,
            Ok(outcome) if orders.len() == 0 => {
                assert_eq!(outcome.unwrap(), Outcome::Done, "{}", world.story());
                break;
            }
            Ok(_) => {}
        }
        drop(engine);
        assert!(cuts < 60, "no progress");
    }
    let board = world.now();
    let merged = |record: &crate::goals::journal::Record| match &record.event {
        Event::Merged {
            step,
            outcome: MergeOutcome::Integrated { .. },
            ..
        } => Some(step.ticket.clone()),
        _ => None,
    };
    let mut integrated: Vec<String> = world.events().iter().filter_map(merged).collect();
    let count = integrated.len();
    integrated.sort();
    integrated.dedup();
    assert_eq!(integrated.len(), count, "nothing twice");
    let wanted = board.tickets.iter().filter(|ticket| ticket.is_wanted());
    assert_eq!(wanted.count(), count, "nothing missing");
    for n in (0..12).filter(|n| board.ticket(&format!("t{n}")).is_wanted()) {
        assert_eq!(world.file(&format!("out/{n}.txt")), n.to_string());
    }
    assert_eq!(world.file("late/x"), "1");
    assert_eq!(world.failures(), [], "{}", world.story());
}

#[tokio::test]
async fn goal_mode_fans_out_after_confirmation_and_replays_the_planners_bill() {
    let world = world(
        json!({"limits":{"workers":12, "budget_usd":30, "quotas":{
            "fake":{"workers":10,"usd":24}
        }}}),
        &[],
    )
    .await;
    let tickets = (0..12)
        .map(|i| draft(&format!("step{i}"), &[]))
        .collect::<Vec<_>>();
    let answer = plan(json!(tickets));
    world.tell(request(&format!("cost 0.2\nanswer {answer}")));
    let mut engine = world.open().await;
    assert_eq!(within(engine.run()).await, Outcome::Paused);
    let b = engine.board();
    assert_eq!(b.automatic.len(), 12, "{:?}", b.request);
    assert_eq!(b.charges["fake"], b.planning_usd);
    assert!(b.planning_usd > 0.0);
    assert!(turns_to_start(b, 12, now_ms()).is_empty());
    assert_eq!(crate::goals::scheduler::plan(b, 12).starts.len(), 10);
    let view = crate::goals::view::goal(b, false, now_ms());
    assert_eq!(view.quotas[0].next, Some(10));
    assert_eq!(view.requested_workers, Some(12));
    drop(engine);
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let replayed = world.now();
    assert_eq!(replayed.tickets.len(), 12);
    assert!((replayed.spent_usd() - replayed.charges["fake"]).abs() < 1e-8);
}

#[tokio::test]
async fn evidence_tracks_later_edits_even_for_a_single_ticket_report() {
    use crate::goals::explain::report;
    // Put the last change first in the list. The journal, not the order
    // chosen by the planner, tells us which version the user will receive.
    let rows = [
        (
            "last",
            &["first"][..],
            "a",
            "write a/x next",
            "grep next a/x",
        ),
        (
            "first",
            &[][..],
            "a",
            "write a/x initial",
            "grep initial a/x",
        ),
        (
            "separate",
            &[][..],
            "b",
            "write b/new separate",
            "test -s b/new",
        ),
    ];
    let world = world(json!({}), &rows).await;
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let records = world.events();
    let all = report(&records, false, 0, None).unwrap();
    assert!(all.complete);
    assert_eq!(all.totals.changed_again, 1);
    let first = report(&records, false, 0, Some("first")).unwrap();
    let follow = &first.tickets[0].changed_again;
    assert_eq!(follow.len(), 1);
    assert_eq!(follow[0].file, "a/x");
    assert_eq!(follow[0].ticket, "last");
    let last = all.tickets.iter().find(|row| row.id == "last").unwrap();
    assert_eq!(Some(follow[0].order), last.order);
    assert!(last.changed_again.is_empty());
}

#[tokio::test]
async fn an_imported_placeholder_cannot_prove_a_ticket() {
    use crate::goals::checks::quality::Gap;
    use crate::goals::explain::report;
    let world = world(json!({}), &[("weak", &[], "a", "write a/x new", "true")]).await;
    assert_eq!(world.start().await.1, Outcome::Done);
    let status = report(&world.events(), false, 0, None).unwrap();
    assert_eq!(status.totals.integrated, 1);
    assert_eq!(status.totals.missing, 1);
    assert_eq!(status.tickets[0].check_gap, Some(Gap::Constant));
    let board = crate::goals::board::Board::replay(&world.events()).unwrap();
    assert!(crate::goals::view::goal(&board, false, 0).weak_checks);
    let checks = status.tickets[0].alone.as_ref().unwrap();
    assert_eq!(checks.failed, 0, "the process still exited successfully");
    assert!(!checks.passed, "exit status alone is not evidence");
    assert!(!status.tickets[0].merged.as_ref().unwrap().passed);
    assert!(!status.complete);
}
