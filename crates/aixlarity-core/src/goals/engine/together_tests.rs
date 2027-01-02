//! Agents that work at the same time on things that belong together: one goes by
//! what the other has promised, hears when that changes, and learns from the rest.

use super::tests::{within, world, World};
use super::*;
use crate::goals::fake::FakeExecutor;
use crate::goals::journal::Record;
use crate::goals::planner;
use crate::goals::remarks;
use crate::goals::spec::{Edit, TicketSpec};
use serde_json::{json, Value};

/// What a ticket has beside its instructions and its check.
#[derive(Default)]
struct Plan<'a> {
    depends_on: &'a [&'a str],
    relies_on: &'a [&'a str],
    promise: Option<&'a str>,
}

fn ticket(id: &str, plan: Plan<'_>, write: &str, instructions: &str, check: &str) -> TicketSpec {
    let value: Value = json!({
        "id": id, "title": format!("Ticket {id}"), "instructions": instructions,
        "depends_on": plan.depends_on, "relies_on": plan.relies_on, "promise": plan.promise,
        "mandate": {"write": [write]},
        "checks": [{"name": "check", "run": check, "timeout_seconds": 60}],
    });
    serde_json::from_value(value).unwrap()
}

fn promises(text: &str) -> Plan<'_> {
    Plan {
        promise: Some(text),
        ..Plan::default()
    }
}

fn relies<'a>(on: &'a [&'a str]) -> Plan<'a> {
    Plan {
        relies_on: on,
        ..Plan::default()
    }
}

/// A goal has to begin with some ticket. This one is out of everybody's way.
async fn together(options: Value, tickets: Vec<TicketSpec>) -> World {
    let first = (
        "other",
        &[][..],
        "other",
        "write other/x 1",
        "grep -qx 1 other/x",
    );
    let world = world(options, &[first]).await;
    let edit = Edit {
        add: tickets,
        ..Edit::default()
    };
    world.tell(Command::Edit {
        edit: Box::new(edit),
    });
    world
}

/// When something happened, as a position in the journal.
fn when(world: &World, what: &str, matches: impl Fn(&Event) -> bool) -> usize {
    let events = world.events();
    let found = events.iter().position(|record| matches(&record.event));
    found.unwrap_or_else(|| panic!("never happened: {what}\n{}", world.story()))
}

fn began(world: &World, name: &str) -> usize {
    when(
        world,
        "a start",
        |event| matches!(event, Event::TurnStarted { step, .. } if step.ticket == name),
    )
}

fn judged(world: &World, name: &str) -> usize {
    when(
        world,
        "a check",
        |event| matches!(event, Event::Checked { step, .. } if step.ticket == name),
    )
}

fn merged(world: &World, name: &str) -> usize {
    when(world, "a merge", |event| {
        matches!(event, Event::Merged { step, outcome: MergeOutcome::Integrated { .. }, .. }
            if step.ticket == name)
    })
}

/// The ticket, the turn, what its agent was told, and the files it found.
type Watch = (String, u32, String, Vec<String>);

/// Plays the fake agent, and keeps what each turn was told and what it found.
#[derive(Default)]
struct Watched {
    turns: std::sync::Mutex<Vec<Watch>>,
}

#[async_trait::async_trait]
impl Executor for Watched {
    fn id(&self) -> &'static str {
        "watched"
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
        let text = match &turn.input {
            Input::Start(text) | Input::Continue(text) => text.clone(),
            Input::Decide { .. } => String::new(),
        };
        let files = ["a/x", "b/x", "c/x"].map(str::to_string);
        let there = files
            .into_iter()
            .filter(|file| turn.dir.join(file).exists());
        let entry = (turn.step.ticket.clone(), turn.round, text, there.collect());
        self.turns.lock().unwrap().push(entry);
        FakeExecutor.run_turn(turn, stop).await
    }
}

impl Watched {
    fn turn(&self, ticket: &str, round: u32) -> (String, Vec<String>) {
        let turns = self.turns.lock().unwrap();
        let mut found = turns
            .iter()
            .filter(|turn| turn.0 == ticket && turn.1 == round);
        let (_, _, text, files) = found.next().expect("no such turn").clone();
        (text, files)
    }
}

async fn watch(world: &World) -> (Arc<Watched>, Engine, Outcome) {
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let watched = Arc::new(Watched::default());
    let mut engine = world.open_with(watched.clone()).await;
    let outcome = within(engine.run()).await;
    (watched, engine, outcome)
}

/// Wait for the engine to record each proposal before changing the promise.
/// A delay in the script cannot guarantee that a busy filesystem has even
/// finished preparing the other worktrees. An earlier change would reach a
/// still-working agent instead, exercising a different delivery path.
async fn after_proposals(world: &World, tickets: &[&str]) -> (Arc<Watched>, Engine, Outcome) {
    let hold = |on| Command::Hold {
        tickets: vec!["store".into()],
        on,
    };
    world.tell(hold(true));
    let (watched, mut engine, outcome) = watch(world).await;
    assert_eq!(
        outcome,
        Outcome::Waiting(Stuck::NeedsYou),
        "{}",
        world.story()
    );
    for name in tickets {
        let board = engine.board();
        let ticket = &board.tickets[board.position(name).unwrap()];
        assert_eq!(ticket.phase, Phase::Claimed, "{name}: {}", world.story());
    }
    world.tell(hold(false));
    let outcome = within(engine.run()).await;
    (watched, engine, outcome)
}

#[tokio::test]
async fn a_promise_is_enough_to_begin_but_not_to_be_judged() {
    let world = together(
        json!({}),
        vec![
            ticket(
                "store",
                promises("a/x says how many there are"),
                "a",
                "sleep 2500\nwrite a/x 3",
                "test -f a/x",
            ),
            // Done long before the other one, and its check needs both.
            ticket(
                "page",
                relies(&["store"]),
                "b",
                "write b/x 1",
                "test -f b/x && grep -q 3 a/x",
            ),
            ticket("last", relies(&["page"]), "c", "write c/x 1", "test -f b/x"),
        ]
        .into_iter()
        .map(|mut ticket| {
            if ticket.id == "page" {
                ticket.promise = Some("b/x is the page".into());
            }
            ticket
        })
        .collect(),
    )
    .await;
    let (watched, engine, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.failures(), []);

    assert!(began(&world, "last") < merged(&world, "store"), "all began");
    assert!(began(&world, "page") < merged(&world, "store"));
    assert!(judged(&world, "page") > merged(&world, "store"));
    assert!(judged(&world, "last") > merged(&world, "page"));
    // The final board has no outstanding promise. The explanation should
    // preserve who began early and who was checked only after integration.
    let report = crate::goals::explain::report(&world.events(), false, now_ms(), None).unwrap();
    assert!(report.complete);
    for (early, before) in [("page", "store"), ("last", "page")] {
        let ticket = |id: &str| report.tickets.iter().find(|t| t.id == id).unwrap();
        let next = ticket(early);
        let prerequisite = ticket(before).merged.as_ref().unwrap();
        assert_eq!(next.began_without, [before]);
        assert!(next.author.as_ref().unwrap().seq < prerequisite.seq);
        assert!(next.alone.as_ref().unwrap().seq > prerequisite.seq);
    }
    let board = engine.board();
    assert!(board.tickets.iter().all(|ticket| ticket.promised == 0));

    let (text, files) = watched.turn("page", 1);
    assert_eq!(files, Vec::<String>::new());
    let place = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}: {text}"));
    assert!(place("Being made right now") < place("> a/x says how many there are"));
    assert!(text.contains("What others rely on") && text.contains("> b/x is the page"));
    let (text, _) = watched.turn("store", 1);
    assert!(!text.contains("Being made right now"), "{text}");
    // Each result still is one commit on top of the last.
    let log = world.git(&["log", "--format=%s", "integration"]);
    // A ticket that has nothing to do with them comes in whenever it is done.
    let log = log.lines().filter(|line| *line != "Ticket other").take(3);
    let log: Vec<&str> = log.collect();
    assert_eq!(log, ["Ticket last", "Ticket page", "Ticket store"]);
}

#[tokio::test]
async fn work_that_does_not_fit_goes_back_with_the_others_work_in_its_files() {
    let world = together(
        json!({}),
        vec![
            ticket(
                "store",
                promises("a/x"),
                "a",
                "sleep 700\nwrite a/x 3",
                "true",
            ),
            ticket(
                "page",
                relies(&["store"]),
                "b",
                "write b/x wrong\n[2] write b/x right",
                "grep -q 3 a/x && grep -q right b/x",
            ),
        ],
    )
    .await;
    let (watched, engine, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.failures(), [Cause::ChecksFailed]);
    // The same agent, with what it had written and what it had waited for.
    let page = &engine.board().tickets[engine.board().position("page").unwrap()];
    assert_eq!((page.attempt, page.turn), (1, 2));
    let (text, files) = watched.turn("page", 2);
    assert_eq!(files, ["a/x", "b/x"]);
    assert!(text.contains("is integrated now") && text.contains("- Ticket store"));
    // What the other one wrote is not counted as its change.
    assert_eq!(page.evidence.files, ["b/x"]);
    assert_eq!(world.file("b/x"), "right");
}

#[tokio::test]
async fn who_waits_for_files_it_would_hold_itself_begins_later() {
    // `page` could begin, but `store` cannot finish before `clean`, which has to
    // change what `page` would hold by then. Nobody holds it yet at the start.
    let after_first = Plan {
        depends_on: &["first"],
        ..Plan::default()
    };
    let store = Plan {
        depends_on: &["clean"],
        promise: Some("a/x"),
        ..Plan::default()
    };
    let world = together(
        json!({}),
        vec![
            ticket(
                "first",
                Plan::default(),
                "c",
                "sleep 300\nwrite c/x 1",
                "true",
            ),
            ticket("clean", after_first, "b/x", "write b/x old", "true"),
            ticket("store", store, "a", "write a/x 3", "true"),
            ticket("page", relies(&["store"]), "b", "write b/x new", "true"),
        ],
    )
    .await;
    let (_, _, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.failures(), []);
    assert!(began(&world, "page") > merged(&world, "clean"));
    assert_eq!(world.file("b/x"), "new");
}

#[tokio::test]
async fn a_changed_promise_reaches_those_who_went_by_it() {
    let world = together(
        json!({}),
        vec![
            ticket(
                "store",
                promises("a/x says one"),
                "a",
                // The rest of the line is what it promises instead, and what the
                // others are told. They are pretend agents, so they obey it.
                "sleep 700\nwrite a/x 2\nclaim Promise: write b/x two",
                "true",
            ),
            // At work when it changes.
            ticket(
                "page",
                relies(&["store"]),
                "b",
                "write b/x one\nhang",
                "grep -q two b/x",
            ),
            // Has nothing to do with it.
            ticket("apart", Plan::default(), "c", "write c/x 1", "true"),
        ],
    )
    .await;
    let (_, engine, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.failures(), []);
    let board = engine.board();
    let find = |name: &str| &board.tickets[board.position(name).unwrap()];
    assert_eq!(find("page").notes.len(), 1);
    assert!(find("page").notes[0].heard && find("apart").notes.is_empty());
    assert_eq!(find("page").turn, 1, "it heard it while it worked");
    let store = board.ticket_spec(board.position("store").unwrap());
    assert_eq!(store.promise.as_deref(), Some("write b/x two"));
}

#[tokio::test]
async fn news_about_finished_work_wait_until_it_fails() {
    let world = together(
        json!({}),
        vec![
            ticket(
                "store",
                promises("a/x says one"),
                "a",
                "write a/x 2\nclaim Promise: write b/x two",
                "true",
            ),
            // Handed in before it changes. One of them has to be adapted, and the
            // other one is right as it is.
            ticket(
                "page",
                relies(&["store"]),
                "b",
                "write b/x one",
                "grep -q two b/x",
            ),
            ticket("fine", relies(&["store"]), "c", "write c/x 1", "true"),
        ],
    )
    .await;
    let (watched, engine, outcome) = after_proposals(&world, &["page", "fine"]).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    assert_eq!(world.failures(), [Cause::ChecksFailed], "{}", world.story());
    let board = engine.board();
    let turns = |name: &str| board.tickets[board.position(name).unwrap()].turn;
    assert_eq!((turns("page"), turns("fine")), (2, 1));
    let (text, _) = watched.turn("page", 2);
    let place = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}: {text}"));
    assert!(place("they failed") < place("# News"));
    assert!(!text.contains("from the user"), "{text}");
}

#[tokio::test]
async fn what_one_agent_found_out_reaches_the_next() {
    let after = |on: &'static [&'static str]| Plan {
        depends_on: on,
        ..Plan::default()
    };
    let world = together(
        json!({}),
        vec![
            ticket(
                "first",
                Plan::default(),
                "a",
                "write a/x 1\nclaim Found [notes.txt]: the notes are not tracked",
                "true",
            ),
            ticket("second", after(&["first"]), "b", "write b/x 1", "true"),
            // Changes the file that shows it.
            ticket(
                "third",
                after(&["second"]),
                "notes.txt",
                "write notes.txt new",
                "true",
            ),
            ticket("fourth", after(&["third"]), "c", "write c/x 1", "true"),
        ],
    )
    .await;
    let (watched, engine, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    let found = "the notes are not tracked (see notes.txt)";
    assert!(watched.turn("second", 1).0.contains(found));
    assert!(watched.turn("third", 1).0.contains(found));
    assert!(!watched.turn("fourth", 1).0.contains(found));
    let board = engine.board();
    assert_eq!(board.findings.len(), 1);
    assert_eq!(board.findings[0].outdated, board.position("third"));
    assert!(remarks::for_planner(board).is_empty());

    let mut board = board.clone();
    let forget = |finding| Command::Forget { finding };
    assert!(forget(7).fit(&board).is_err());
    let event = forget(1).fit(&board).unwrap().event("c".into());
    crate::goals::board::tests::put(&mut board, event).unwrap();
    assert!(board.findings[0].forgotten && forget(1).fit(&board).is_err());
}

/// The user changes tickets under the hands of an agent, and then two of them want
/// the files of the other.
#[tokio::test]
async fn nobody_waits_forever_after_the_tickets_were_changed() {
    let clean = |write: &str| {
        let text = format!("write {write}/x old");
        ticket("clean", Plan::default(), write, &text, "true")
    };
    let store = Plan {
        depends_on: &["clean"],
        promise: Some("a/x"),
        ..Plan::default()
    };
    let world = together(
        json!({}),
        vec![
            clean("c"),
            ticket("store", store, "a", "write a/x 3", "true"),
            ticket("page", relies(&["store"]), "b", "write b/x new", "true"),
        ],
    )
    .await;
    world.tell(Command::Hold {
        tickets: vec!["clean".into()],
        on: true,
    });
    let (_, engine, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Waiting(Stuck::NeedsYou));
    let page = &engine.board().tickets[engine.board().position("page").unwrap()];
    assert_eq!(page.phase, Phase::Claimed, "done, and waits for the others");
    drop(engine);

    let edit = Edit {
        change: vec![clean("b")],
        ..Edit::default()
    };
    world.tell(Command::Edit {
        edit: Box::new(edit),
    });
    world.tell(Command::Hold {
        tickets: vec!["clean".into()],
        on: false,
    });
    let (_, _, outcome) = watch(&world).await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
    // Both have made the same file, so the later one had to look at it again.
    assert_eq!(world.failures(), [Cause::Conflict]);
    assert_eq!(world.file("b/x"), "new");
}

#[tokio::test]
async fn more_agents_come_with_good_results() {
    let tickets = (0..24).map(|n| {
        let write = format!("d{n}");
        let text = format!("sleep 100\nwrite {write}/x 1");
        ticket(&format!("t{n}"), Plan::default(), &write, &text, "true")
    });
    let tickets: Vec<TicketSpec> = tickets.collect();
    let most_at_once = |world: &World| {
        let mut working: usize = 0;
        let mut most = 0;
        for record in world.events() {
            match record.event {
                Event::TurnStarted { .. } => working += 1,
                Event::TurnEnded { .. } => working -= 1,
                _ => {}
            }
            most = most.max(working);
        }
        most
    };
    let options =
        |exactly: bool| json!({"limits": {"workers": 12, "checkers": 8, "exactly": exactly}});
    let careful = together(options(false), tickets.clone()).await;
    let first_four = |world: &World| {
        let mut events = world.events().into_iter().map(|record| record.event);
        let ended = events.position(|event| matches!(event, Event::TurnEnded { .. }));
        let events = world.events().into_iter().take(ended.unwrap());
        let started = |record: &Record| matches!(record.event, Event::TurnStarted { .. });
        events.filter(started).count()
    };
    assert_eq!(careful.start().await.1, Outcome::Done);
    assert_eq!(first_four(&careful), 4);
    assert!(most_at_once(&careful) > 4, "{}", most_at_once(&careful));
    let bold = together(options(true), tickets).await;
    assert_eq!(bold.start().await.1, Outcome::Done);
    assert_eq!(first_four(&bold), 12);
}

/// Whatever the moment at which everything stops, early starters neither lose
/// their work nor get it twice.
#[tokio::test]
async fn early_starters_survive_being_cut_off() {
    const LINES: usize = 4;
    const LENGTH: usize = 5;
    let id = |line: usize, place: usize| format!("t{line}{place}");
    let mut tickets = Vec::new();
    for line in 0..LINES {
        for place in 0..LENGTH {
            let file = format!("out/{line}{place}");
            let before = (place > 0).then(|| id(line, place - 1));
            let needs = match place {
                0 => "true".to_string(),
                _ => format!("grep -q {} out/{line}{}", place - 1, place - 1),
            };
            let relies_on: Vec<&str> = before.iter().map(String::as_str).collect();
            let plan = Plan {
                relies_on: &relies_on,
                promise: Some("the number of my place"),
                ..Plan::default()
            };
            // Every third one needs to see the other's work to get it right.
            let text = match place % 3 {
                2 => format!("sleep 30\nappend {file} no\n[2] write {file} {place}"),
                _ => format!("sleep 60\nappend {file} {place}"),
            };
            let check = format!("{needs} && test \"$(cat {file})\" = {place}");
            tickets.push(ticket(&id(line, place), plan, &file, &text, &check));
        }
    }
    let world = together(json!({"limits": {"workers": 8, "checkers": 4}}), tickets).await;
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let mut cuts = 0;
    loop {
        let mut engine = world.open().await;
        // The first cut comes before any computer can be done: eight agents have
        // more than a second of sleep to share.
        let time = Duration::from_millis(100 + 83 * cuts);
        match tokio::time::timeout(time, engine.run()).await {
            Err(_) => cuts += 1,
            Ok(outcome) => {
                assert_eq!(outcome.unwrap(), Outcome::Done, "{}", world.story());
                break;
            }
        }
        drop(engine);
        assert!(cuts < 60, "no progress\n{}", world.story());
    }
    assert!(cuts > 0, "never interrupted; the test proves nothing");
    let integrated = |record: &&Record| {
        matches!(
            record.event,
            Event::Merged {
                outcome: MergeOutcome::Integrated { .. },
                ..
            }
        )
    };
    let events = world.events();
    assert_eq!(events.iter().filter(integrated).count(), LINES * LENGTH + 1);
    for line in 0..LINES {
        for place in 0..LENGTH {
            assert_eq!(world.file(&format!("out/{line}{place}")), place.to_string());
        }
    }
    let failures = world.failures();
    assert!(failures.iter().all(|cause| *cause == Cause::ChecksFailed));
}

fn draft(id: &str, depends_on: &[&str], relies_on: &[&str], write: &str) -> Value {
    json!({
        "id": id, "title": format!("Ticket {id}"), "instructions": format!("write {write}/x 1"),
        "depends_on": depends_on, "relies_on": relies_on, "promise": format!("{write}/x is there"),
        "write": [write], "checks": [{"name": "there", "run": format!("test -f {write}/x")}],
    })
}

/// Have the pretend planners answer, and return what the goal looks like then.
async fn planned(world: &World, lines: &[String]) -> Engine {
    world.tell(Command::Request {
        text: lines.join("\n"),
        about: Vec::new(),
    });
    let mut engine = world.open().await;
    within(engine.run()).await;
    engine
}

fn note_of(engine: &Engine) -> String {
    match &engine.board().request.as_ref().unwrap().state {
        Planning::Adopted { note } => note.clone(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_large_plan_is_made_by_several_planners_at_the_same_time() {
    let area = |id: &str| json!({"id": id, "title": format!("Part {id}"), "wish": format!("Do {id}"), "write": [id]});
    let top = json!({
        "title": "All of it", "note": "Read this", "change": [], "remove": [],
        "add": [draft("types", &[], &[], "types"), draft("end", &["ui", "api"], &[], "end")],
        "areas": [area("ui"), area("api")],
    });
    // Both use the same name, and one of them leaves its area at first.
    let ui = json!({"note": "", "add": [
        draft("page", &[], &["types"], "ui/page"), draft("style", &["page"], &[], "ui/style"),
    ]});
    let outside = json!({"note": "", "add": [draft("page", &[], &[], "ui/page")]});
    let api = json!({"note": "No login yet", "add": [draft("page", &[], &["types"], "api/page")]});
    let world = world(json!({}), &[]).await;
    let engine = planned(
        &world,
        &[
            format!("answer {top}"),
            format!("area ui {ui}"),
            format!("[1] area api {outside}"),
            format!("[2] area api {api}"),
        ],
    )
    .await;
    assert_eq!(note_of(&engine), "Read this\n\nPart api: No login yet");
    let board = engine.board();
    let ids: Vec<&str> = board.spec.tickets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["types", "end", "ui-page", "ui-style", "api-page"]);
    let find = |name: &str| board.ticket_spec(board.position(name).unwrap());
    assert_eq!(find("end").depends_on, ["ui-page", "ui-style", "api-page"]);
    assert_eq!(find("ui-style").depends_on, ["ui-page"]);
    assert_eq!(find("ui-page").relies_on, ["types"]);
    assert_eq!(board.spec.title, "All of it");
    drop(engine);
    let (_, outcome) = world.start().await;
    assert_eq!(outcome, Outcome::Done, "{}", world.story());
}

#[tokio::test]
async fn one_area_that_cannot_be_planned_does_not_waste_the_others() {
    let area =
        |id: &str, write: &str| json!({"id": id, "title": id, "wish": "x", "write": [write]});
    let top = |areas: Vec<Value>| {
        json!({
            "title": "T", "note": "", "change": [], "remove": [], "areas": areas,
            "add": [draft("end", &["ui", "api"], &[], "end")],
        })
    };
    let ui = json!({"note": "", "add": [draft("page", &[], &[], "ui/page")]});
    let world = world(json!({}), &[]).await;
    let engine = planned(
        &world,
        &[
            // They would get in each other's way.
            format!(
                "[1] answer {}",
                top(vec![area("ui", "src"), area("api", "src/api")])
            ),
            format!(
                "[2] answer {}",
                top(vec![area("ui", "ui"), area("api", "api")])
            ),
            format!("area ui {ui}"),
            "area api crash".to_string(),
        ],
    )
    .await;
    let note = note_of(&engine);
    assert!(note.contains("no tickets for \"api\"") && note.contains("the script says so"));
    let board = engine.board();
    assert_eq!(board.tickets.len(), 2);
    let end = board.ticket_spec(board.position("end").unwrap());
    assert_eq!(end.depends_on, ["ui-page"]);
    // The copies of the project that they read are gone.
    let trees = fs::read_dir(world.store.dir.join("trees")).unwrap();
    assert_eq!(trees.count(), 0);
}

#[tokio::test]
async fn the_planner_begins_with_what_others_have_seen() {
    let seen = json!({"found": [
        {"text": "The notes are not tracked", "files": ["notes.txt", "gone.txt"]},
        {"text": "Tests need a minute", "files": []},
    ]});
    let world = world(json!({"limits": {"explorers": 2}}), &[]).await;
    world.tell(Command::Request {
        text: format!("Write a guide\nlook {seen}"),
        about: Vec::new(),
    });
    let watched = Arc::new(Watched::default());
    let mut engine = world.open_with(watched.clone()).await;
    within(engine.run()).await;
    assert_eq!(engine.board().tickets.len(), 1);
    let (text, _) = watched.turn(planner::STEP, 1);
    let place = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}: {text}"));
    assert!(place("Where it belongs:\n- The notes are not tracked (see notes.txt)") > 0);
    assert!(place("How to prove it:") > 0 && place("- Tests need a minute\n") > 0);
    let (first, _) = watched.turn("_look-1", 1);
    assert!(first.contains("Other agents look up the rest"), "{first}");
    assert!(!watched
        .turns
        .lock()
        .unwrap()
        .iter()
        .any(|turn| turn.0 == "_look-3"));
}
