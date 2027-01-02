//! Turns what the user wants into tickets.
//!
//! One agent reads the project and answers with a list of tickets instead of
//! changing files. The list goes through the same checks as a goal file, and what
//! is wrong with it goes back to the agent, which still knows why it cut the work
//! the way it did.
//!
//! The plan decides how fast many agents can be. Published experiments agree that
//! agents who have to agree with each other while they work lose most of the gain
//! (docs/research/large-scale-agents.md, section 4). So the prompt asks for shared
//! interfaces first, and then for tickets that nobody has to wait for.
//!
//! In a large project, a few cheap agents look around first ([`explore`]). Reading
//! is what many can do at once without getting in each other's way. And if the work
//! is too much for one plan, the planner divides it into areas, and each of them
//! gets a planner of its own ([`areas`]).

mod areas;
mod explore;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::activity::{self, Act};
use super::board::{Board, Phase, Planning, Request, Ticket};
use super::brought::remove_tree;
use super::checks::needs::Need;
use super::checks::quality::{self, Gap};
use super::checks::CheckRunner;
use super::engine::{run_in_time, share_of_time};
use super::executor::{End, Executor, Input, Report, Turn};
use super::journal::{now_ms, Cause, PlanOutcome, Step};
use super::pictures;
use super::prompts;
use super::remarks;
use super::repo::{headline, shorten, Hub};
use super::scope::{Scope, Verdict};
use super::services::FILE;
use super::spec::{Check, DesignDecision, Edit, HighRisk, Mandate, TicketSpec};
use super::store::Store;
use areas::Area;

/// Not a valid ticket name, so it can never be one.
pub const STEP: &str = "_plan";
/// Answers that may be sent back for correction.
const REPAIRS: u32 = 2;
/// More in one answer get shallow, and the first results teach the next plan.
const MOST_TICKETS: usize = 60;
/// Of a long list of existing tickets, only so much is shown.
const LISTED: usize = 200;
const DESCRIPTION: usize = 300;
/// Bytes for tickets in full. A planner that sees only the beginning of a ticket
/// cannot change it, and adds another one that reworks its result instead.
const IN_FULL: usize = 60_000;
const PART_OF_BUDGET: f64 = 0.1;
/// Bytes of the files that a change goes through. One agent has read them in no time.
/// Measured with half as much, see [`HOW_TO_CUT`].
const SMALL: u64 = 30_000;

/// Everything needed to plan apart from the engine.
pub struct Job {
    guard: crate::oversight::context::Guard,
    store: Store,
    hub: Hub,
    checks: Arc<CheckRunner>,
    executor: Arc<dyn Executor>,
    /// The goal when the work on the plan began.
    board: Board,
    request: Request,
    /// For all agents that take part.
    cap_usd: f64,
    deadline: u64,
    pub session: String,
}

pub struct Planned {
    pub outcome: PlanOutcome,
    pub bill: Bill,
}

/// What everybody who takes part in a plan has cost.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bill {
    pub window: Option<super::allocation::Window>,
    pub limited: Option<Option<u64>>,
    pub usd: f64,
    /// Somebody was cut off before they could say, and their part is a guess.
    pub estimated: bool,
}

impl std::ops::AddAssign for Bill {
    fn add_assign(&mut self, other: Self) {
        self.window = other.window.or(self.window);
        self.limited = other.limited.max(self.limited);
        self.usd += other.usd;
        self.estimated |= other.estimated;
    }
}

impl Job {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: &Store,
        hub: Hub,
        checks: Arc<CheckRunner>,
        executor: Arc<dyn Executor>,
        board: &Board,
        request: &Request,
        cap_usd: f64,
        deadline: u64,
    ) -> Self {
        Self {
            guard: crate::oversight::context::Guard::load(std::path::Path::new(&board.workspace)),
            store: store.clone(),
            hub,
            checks,
            executor,
            board: board.clone(),
            request: request.clone(),
            cap_usd,
            deadline,
            session: uuid::Uuid::new_v4().to_string(),
        }
    }

    pub async fn run(self, stop: watch::Receiver<bool>) -> Planned {
        let mut bill = Bill::default();
        let outcome = match self.plan(&stop, &mut bill).await {
            Ok((edit, note)) => PlanOutcome::Ready { edit, note },
            Err(why) => PlanOutcome::Failed { why },
        };
        Planned { outcome, bill }
    }

    async fn plan(
        &self,
        stop: &watch::Receiver<bool>,
        bill: &mut Bill,
    ) -> Result<(Edit, String), String> {
        // One first request, one planning session. A large repository or a
        // model asking for sub-planners must not expand that permission.
        let single = self.board.first_plan();
        let seen = if single {
            String::new()
        } else {
            explore::look_around(self, stop, bill).await
        };
        let mut format = schema(true);
        if single {
            format["properties"]["areas"]["maxItems"] = json!(0);
        }
        let mut turn = self.turn(STEP, prompt(&self.board, &self.request, &seen), format);
        turn.session.clone_from(&self.session);
        turn.cap_usd = self.cap_usd - bill.usd;
        let files = self.hub.sizes(&self.board.head).await;
        let files = files.map_err(|error| error.to_string())?;
        let cut = self
            .ask(
                turn,
                |text| read(&self.board, text),
                |cut| Review {
                    needs: needs(
                        &self.board,
                        &cut.edit,
                        cut.edit.add.iter().chain(&cut.edit.change),
                    ),
                    // What the user has seen and agrees with stays as it is.
                    doubt: match self.request.before {
                        _ if !self.board.spec.limits.quotas.is_empty() => None,
                        Some(_) => None,
                        None => divided_for_nothing(&self.board, &self.request.text, cut, &files),
                    },
                },
                stop,
                bill,
            )
            .await?;
        let (mut edit, note) = if cut.areas.is_empty() {
            (cut.edit, cut.note)
        } else {
            areas::plan(self, cut, stop, bill).await?
        };
        // The draft should account for what planning itself just used. The
        // authoritative invoice reaches the live board through PlanEnded.
        if self.board.spec.limits.quotas.is_empty() {
            distribute(&self.board, &mut edit)?;
        } else {
            let mut paid = self.board.clone();
            let lead = paid.spec.executor.clone();
            paid.updated_at = now_ms();
            *paid.charges.entry(lead.clone()).or_default() += bill.usd;
            if let Some(window) = bill.window {
                paid.windows.insert(lead, window);
            }
            distribute(&paid, &mut edit)?;
        }
        Ok((edit, note))
    }

    /// People watch the records of the planner. What it has others do is part of it.
    fn announce(&self, text: &str) {
        activity::note(&records(&self.store, &self.request), 1, Act::Other, text);
    }

    /// For an agent that reads and answers. `name` is not a valid ticket name.
    fn turn(&self, name: &str, text: String, schema: Value) -> Turn {
        let spec = &self.board.spec;
        let step = Step {
            ticket: name.to_string(),
            attempt: number(&self.request),
            turn: 1,
        };
        let dir = self.store.tree(name, step.attempt);
        Turn {
            round: 1,
            environment: self.hub.environment(&dir),
            dir,
            session: uuid::Uuid::new_v4().to_string(),
            input: Input::Start(text),
            instructions: self.request.wish(),
            model: spec.planning_model.clone().or(spec.model.clone()),
            mandate: Mandate {
                write: Vec::new(),
                unlock: Vec::new(),
                network: Vec::new(),
                // It is there to read. Nothing in that deserves a question.
                high_risk: HighRisk::Deny,
                budget_usd: None,
                timeout_seconds: None,
            },
            protected: spec.protected.clone(),
            local_ports: spec.agents_use_ports(),
            // To try what it wants to use in a check. Nobody has agreed to more yet.
            own_ports: false,
            cap_usd: self.cap_usd,
            deadline: self.deadline,
            records: self.store.records(name, step.attempt),
            running: self.store.running(),
            schema: Some(schema),
            step,
        }
    }

    /// Let an agent answer until the answer can be used, in a copy of the project
    /// of its own: it may run whatever helps it to understand. `review`: what to look
    /// at in an answer that can be read.
    async fn ask<T>(
        &self,
        turn: Turn,
        read: impl Fn(&str) -> Result<T, Trouble>,
        review: impl Fn(&T) -> Review,
        stop: &watch::Receiver<bool>,
        bill: &mut Bill,
    ) -> Result<T, String> {
        let dir = turn.dir.clone();
        let prepare = async {
            fs::create_dir_all(dir.parent().unwrap_or(&dir))?;
            if let Some(folder) = turn.records.parent() {
                fs::create_dir_all(folder)?;
            }
            self.hub.make_tree(&dir, &self.board.head).await
        };
        let result = match prepare.await {
            Ok(()) => self.converse(turn, read, review, stop, bill).await,
            Err(error) => Err(format!("no working directory: {error}")),
        };
        remove_tree(dir).await;
        result
    }

    async fn converse<T>(
        &self,
        mut turn: Turn,
        read: impl Fn(&str) -> Result<T, Trouble>,
        review: impl Fn(&T) -> Review,
        stop: &watch::Receiver<bool>,
        bill: &mut Bill,
    ) -> Result<T, String> {
        let all = turn.cap_usd;
        let mut stop = stop.clone();
        let mut has_doubted = false;
        let mut last_gap = None;
        let mut spent = 0.0;
        loop {
            let began = now_ms();
            let report = run_in_time(
                &self.guard,
                crate::oversight::context::Source::Planner,
                self.executor.as_ref(),
                turn.clone(),
                &mut stop,
            )
            .await;
            // The cost of a session includes its earlier turns.
            let so_far = report.session_usd.unwrap_or_else(|| {
                spent + turn.cap_usd * share_of_time(began, turn.deadline, now_ms())
            });
            *bill += Bill {
                window: report.window,
                limited: match &report.end {
                    End::RateLimited { until, .. } => Some(*until),
                    _ => None,
                },
                usd: (so_far - spent).max(0.0),
                estimated: report.session_usd.is_none()
                    || super::vendors::chat::estimated(self.executor.id()),
            };
            spent = so_far;
            let left = all - spent;
            let is_over = turn.step.turn > REPAIRS || left < all * 0.05;
            let problem = match answer(&report).and_then(|text| read(&text)) {
                Ok(answer) if is_over => return Ok(answer),
                Ok(answer) => {
                    let Review { needs, doubt } = review(&answer);
                    // Agents bring programs of their own along: Codex has an `rg` that
                    // works for its planner, but for no check. If it keeps to that, the
                    // user hears of it when the ticket is due.
                    let missing = self.checks.what_is_missing(&turn.dir, &needs).await;
                    let missing = (!missing.is_empty()).then(|| {
                        format!(
                            "{} Checks do not have every program that you have. Use another one, \
                             and if there is none, leave that part out and say in the note what \
                             the user has to install",
                            missing.join(" ")
                        )
                    });
                    // Whoever answers the same again has a reason.
                    let doubt = doubt.filter(|_| !has_doubted);
                    has_doubted |= doubt.is_some();
                    let problems: Vec<String> = missing.into_iter().chain(doubt).collect();
                    if problems.is_empty() {
                        return Ok(answer);
                    }
                    problems.join(". ")
                }
                Err(Trouble::Evidence(gap)) => {
                    // A second identical diagnosis is a reason to stop, not
                    // to spend the remainder of the user's planning budget.
                    if last_gap.replace(gap) == Some(gap) {
                        return Err(WEAK_CHECK.to_owned());
                    }
                    WEAK_CHECK.to_owned()
                }
                Err(Trouble::Plan(problem)) => problem,
                Err(Trouble::End(why)) => return Err(why),
            };
            if is_over {
                return Err(format!("the plan cannot be used: {problem}"));
            }
            turn.cap_usd = left;
            turn.step.turn += 1;
            turn.input = Input::Continue(format!(
                "This plan cannot be used: {problem}.\n\nCorrect it and answer again with the \
                 whole plan, not only the part that was wrong."
            ));
        }
    }
}

/// The most that all agents of one plan may cost together. Large goals need several
/// planners, and saving there makes every ticket more expensive.
pub fn ceiling(board: &Board) -> f64 {
    let part = board.budget_usd.map_or(0.0, |all| all * PART_OF_BUDGET);
    board.spec.limits.ticket_budget_usd.max(part)
}

/// Numbers of records are never used twice.
fn number(request: &Request) -> u32 {
    request.id as u32
}

/// Where files about the work on a request go.
pub fn records(store: &Store, request: &Request) -> PathBuf {
    store.records(STEP, number(request))
}

/// What there is to say about an answer that can be read.
#[derive(Default)]
struct Review {
    /// Programs that have to be here for it, with the names of the checks.
    needs: Vec<(String, Need)>,
    /// Said once: the answer could be better, but the planner may know why it is not.
    doubt: Option<String>,
}

enum Trouble {
    /// The agent can put it right.
    Plan(String),
    Evidence(Gap),
    End(String),
}

fn answer(report: &Report) -> Result<String, Trouble> {
    let end = |why: &str| Err(Trouble::End(why.to_string()));
    match &report.end {
        End::Claimed { summary } => Ok(summary.clone()),
        End::Interrupted => end("it was stopped"),
        End::Asked(ask) => end(&format!("it wanted to run '{}'", ask.action)),
        End::SessionLost => end("its session was lost"),
        End::RateLimited { detail, .. } => end(&format!("the service said: {detail}")),
        End::NotReady { detail } => end(detail),
        End::Failed { cause, detail } => match cause {
            Cause::TimedOut => end("it took too long"),
            Cause::OverBudget => end("it reached its limit before it was done"),
            _ if detail.is_empty() => end(cause.describe()),
            _ => end(&shorten(detail, 500)),
        },
    }
}

/// What the agent answers with. Flat on purpose: every level of nesting is one
/// more place to get wrong, and limits are the user's to set, not the planner's.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    #[serde(default)]
    title: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    add: Vec<Draft>,
    #[serde(default)]
    change: Vec<Draft>,
    #[serde(default)]
    remove: Vec<String>,
    /// Parts that others turn into tickets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    areas: Vec<Area>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    id: String,
    title: String,
    instructions: String,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    relies_on: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    promise: String,
    write: Vec<String>,
    checks: Vec<Check>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    look_at: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decision: Option<DesignDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
}

/// What a planner has decided, checked as far as that is possible yet.
struct Cut {
    edit: Edit,
    note: String,
    areas: Vec<Area>,
    /// Tickets that come after a whole area: position in `edit.add`, and its name.
    after: Vec<(usize, String)>,
}

/// `whole`: for the planner that sees everything, and not only an area.
pub(super) fn schema(whole: bool) -> Value {
    let texts = json!({"type": "array", "items": {"type": "string"}});
    let ticket = json!({
        "type": "object",
        "additionalProperties": false,
        "required": [
            "id", "title", "instructions", "depends_on", "relies_on", "promise", "write", "checks",
        ],
        "properties": {
            "id": {"type": "string", "pattern": "^[a-z0-9][a-z0-9_.-]{0,59}$"},
            "title": {"type": "string"},
            "instructions": {"type": "string"},
            "depends_on": texts,
            "relies_on": texts,
            "promise": {"type": "string"},
            "write": texts,
            "checks": {"type": "array", "minItems": 1, "items": {
                "type": "object",
                "additionalProperties": false,
                "required": ["name", "run"],
                "properties": {
                    "name": {"type": "string"},
                    "run": {"type": "string"},
                    "timeout_seconds": {"type": "integer", "minimum": 1},
                    "localhost": {"type": "boolean"},
                },
            }},
            "look_at": texts,
            "decision": {
                "type": "object",
                "additionalProperties": false,
                "required": ["choice", "alternative", "reason", "impact", "reversibility"],
                "properties": {
                    "choice": {"type": "string"},
                    "alternative": {"type": "string"},
                    "reason": {"type": "string"},
                    "impact": {"type": "string"},
                    "reversibility": {"type": "string", "enum": ["reversible", "hard_to_reverse", "irreversible", "unknown"]},
                },
            },
            "model": {"type": "string"},
        },
    });
    let tickets = json!({"type": "array", "items": ticket});
    if !whole {
        return json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["note", "add"],
            "properties": {"note": {"type": "string"}, "add": tickets},
        });
    }
    let areas = json!({"type": "array", "maxItems": areas::MOST, "items": {
        "type": "object",
        "additionalProperties": false,
        "required": ["id", "title", "wish", "write"],
        "properties": {
            "id": {"type": "string", "pattern": "^[a-z0-9][a-z0-9-]{0,19}$"},
            "title": {"type": "string"},
            "wish": {"type": "string"},
            "write": texts,
        },
    }});
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "note", "add", "change", "remove", "areas"],
        "properties": {
            "title": {"type": "string"},
            "note": {"type": "string"},
            "add": tickets,
            "change": tickets,
            "remove": texts,
            "areas": areas,
        },
    })
}

// A repair stays in the same planning session and its existing limits.
// Unlike a suggestion, bad evidence is rejected even on the final attempt.
const WEAK_CHECK: &str = "A check always succeeds, only prints text or ignores failure. Check an observable result and fail when it is wrong.";

fn require_evidence(ticket: &TicketSpec) -> Result<(), Trouble> {
    if let Some(gap) = quality::gap(&ticket.checks) {
        return Err(Trouble::Evidence(gap));
    }
    Ok(())
}

fn read(board: &Board, text: &str) -> Result<Cut, Trouble> {
    let plan = |problem: String| Trouble::Plan(problem);
    let answer: Answer =
        serde_json::from_str(text).map_err(|error| plan(format!("it is not readable: {error}")))?;
    let title = answer.title.trim();
    if board.first_plan() && !answer.areas.is_empty() {
        return Err(plan("Plan the tickets yourself. Leave areas empty.".into()));
    }
    areas::check(board, &answer.areas).map_err(plan)?;
    let mut edit = Edit {
        // Only the first plan names the goal. After that the user knows it by its
        // title, and a planner who adds something small would name it after that.
        title: (!board.tickets.iter().any(Ticket::is_wanted) && !title.is_empty())
            .then(|| headline(title)),
        add: answer.add.into_iter().map(new_ticket).collect(),
        follow_up_of: None,
        change: answer
            .change
            .into_iter()
            .map(|draft| changed_ticket(board, draft))
            .collect::<Result<_, _>>()
            .map_err(plan)?,
        remove: answer.remove,
    };
    for ticket in edit.add.iter().chain(&edit.change) {
        require_evidence(ticket)?;
    }
    let nothing = edit.add.is_empty() && edit.change.is_empty() && edit.remove.is_empty();
    if nothing && answer.areas.is_empty() {
        return Err(Trouble::End(match answer.note.trim() {
            "" => "it found nothing to do".to_string(),
            note => note.to_string(),
        }));
    }
    let started = |name: &&String| {
        let index = board.position(name);
        index.is_some_and(|index| board.tickets[index].attempt > 0)
    };
    let mut mentioned = edit
        .change
        .iter()
        .map(|ticket| &ticket.id)
        .chain(&edit.remove);
    if let Some(name) = mentioned.find(started) {
        return Err(plan(format!(
            "'{name}' has been started, and only tickets that nobody has started on can be \
             changed or removed. Add a ticket that follows it instead"
        )));
    }
    let after = areas::take_out(&mut edit, &answer.areas);
    board.with(&edit).map_err(plan)?;
    Ok(Cut {
        edit,
        note: answer.note.trim().to_string(),
        areas: answer.areas,
        after,
    })
}

/// One change to a few small files that was cut into tickets which build on the first
/// one. The rules of the planner say what to do then, but a cheap model that is
/// told to plan the work of several agents finds work for several agents. Asked how
/// long one agent would need, it said an hour for what takes two minutes. So nobody
/// asks it: the engine looks at the plan and at the files.
fn divided_for_nothing(
    board: &Board,
    wish: &str,
    cut: &Cut,
    files: &[(String, u64)],
) -> Option<String> {
    let tickets = &cut.edit.add;
    if tickets.len() < 3 || !cut.areas.is_empty() {
        return None;
    }
    let builds_on = |first: &TicketSpec| {
        let mut known = vec![first.id.as_str()];
        // Each round finds one more, or there is none.
        while let Some(next) = tickets.iter().find(|ticket| {
            let mut before = ticket.depends_on.iter().chain(&ticket.relies_on);
            !known.contains(&ticket.id.as_str()) && before.any(|id| known.contains(&id.as_str()))
        }) {
            known.push(&next.id);
        }
        known.len()
    };
    let first = tickets
        .iter()
        // One that only tidies up a text stands beside the others in many plans.
        .find(|ticket| builds_on(ticket) * 4 >= tickets.len() * 3)?;

    // Something new says nothing about its size, so this is only about what is there.
    let mut touched = vec![false; files.len()];
    let mut changing = 0;
    for ticket in tickets {
        let scope = Scope::new(&ticket.mandate.write, &[], &board.spec.protected).ok()?;
        let mut changes = false;
        for ((path, _), touched) in files.iter().zip(&mut touched) {
            if scope.judge(path) == Verdict::Allowed {
                (*touched, changes) = (true, true);
            }
        }
        changing += usize::from(changes);
    }
    let sizes = files.iter().zip(touched).filter(|(_, touched)| *touched);
    let bytes: u64 = sizes.map(|((_, bytes), _)| bytes).sum();
    (changing * 2 > tickets.len() && bytes <= SMALL).then(|| {
        // The words of the user come first, also in the order of the sentences: with the
        // exception at the end, a cheap model made one ticket for whoever had asked for
        // several agents.
        format!(
            "it may be divided for nothing. Read again what the user wants:\n\n{}\n\nIf these words \
             ask for several agents, or for work in parts, then that decides it: answer with the \
             same tickets again, whatever follows here. If they do not: the other tickets build \
             on '{}', and the files that they change have only {} kB together. One agent does \
             such a change in a few minutes. A team is no sooner done, gets no more of it right, \
             and costs more than twice as much, because each of its agents first has to \
             understand the same thing. So make ONE ticket of it, with the tests and documents, \
             unless it is far more work than that",
            prompts::quoted(wish.trim()),
            first.id,
            bytes.div_ceil(1000),
        )
    })
}

/// What the checks of `tickets` need, once `edit` is on the list.
fn needs<'a>(
    board: &Board,
    edit: &Edit,
    tickets: impl IntoIterator<Item = &'a TicketSpec>,
) -> Vec<(String, Need)> {
    let Ok(board) = board.with(edit) else {
        return Vec::new();
    };
    let found = tickets
        .into_iter()
        .filter_map(|ticket| board.position(&ticket.id));
    found.flat_map(|index| board.needs(index)).collect()
}

/// Assign after assembling all areas, so three independent parts can go to
/// three different agents even if a planner described each part separately.
/// Preserve the graph and the user's earlier choices. No extra tickets are
/// invented to fill seats. The scheduler still owns conflicts and budgets.
fn distribute(board: &Board, edit: &mut Edit) -> Result<(), String> {
    let team = &board.spec.team;
    if team.is_empty() || edit.add.is_empty() {
        return Ok(());
    }
    let planned = board.with(edit)?;
    let mut order = (0..edit.add.len()).collect::<Vec<_>>();
    order.sort_by_key(|&at| {
        let index = planned
            .position(&edit.add[at].id)
            .expect("validated new ticket");
        (
            planned.tickets[index].waiting_for != 0,
            std::cmp::Reverse(planned.chain(index)),
        )
    });
    let allocations = board.allocations(board.updated_at);
    let mut assigned = vec![0; team.len() + 1];
    for (slot, at) in order.into_iter().enumerate() {
        let ticket = &mut edit.add[at];
        let mut which = slot % (team.len() + 1);
        if !allocations.is_empty() {
            if ticket.model.is_some() {
                continue;
            }
            let mut best = 0.0;
            for (i, a) in allocations.iter().take(assigned.len()).enumerate() {
                let score = a.weight(assigned[i]);
                if a.resting_until.is_none() && score > best {
                    best = score;
                    which = i;
                }
            }
            assigned[which] += 1;
        }
        if which > 0 {
            ticket.executor = Some(team[which - 1].clone());
            // Model names supplied by the planner belong to its own program.
            ticket.model = None;
        }
        board.spec.validate_ticket(ticket)?;
    }
    Ok(())
}

fn new_ticket(draft: Draft) -> TicketSpec {
    TicketSpec {
        id: draft.id,
        title: draft.title,
        instructions: draft.instructions,
        // Who gets to see the project is the user's to decide.
        executor: None,
        depends_on: draft.depends_on,
        relies_on: draft.relies_on,
        promise: Some(draft.promise).filter(|promise| !promise.trim().is_empty()),
        model: draft.model,
        mandate: Mandate {
            write: draft.write,
            // Protected files and the network are the user's to give.
            unlock: Vec::new(),
            network: Vec::new(),
            high_risk: HighRisk::Ask,
            budget_usd: None,
            timeout_seconds: None,
        },
        checks: draft.checks,
        look_at: draft.look_at,
        decision: draft.decision,
        allow_no_changes: false,
    }
}

/// What the planner does not know of, such as limits the user has set, stays.
fn changed_ticket(board: &Board, draft: Draft) -> Result<TicketSpec, String> {
    let index = board
        .position(&draft.id)
        .ok_or_else(|| format!("it changes '{}', which does not exist", draft.id))?;
    let old = board.ticket_spec(index).clone();
    let mut new = new_ticket(draft);
    for check in &mut new.checks {
        let known = old.checks.iter().find(|known| known.name == check.name);
        check.localhost |= known.is_some_and(|known| known.localhost);
    }
    Ok(TicketSpec {
        executor: old.executor,
        model: new.model.or(old.model),
        mandate: Mandate {
            write: new.mandate.write,
            ..old.mandate
        },
        allow_no_changes: old.allow_no_changes,
        ..new
    })
}

/// `seen`: what others have looked up for it.
fn prompt(board: &Board, request: &Request, seen: &str) -> String {
    let before = request.before.as_deref();
    let mut text = format!(
        "You plan the work of several coding agents on the project in your current directory. Read \
         what you need to understand it, then answer with a list of tickets. Do not do the work \
         yourself, and do not change files.\n\
         \n\
         # What the user wants\n\
         \n\
         {wish}\n",
        wish = before.unwrap_or(request).text.trim(),
    );
    if before.is_some() {
        text.push_str(&format!(
            "\nYou have suggested tickets for that. They are at the end of this message. The user \
             has read them and wants something to be different:\n\
             \n\
             {}\n\
             \n\
             Answer with the whole suggestion again, not only with what is new. The user agrees \
             with what they say nothing about, so keep that as it is, word for word and with the \
             same ids.\n",
            request.text.trim()
        ));
    }
    if [Some(request), before]
        .iter()
        .flatten()
        .any(|it| it.text.contains(pictures::MARK))
    {
        text.push_str(
            "\nLook at every picture before you plan. An agent hears of a picture only from its \
             ticket, so copy the line about it into the instructions of each ticket whose agent \
             has to see it.\n",
        );
    }
    let suggested = request.suggestion();
    let is_there = |name: &&String| {
        let index = board.position(name);
        index.is_some_and(|index| board.tickets[index].is_wanted())
            || suggested.is_some_and(|edit| edit.add.iter().any(|ticket| ticket.id == **name))
    };
    let names: Vec<&String> = request.about.iter().filter(is_there).collect();
    let about: Vec<usize> = names
        .iter()
        .filter_map(|name| board.position(name))
        .filter(|&index| board.tickets[index].is_wanted())
        .collect();
    if !names.is_empty() {
        let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
        text.push_str(&format!(
            "\nThis is about these tickets, which are described below: {}\n",
            names.join(", ")
        ));
    }
    if !board.guidance.is_empty() {
        let told: Vec<String> = board
            .guidance
            .iter()
            .map(|note| format!("- {}", note.text))
            .collect();
        text.push_str(&format!(
            "\nAll agents have been told, so tickets need not repeat it:\n\n{}\n",
            told.join("\n")
        ));
    }

    let known = remarks::for_planner(board);
    if !known.is_empty() {
        let known: Vec<String> = known.iter().map(|known| known.describe()).collect();
        text.push_str(&format!(
            "\n# What agents found out while they worked\n\nNobody has checked this, so look at the \
             files named there before you build on it.\n\n{}\n",
            known.join("\n")
        ));
    }

    if !seen.is_empty() {
        text.push_str(&format!(
            "\n# What others have looked up for you\n\nThey read the same files as you have. Look \
             again yourself where your plan depends on it.\n\n{seen}\n"
        ));
    }
    text.push_str(&conditions(board));
    text.push_str(HOW_TO_CUT);
    text.push_str(&format!(
        "\n# Your answer\n\
         \n\
         - `add`: new tickets, at most {MOST_TICKETS}.\n\
         {FIELDS}\
         - `change`: existing tickets with their new contents, in full.\n\
         - `remove`: ids of existing tickets that are not needed any more.\n\
         {areas}\
         - `title`: a short title for the whole goal.\n\
         - `note`: what the user should know before the work starts, in a few sentences: what you \
         assumed, what you left out, what they have to do themselves. If nothing, leave it \
         empty.\n\
         \n\
         Write all of it in the language in which the user wrote the wish at the top, and in no \
         other one.\n",
        areas = if board.first_plan() {
            "- `areas`: return an empty array. Plan all tickets yourself.\n".to_owned()
        } else {
            areas::explain().to_owned()
        },
    ));

    let others = (0..board.tickets.len())
        .filter(|&index| board.tickets[index].is_wanted() && !about.contains(&index));
    // Those the wish is about come first, so there is always room for them.
    let listed: Vec<usize> = about.iter().copied().chain(others).collect();
    if !listed.is_empty() {
        let mut room = IN_FULL;
        let mut cut = false;
        let lines: Vec<String> = listed
            .iter()
            .take(LISTED)
            .map(|&index| {
                if board.tickets[index].attempt > 0 {
                    return in_short(board, index);
                }
                let full = in_full(board, index);
                if full.len() > room {
                    cut = true;
                    return in_short(board, index);
                }
                room -= full.len();
                full
            })
            .collect();
        text.push_str(
            "\n# Tickets there are already\n\
             \n\
             Your files have the work of the integrated ones. You can change or remove those that \
             nobody has started on. If the wish is about something that one of them does, change it \
             and what builds on it, instead of adding a ticket that reworks the result later. Leave \
             the others as they are.\n",
        );
        if cut {
            text.push_str(
                "There are too many to show all of them in full. Leave those alone of which you \
                 see only the beginning. If they need a change, name them in the note, so that the \
                 user can ask you about them.\n",
            );
        }
        text.push_str(&format!("\n{}\n", lines.join("\n")));
        if listed.len() > LISTED {
            text.push_str(&format!("- and {} more\n", listed.len() - LISTED));
        }
    }
    if let Some(Planning::Ready { edit, note }) = before.map(|before| &before.state) {
        let drafts = |list: &[TicketSpec]| list.iter().map(draft_of).collect();
        let last = Answer {
            title: String::new(),
            note: note.clone(),
            add: drafts(&edit.add),
            change: drafts(&edit.change),
            remove: edit.remove.clone(),
            areas: Vec::new(),
        };
        let json = serde_json::to_string(&last).unwrap_or_default();
        text.push_str(&format!(
            "\n# Your last suggestion\n\nNothing of it is on the list yet.\n\n{json}\n"
        ));
    }
    text
}

/// What a planner has to know about how its tickets are worked on.
fn conditions(board: &Board) -> String {
    let limits = &board.spec.limits;
    let parallel = if limits.quotas.is_empty() {
        ""
    } else {
        "Goal mode: maximize useful parallel work. Split independent, separately testable parts into tickets with disjoint write paths. Use only real dependencies. Leave model unset for automatic allocation. Do not invent filler tickets or expand the user's scope.\n"
    };
    format!(
        "\n# How the tickets are worked on\n{parallel}\
         \n\
         - Up to {workers} agents work at the same time, each on one ticket and in its own copy of \
         the files. They cannot talk to each other. What an agent has to know must be in its \
         ticket or in the project.\n\
         - A ticket starts when everything in its `depends_on` is integrated, and then has that \
         work in its files.\n\
         - Tickets in its `relies_on` need not be finished. Their `promise` is enough to begin, and \
         its agent is told what it says. Its checks run once they are integrated, together with \
         their work.\n\
         - Two tickets that may write the same file never run at the same time.\n\
         - The system runs a ticket's checks on a clean copy and without a network. {ignored} A \
         check passes if its command exits with 0. Try commands you are not sure about.\n\
         - If a check opens a port on this computer, for example because its tests start a \
         server, set `localhost` to true for it, or it will be refused. The user sees that and \
         agrees to it with the plan. Programs that already run on this computer stay out of reach.\n\
         - Nothing can be installed. If the work needs a package that is not there, leave that part \
         out and say in the note what the user has to install before you can plan it.\n\
         - An agent has {minutes} minutes for a ticket.\n\
         {surroundings}{rules}",
        surroundings = prompts::surroundings(board)
            + &match &board.spec.services {
                Some(_) => prompts::services(board),
                None => format!(
                    "- Checks have no database and no other server next to them, unless the user \
                     describes it in `{FILE}`. If the work cannot be judged without one, say so \
                     in the note.\n"
                ),
            },
        rules = match &board.rules[..] {
            [] => String::new(),
            rules => prompts::follow_rules(&rules.iter().map(String::as_str).collect::<Vec<_>>()),
        },
        workers = board.workers,
        ignored = match prompts::installed(board) {
            Some(folders) => format!("Of what git ignores, only this is there: {folders}."),
            None => "Files that git ignores, such as build results, are not there.".to_string(),
        },
        minutes = (limits.timeout_seconds / 60).max(1),
    )
}

/// Rules 4 and 8 come from trials with a real, cheap model (experiments/speed-openai.json
/// and docs/chapters/tickets.html). Of forty modules that have nothing to do with each
/// other, sixteen agents made more right than one, 2.7 times as fast. A change all
/// through a small program was the opposite: in tickets it was no sooner done and cost
/// twice as much, and the plan came on top. An agent that was asked to compare a result
/// with its description said that nothing differed when eight of nine parts were wrong,
/// so the last one has to write tests. After a single ticket, it took 70% more time and
/// money, and sixteen runs did not show that this is worth it. Without the last sentence
/// of rule 8, forty independent modules got up to twenty-two of such looks.
const HOW_TO_CUT: &str = "\n# How to cut the work\n\
         \n\
         Start with the outcome the user should observe. For a bug, describe the failing path \
         and how to reproduce it. Check the outcome and a relevant failure case. Never count \
         a success message, a build alone or an ignored failure as proof of behavior. List \
         subjective or unavailable checks in `look_at` with steps and the expected result. For a \
         rule that must hold across several actions, exercise different reproducible operation \
         sequences against the implementation and assert the rule after each action.\n\
         1. If tickets have to agree on something, such as an interface, a data format or a file \
         layout, decide it now. Write it into the `promise` of the one ticket that makes it, exact \
         enough to write code against without seeing it. The others name that ticket in \
         `relies_on`, and all of them are worked on at the same time.\n\
         2. Use `depends_on` only for tickets that cannot begin without the files of another one, \
         for example after code was moved. Long lines of tickets are slow, however many agents \
         there are.\n\
         3. Give every ticket its own files. Where many tickets would have to touch the same \
         file, such as an index or a list of routes, let one last ticket do that.\n\
         4. First decide whether to divide the work at all. What counts is how much its parts \
         need one another.\n\
         \u{20}  - One change that goes through the files of a small program, or parts that all need \
         the same new thing: if one good agent could do it in about ten minutes, make ONE ticket of \
         all of it, tests and documents included. You see it in your draft: most tickets rely on \
         the first one, and a last one has to make everything fit. One agent that knows \
         everything is done as soon as such a team, for half the cost or less.\n\
         \u{20}  - Parts that can be built and tried without knowing each other, such as separate \
         modules or pages: divide them, also if one agent could do all of them in a few minutes. \
         Make one or two tickets for each agent that can work at the same time, if there are \
         that many parts, and put the smallest parts together: with fewer, agents have nothing \
         to do, and cut finer, it gets no faster, but every ticket costs something before its \
         first line is written.\n\
         \u{20}  - Larger work: tickets that take an agent 5 to 20 minutes and are easy to judge. \
         Agents are faster than you may think: a small module with its tests takes them less than \
         a minute.\n\
         \u{20}  If the user wants it done in parts, or by several agents, do that.\n\
         5. Every check must fail before the work and pass after it. Prefer tests that the ticket \
         adds, and add the project's own tests or linter if they run without a network.\n\
         6. Run every kind of command that you use in a check once yourself, on something that \
         exists already, such as one of the project's tests. Agents cannot change their checks, so \
         one that never works here stops everybody who has it.\n\
         7. If the user or a file of the project describes how something has to behave, do not \
         retell it. Name the file and the part of it that the ticket is about, and say that it \
         counts. What you leave out in your own words is lost, and nobody notices.\n\
         8. If several tickets together have to fit one description, let a last ticket that may \
         change all their files turn it into tests. Its instructions: before reading the code, go \
         through the description from top to bottom and write a test for every sentence that says \
         how something behaves; use the result as its users do, and work out what has to come out \
         from the sentence, never from what the code does; then repair the code where a test that \
         is right fails. Its check runs these tests. A single ticket needs no such ticket after \
         it. Nor do independent parts that each have a description of their own: nobody looks \
         over all of it again.\n";

/// What the parts of a ticket are for.
const FIELDS: &str = "\u{20}   - `id`: short, lower case, says what it is about, such as `login-form`.\n\
         \u{20}   - `title`: one line for the user.\n\
         \u{20}   - `instructions`: what to do and what not, names of files and functions, and how \
         the result should behave. Written for somebody who has not seen your plan.\n\
         \u{20}   - `depends_on`: ids of tickets that have to be integrated before it starts.\n\
         \u{20}   - `relies_on`: ids of tickets whose promise is enough to start.\n\
         \u{20}   - `promise`: what others may rely on before it is done, such as names, signatures \
         with types, what happens on errors, paths and formats. Empty if nobody relies on it.\n\
         \u{20}   - `write`: files and folders it may change, as narrow as possible, such as \
         `src/login/**`. New files count too, also those for tests.\n\
         \u{20}   - `checks`: commands that prove it is done.\n\
         \u{20}   - `look_at`: what no command can judge and the user has to see for themselves, such \
         as how a page looks or whether a text sounds right. One short sentence each. Most tickets \
         need none.\n\
         \u{20}   - `decision`: optional. Use only for a real choice that changes user behavior, a \
         public interface, persistent data or a dependency. Give the chosen approach, one plausible \
         alternative, why the choice fits, who or what it affects, and the difficulty of reversing \
         it. Use one short line in the user's language for each text field. Leave it out for routine \
         implementation.\n\
         \u{20}   - `model`: only if the user asked for one.\n";

/// A ticket that can still be changed, as it would stand in an answer.
fn in_full(board: &Board, index: usize) -> String {
    in_full_spec(board.ticket_spec(index))
}

fn in_full_spec(spec: &TicketSpec) -> String {
    let draft = draft_of(spec);
    let json = serde_json::to_string(&draft).unwrap_or_default();
    format!("- `{}` (not started): {json}", draft.id)
}

fn draft_of(spec: &TicketSpec) -> Draft {
    let spec = spec.clone();
    Draft {
        id: spec.id,
        title: spec.title,
        instructions: spec.instructions,
        depends_on: spec.depends_on,
        relies_on: spec.relies_on,
        promise: spec.promise.unwrap_or_default(),
        write: spec.mandate.write,
        checks: spec.checks,
        look_at: spec.look_at,
        // The narrative is for people. Other planners get the task and its contract.
        decision: None,
        model: spec.model,
    }
}

fn in_short(board: &Board, index: usize) -> String {
    let ticket = &board.tickets[index];
    let spec = board.ticket_spec(index);
    let state = match ticket.phase {
        Phase::Integrated { .. } => "integrated",
        _ if ticket.attempt > 0 => "started",
        _ => "not started",
    };
    let mut text = format!(
        "- `{}` ({state}): {}\n  writes {}",
        spec.id,
        spec.title,
        board.scope(index).describe()
    );
    if !spec.depends_on.is_empty() {
        text.push_str(&format!(", depends on {}", spec.depends_on.join(", ")));
    }
    if !spec.relies_on.is_empty() {
        text.push_str(&format!(", relies on {}", spec.relies_on.join(", ")));
    }
    if let Some(promise) = &spec.promise {
        let promise = promise.split_whitespace().collect::<Vec<_>>().join(" ");
        text.push_str(&format!(
            "\n  promises {}",
            shorten(&promise, 2 * DESCRIPTION)
        ));
    }
    if ticket.attempt == 0 {
        let instructions = spec.instructions.split_whitespace().collect::<Vec<_>>();
        text.push_str(&format!(
            "\n  {}",
            shorten(&instructions.join(" "), DESCRIPTION)
        ));
    }
    text
}

/// When a plan has to be ready.
pub fn deadline(board: &Board) -> u64 {
    now_ms() + board.spec.limits.timeout_seconds.saturating_mul(1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, put, start};
    use crate::goals::journal::{Event, Mode};

    fn asked(board: &mut Board, about: &[&str]) -> String {
        let event = Event::Requested {
            command: "x".into(),
            text: "Make it faster".into(),
            about: about.iter().map(|name| name.to_string()).collect(),
        };
        put(board, event).unwrap();
        prompt(board, board.request.as_ref().unwrap(), "")
    }

    fn shown(prompt: &str, id: &str) -> String {
        let begin = format!("- `{id}` (");
        let line = prompt.lines().find(|line| line.starts_with(&begin));
        line.unwrap().to_string()
    }

    #[test]
    fn selected_team_gets_the_ready_tickets_first_and_keeps_dependencies() {
        let mut base = board(&[("before", &[], "before")]);
        base.spec.executor = "claude".into();
        base.spec.limits.budget_usd = Some(4.0);
        base.spec.team = vec!["codex".into(), "antigravity".into()];
        let new = board(&[
            ("a", &[], "a"),
            ("later", &["a"], "later"),
            ("b", &[], "b"),
            ("c", &[], "c"),
        ]);
        let mut edit = Edit {
            add: new.spec.tickets,
            ..Edit::default()
        };
        for ticket in &mut edit.add {
            ticket.model = Some("claude-model".into())
        }
        distribute(&base, &mut edit).unwrap();
        let after = base.with(&edit).unwrap();
        assert_eq!(after.spec.executors(), ["claude", "codex", "antigravity"]);
        assert_eq!(
            edit.add
                .iter()
                .map(|t| after.spec.executor_of(t))
                .collect::<Vec<_>>(),
            ["claude", "claude", "codex", "antigravity"]
        );
        assert_eq!(edit.add[1].depends_on, ["a"]);
        assert_eq!(edit.add[2].model, None);
        assert_eq!(edit.add[3].model, None);
        assert_eq!(edit.add[0].model.as_deref(), Some("claude-model"));
        for who in ["fake", "unknown", "claude", "codex"] {
            base.spec.team = vec!["codex".into(), who.into()];
            assert!(base.spec.validate_frame().is_err());
        }
    }

    #[test]
    fn only_a_small_change_is_better_with_one_agent() {
        let rows = [
            ("a", &[][..], "a"),
            ("b", &["a"][..], "b"),
            ("c", &["a"][..], "c"),
        ];
        let board = board(&rows);
        let cut = Cut {
            edit: Edit {
                add: board.spec.tickets.clone(),
                ..Edit::default()
            },
            note: String::new(),
            areas: Vec::new(),
            after: Vec::new(),
        };
        let files = |bytes: u64| [("a/x", bytes), ("b/x", bytes), ("z/x", 9 * SMALL)];
        let doubt = |bytes: u64| {
            let files = files(bytes).map(|(path, bytes)| (path.to_string(), bytes));
            divided_for_nothing(&board, "Do it", &cut, &files)
        };
        let words = doubt(SMALL / 2).unwrap();
        assert!(
            words.contains("build on 'a'") && words.contains("only 30 kB"),
            "{words}"
        );
        assert_eq!(doubt(SMALL / 2 + 1), None);
    }

    #[test]
    fn a_ticket_can_be_given_back_as_it_was_shown() {
        let mut goal = board(&[("a", &[], "a"), ("b", &["a"], "b"), ("c", &[], "c")]);
        let mut spec = goal.ticket_spec(1).clone();
        spec.instructions = "Many words. ".repeat(200);
        spec.model = Some("haiku".into());
        spec.look_at = vec!["Is it easy to read?".into()];
        spec.promise = Some("load(path) -> Store".into());
        // What the user has allowed stays: the planner sees the first of these and
        // cannot take it away, and does not see the others.
        spec.checks[0].localhost = true;
        spec.mandate.network = vec!["example.org".into()];
        spec.mandate.budget_usd = Some(0.5);
        let edit = Edit {
            change: vec![spec.clone()],
            ..Edit::default()
        };
        let command = "y".into();
        let edit = Box::new(edit);
        put(&mut goal, Event::Edited { command, edit }).unwrap();
        start(&mut goal, "a");

        let text = asked(&mut goal, &["b"]);
        assert!(text.contains("described below: `b`"), "{text}");
        let line = shown(&text, "b");
        assert!(line.contains("localhost") && !line.contains("example.org"));
        let json = line.strip_prefix("- `b` (not started): ").unwrap();
        let draft: Draft = serde_json::from_str(json).unwrap();
        let mut forgets = draft.clone();
        forgets.checks[0].localhost = false;
        assert_eq!(changed_ticket(&goal, forgets).unwrap(), spec);
        assert_eq!(changed_ticket(&goal, draft).unwrap(), spec);
        // Nobody can change this one any more.
        assert!(shown(&text, "a").starts_with("- `a` (started): "));
    }

    #[test]
    fn a_planner_sees_its_last_suggestion_and_what_should_be_different() {
        let mut goal = board(&[("a", &[], "a")]);
        let mode = Event::Mode {
            mode: Mode::Running,
            reason: None,
            command: None,
        };
        put(&mut goal, mode).unwrap();
        let suggest = |goal: &mut Board, ids: &[&str]| {
            let tickets = ids.iter().map(|id| TicketSpec {
                id: id.to_string(),
                ..goal.ticket_spec(0).clone()
            });
            let edit = Edit {
                add: tickets.collect(),
                ..Edit::default()
            };
            let started = Event::PlanStarted {
                session: "s".into(),
                deadline: 0,
                reserved_usd: 0.0,
            };
            put(goal, started).unwrap();
            let ended = Event::PlanEnded {
                outcome: PlanOutcome::Ready {
                    edit,
                    note: "Look at b".into(),
                },
                session_usd: 0.0,
                estimated: false,
            };
            put(goal, ended).unwrap();
        };
        let first = asked(&mut goal, &[]);
        assert!(!first.contains("last suggestion"), "{first}");
        suggest(&mut goal, &["b", "c"]);

        let ask = Event::Requested {
            command: "x".into(),
            text: "Without c".into(),
            about: vec!["c".into(), "nobody".into()],
        };
        put(&mut goal, ask).unwrap();
        let request = goal.request.clone().unwrap();
        let text = prompt(&goal, &request, "");
        let place = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}: {text}"));
        assert!(place("Make it faster") < place("Without c"));
        assert!(text.contains("described below: `c`\n"));
        let json = &text[place("on the list yet.\n\n") + 18..];
        let last: Answer = serde_json::from_str(json.trim()).unwrap();
        assert_eq!((last.add.len(), last.note.as_str()), (2, "Look at b"));

        // Whatever comes of it is one suggestion for all of the words.
        suggest(&mut goal, &["b"]);
        let request = goal.request.unwrap();
        assert_eq!(request.text, "Make it faster\nWithout c");
        assert!(request.before.is_none());
    }

    #[test]
    fn a_long_list_shows_first_what_the_wish_is_about() {
        let ids: Vec<String> = (0..300).map(|n| format!("t{n}")).collect();
        let rows: Vec<(&str, &[&str], &str)> = ids
            .iter()
            .map(|id| (id.as_str(), &[][..], id.as_str()))
            .collect();
        let mut goal = board(&rows);
        let change = (0..300)
            .map(|index| TicketSpec {
                instructions: "Many words. ".repeat(100),
                ..goal.ticket_spec(index).clone()
            })
            .collect();
        let edit = Edit {
            change,
            ..Edit::default()
        };
        let command = "y".into();
        let edit = Box::new(edit);
        put(&mut goal, Event::Edited { command, edit }).unwrap();

        let text = asked(&mut goal, &["t299"]);
        assert!(shown(&text, "t299").contains(": {\"id\""));
        assert!(!shown(&text, "t100").contains(": {\"id\""));
        assert!(text.contains("Leave those alone") && text.contains("and 100 more"));
        assert!(text.len() < 3 * IN_FULL, "{}", text.len());
    }
}
