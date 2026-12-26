//! Two scripted executors behind the real scheduler, checks, Git and journal.
use super::tests::{within, world, World};
use super::*;
use crate::goals::executor::Obstacle;
use crate::goals::fake::FakeExecutor;
use crate::goals::journal::ReviewOutcome;
use crate::goals::spec::HighRisk;
use crate::goals::timeline::{story, What};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;

const OK: &str = r#"{"verdict":"approve","reason":"a/x matches the request"}"#;
const FIX: &str = r#"{"verdict":"revise","reason":"a/x still contains the old value"}"#;

#[derive(Clone, Default)]
struct Script {
    answers: Arc<Mutex<VecDeque<&'static str>>>,
    seen: Arc<Mutex<Vec<(&'static str, Turn)>>>,
}

struct Agent(&'static str, Script);

#[async_trait::async_trait]
impl Executor for Agent {
    fn id(&self) -> &'static str {
        self.0
    }
    fn max_workers(&self) -> usize {
        2
    }
    fn survives_restart(&self) -> bool {
        true
    }
    async fn ready(&self) -> Result<String, Obstacle> {
        Ok("test".into())
    }
    fn restrictions(&self) -> Option<String> {
        None
    }
    async fn run_turn(&self, turn: Turn, mut stop: watch::Receiver<bool>) -> Report {
        self.1.seen.lock().unwrap().push((self.0, turn.clone()));
        if turn.schema.is_none() {
            return FakeExecutor.run_turn(turn, stop).await;
        }
        // Even a badly behaved reviewer cannot contribute files.
        let _ = fs::write(turn.dir.join("a/x"), "reviewer's own edit");
        let answer = self
            .1
            .answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or("missing");
        let end = match answer {
            "wait" => {
                told_to_stop(&mut stop).await;
                End::Interrupted
            }
            "timeout" => End::Failed {
                cause: Cause::TimedOut,
                detail: String::new(),
            },
            _ => End::Claimed {
                summary: answer.to_string(),
            },
        };
        Report::new(end, Some(0.125))
    }
}

impl Script {
    async fn open(&self, world: &World, answers: &[&'static str]) -> Engine {
        self.answers.lock().unwrap().extend(answers);
        let crew =
            Crew::from(Arc::new(Agent("claude", self.clone()))).with(Agent("codex", self.clone()));
        // Only the scripted agents and the fixed local checks in this file run.
        Engine::open(world.store.clone(), crew, Sandbox::Off)
            .await
            .unwrap()
    }
}

fn options() -> Value {
    json!({
        "executor": "claude", "model": "writer", "wish":"replace the old value",
        "reviewer": {"executor":"codex","model":"reader"},
        "limits":{"budget_usd":5,"workers":1}
    })
}

async fn one(options: Value) -> World {
    let world = world(
        options,
        &[(
            "a",
            &[],
            "a",
            "write a/x old\ncost 0.25\n[2] write a/x new\n[2] cost 0.25",
            "test -f a/x",
        )],
    )
    .await;
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    world
}

#[tokio::test]
async fn passing_checks_do_not_overrule_a_peer_and_only_the_author_can_repair() {
    let world = one(options()).await;
    world.tell(Command::Say {
        tickets: vec![],
        text: "keep the file name".into(),
    });
    let script = Script::default();
    let mut engine = script.open(&world, &[FIX, OK]).await;
    assert_eq!(
        within(engine.run()).await,
        Outcome::Done,
        "{}",
        world.story()
    );
    assert_eq!(world.file("a/x"), "new");
    let board = Board::replay(&world.events()).unwrap();
    assert_eq!(board.spent_usd(), 0.75);
    assert_eq!(board.reserved_usd(), 0.0);
    assert_eq!(
        board.tickets[0].approval.as_deref(),
        Some("a/x matches the request")
    );
    assert_eq!(board.tickets[0].failures, 1);
    let seen = script.seen.lock().unwrap();
    assert_eq!(seen.len(), 4);
    let (who, first) = &seen[1];
    assert_eq!(*who, "codex");
    assert_eq!(first.model.as_deref(), Some("reader"));
    assert_ne!(first.session, seen[0].1.session);
    assert_ne!(first.session, seen[3].1.session);
    assert_ne!(first.dir, seen[0].1.dir);
    assert!(!first.dir.exists());
    assert_eq!(first.cap_usd, 1.75);
    assert!(first.mandate.write.is_empty() && first.mandate.network.is_empty());
    assert_eq!(first.mandate.high_risk, HighRisk::Deny);
    let Input::Start(text) = &first.input else {
        panic!()
    };
    for part in [
        "replace the old value",
        "keep the file name",
        "diff --git",
        "+old",
        "passed_checks",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(
        matches!(&seen[2].1.input, Input::Continue(text) if text.contains("a/x still contains"))
    );
    assert!(matches!(&seen[3].1.input, Input::Start(text) if text.contains("+new")));
    let events: Vec<_> = story(&world.events(), "a")
        .into_iter()
        .map(|entry| entry.what)
        .collect();
    assert!(events
        .windows(3)
        .any(|w| w == [What::Verified, What::ReviewStarted, What::ReviewRejected]));
    assert!(events.ends_with(&[What::ReviewApproved, What::Integrated]));
}

#[tokio::test]
async fn when_the_peer_writes_a_ticket_the_main_model_reviews_it() {
    let mut spec = options();
    spec["tickets"] = json!([{
        "id":"a","title":"A","instructions":"write a/x new","executor":"codex",
        "mandate":{"write":["a"]},"checks":[{"name":"ok","run":"test -f a/x"}]
    }]);
    let world = world(spec, &[]).await;
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let script = Script::default();
    let mut engine = script.open(&world, &[OK]).await;
    assert_eq!(within(engine.run()).await, Outcome::Done);
    let seen = script.seen.lock().unwrap();
    assert_eq!((seen[0].0, seen[1].0), ("codex", "claude"));
    assert_eq!(seen[0].1.model.as_deref(), Some("reader"));
    assert_eq!(seen[1].1.model.as_deref(), Some("writer"));
}

#[tokio::test]
async fn malformed_uncertain_or_missing_reviews_park_and_recheck_requires_a_new_review() {
    for response in [
        "looks fine",
        r#"I disagree with {"verdict":"approve","reason":"yes"}"#,
        r#"{"verdict":"revise","verdict":"approve","reason":"yes"}"#,
        r#"{"verdict":"approve","reason":" "}"#,
        r#"{"verdict":"approve","reason":"\u001b[2J"}"#,
        r#"{"verdict":"approve","reason":"yes","command":"something"}"#,
        r#"{"verdict":"escalate","reason":"unclear requirement"}"#,
        "timeout",
    ] {
        let world = one(options()).await;
        let script = Script::default();
        let mut engine = script.open(&world, &[response]).await;
        assert_eq!(
            within(engine.run()).await,
            Outcome::Waiting(Stuck::NeedsYou)
        );
        let board = engine.board();
        assert_eq!(board.head, board.base);
        assert_eq!(
            board.tickets[0].last_failure.as_ref().unwrap().cause,
            Cause::ReviewIncomplete
        );
        assert!(board.tickets[0].can_be_judged_again());
        world.tell(Command::Recheck {
            tickets: vec!["a".into()],
        });
        script.answers.lock().unwrap().push_back(OK);
        assert_eq!(within(engine.run()).await, Outcome::Done);
        assert_eq!(
            script.seen.lock().unwrap().len(),
            3,
            "recheck skips only the author"
        );
    }
}

#[tokio::test]
async fn a_review_must_fit_the_ticket_and_cannot_rescue_failed_checks() {
    for (check, cost, cause) in [
        ("false", 0.0, Cause::ChecksFailed),
        ("true", 2.0, Cause::ReviewIncomplete),
    ] {
        let mut spec = options();
        spec["limits"]["tries"] = json!(1);
        let world = world(
            spec,
            &[("a", &[], "a", &format!("write a/x old\ncost {cost}"), check)],
        )
        .await;
        world.tell(Command::Mode {
            mode: Mode::Running,
        });
        let script = Script::default();
        let mut engine = script.open(&world, &[OK]).await;
        assert_eq!(
            within(engine.run()).await,
            Outcome::Waiting(Stuck::NeedsYou)
        );
        assert_eq!(script.seen.lock().unwrap().len(), 1);
        assert_eq!(
            engine.board().tickets[0]
                .last_failure
                .as_ref()
                .unwrap()
                .cause,
            cause
        );
    }
}

#[tokio::test]
async fn a_crash_is_not_approval_and_replay_rejects_a_verdict_for_another_commit() {
    let world = one(options()).await;
    let script = Script::default();
    let mut engine = script.open(&world, &["wait"]).await;
    wait_for_review(&mut engine, &script).await;
    let mut board = engine.board().clone();

    assert!(board.reserved_usd() > 0.0);
    assert!(turns_to_start(&board, 1, now_ms()).is_empty());
    let mut record = world.events().pop().unwrap();
    record.seq += 1;
    record.event = Event::ReviewEnded {
        step: board.current_step(0),
        commit: "different".into(),
        outcome: ReviewOutcome::Approved {
            reason: "yes".into(),
        },
        usd: 0.0,
        estimated: false,
    };
    assert!(board.apply(&record).is_err());
    drop(engine);
    let mut engine = script.open(&world, &[OK]).await;
    assert_eq!(
        within(engine.run()).await,
        Outcome::Done,
        "{}",
        world.story()
    );
    assert_eq!(script.seen.lock().unwrap().len(), 3);
    assert_eq!(engine.board().reserved_usd(), 0.0);
    assert!(world.events().iter().any(|r| matches!(
        r.event,
        Event::ReviewEnded {
            outcome: ReviewOutcome::Interrupted,
            ..
        }
    )));
}

async fn wait_for_review(engine: &mut Engine, script: &Script) {
    tokio::select! {
        _ = engine.run() => panic!("ended during review"),
        _ = async {
            while script.seen.lock().unwrap().len() < 2 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        } => {},
        _ = tokio::time::sleep(Duration::from_secs(30)) => panic!("no reviewer"),
    }
}

#[tokio::test]
async fn new_user_guidance_during_review_goes_back_to_the_author() {
    let world = one(options()).await;
    let script = Script::default();
    let mut engine = script.open(&world, &["wait", OK]).await;
    wait_for_review(&mut engine, &script).await;
    world.tell(Command::Say {
        tickets: vec!["a".into()],
        text: "write a/x corrected".into(),
    });
    assert_eq!(
        within(engine.run()).await,
        Outcome::Done,
        "{}",
        world.story()
    );
    assert_eq!(world.file("a/x"), "corrected");
    let seen = script.seen.lock().unwrap();
    assert_eq!(seen.len(), 4);
    assert!(matches!(&seen[2].1.input, Input::Continue(s) if s.contains("write a/x corrected")));
    assert!(matches!(&seen[3].1.input, Input::Start(s) if s.contains("+corrected")));
}

#[tokio::test]
async fn a_rejected_agents_directions_cannot_reach_other_tickets() {
    let mut spec = options();
    spec["limits"]["tries"] = json!(1);
    spec["tickets"] = json!([{
        "id":"a","title":"A","promise":"original",
        "instructions":"write a/x new\nclaim Promise: changed",
        "mandate":{"write":["a"]},"checks":[{"name":"ok","run":"test -f a/x"}]
    },{
        "id":"b","title":"B","depends_on":["a"],
        "instructions":"write b/x new","mandate":{"write":["b"]},
        "checks":[{"name":"ok","run":"test -f b/x"}]
    }]);
    let world = world(spec, &[]).await;
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let script = Script::default();
    let mut engine = script.open(&world, &[FIX, OK, OK]).await;
    assert_eq!(
        within(engine.run()).await,
        Outcome::Waiting(Stuck::NeedsYou)
    );
    assert_eq!(engine.board().tickets[1].attempt, 0);
    assert_eq!(
        engine.board().ticket_spec(0).promise.as_deref(),
        Some("original")
    );
    assert_eq!(
        engine.board().tickets[0]
            .last_failure
            .as_ref()
            .unwrap()
            .cause,
        Cause::ReviewRejected
    );
    world.tell(Command::Recheck {
        tickets: vec!["a".into()],
    });
    assert_eq!(within(engine.run()).await, Outcome::Done);
    assert_eq!(
        engine.board().ticket_spec(0).promise.as_deref(),
        Some("changed")
    );
}

#[tokio::test]
async fn goal_mode_bills_a_separate_reviewer_and_resumes_after_a_quota_change() {
    let mut setup = options();
    setup["limits"]["quotas"] = json!({
        "claude": {"usd": 3, "workers": 1}, "codex": {"usd": 0, "workers": 1}
    });
    let world = one(setup).await;
    let script = Script::default();
    let mut engine = script.open(&world, &[]).await;
    assert_eq!(within(engine.run()).await, Outcome::Waiting(Stuck::Budget));
    assert_eq!(script.seen.lock().unwrap().len(), 1);
    let mut quotas = engine.board().spec.limits.quotas.clone();
    quotas.get_mut("codex").unwrap().usd = 1.0;
    drop(engine);
    world.tell(Command::Quotas { quotas });
    let mut engine = script.open(&world, &[OK]).await;
    assert_eq!(
        within(engine.run()).await,
        Outcome::Done,
        "{}",
        world.story()
    );
    let replayed = Board::replay(&world.events()).unwrap();
    assert_eq!(replayed.charges["claude"], 0.25);
    assert_eq!(replayed.charges["codex"], 0.125);
    assert_eq!(replayed.spent_usd(), 0.375);
    assert_eq!(script.seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn goal_mode_routes_a_planned_ticket_to_the_other_agent_and_records_why() {
    const PROPOSAL: &str = r#"{"title":"Tests","note":"","add":[{"id":"a","title":"Test a","instructions":"write a/x 1\ncost 0.25","write":["a"],"checks":[{"name":"exists","run":"test -f a/x"}]}],"remove":[],"change":[]}"#;
    let world = world(
        json!({
            "executor":"claude","team":["codex"],
            "limits":{"workers":4,"budget_usd":9,"quotas":{
                "claude":{"usd":7,"workers":2}, "codex":{"usd":2,"workers":2}
            }}
        }),
        &[],
    )
    .await;
    let script = Script::default();
    world.tell(Command::Request {
        text: "Write a/x".into(),
        about: vec![],
    });
    let mut engine = script.open(&world, &[PROPOSAL]).await;
    assert_eq!(within(engine.run()).await, Outcome::Paused);
    assert_eq!(engine.board().tickets.len(), 1, "{}", world.story());
    assert_eq!(engine.board().executor_of(0), "claude");
    let mut quotas = engine.board().spec.limits.quotas.clone();
    quotas.get_mut("claude").unwrap().usd = 0.0;
    drop(engine);
    world.tell(Command::Quotas { quotas });
    world.tell(Command::Mode {
        mode: Mode::Running,
    });
    let mut engine = script.open(&world, &[]).await;
    assert_eq!(
        within(engine.run()).await,
        Outcome::Done,
        "{}",
        world.story()
    );
    let board = Board::replay(&world.events()).unwrap();
    assert_eq!(board.executor_of(0), "codex");
    assert_eq!(board.charges["codex"], 0.25);
    assert_eq!(board.charges["claude"], 0.125);
    let events = story(&world.events(), "a");
    assert!(events
        .iter()
        .any(|entry| entry.what == What::Routed && entry.text == "codex"));
}
