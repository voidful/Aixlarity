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
use super::engine::{run_in_time, share_of_time};
use super::executor::{End, Executor, Input, Report, Turn};
use super::journal::{now_ms, Cause, PlanOutcome, Step};
use super::pictures;
use super::prompts;
use super::remarks;
use super::repo::{headline, shorten, Hub};
use super::services::FILE;
use super::spec::{Check, Edit, HighRisk, Mandate, TicketSpec};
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

/// Everything needed to plan apart from the engine.
pub struct Job {
    store: Store,
    hub: Hub,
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
    pub usd: f64,
    /// Somebody was cut off before they could say, and their part is a guess.
    pub estimated: bool,
}

impl std::ops::AddAssign for Bill {
    fn add_assign(&mut self, other: Self) {
        self.usd += other.usd;
        self.estimated |= other.estimated;
    }
}

impl Job {
    pub fn new(
        store: &Store,
        hub: Hub,
        executor: Arc<dyn Executor>,
        board: &Board,
        request: &Request,
        cap_usd: f64,
        deadline: u64,
    ) -> Self {
        Self {
            store: store.clone(),
            hub,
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
        let seen = explore::look_around(self, stop, bill).await;
        let mut turn = self.turn(
            STEP,
            prompt(&self.board, &self.request, &seen),
            schema(true),
        );
        turn.session.clone_from(&self.session);
        turn.cap_usd = self.cap_usd - bill.usd;
        let cut = self
            .ask(turn, |text| read(&self.board, text), stop, bill)
            .await?;
        if cut.areas.is_empty() {
            return Ok((cut.edit, cut.note));
        }
        areas::plan(self, cut, stop, bill).await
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
            cap_usd: self.cap_usd,
            deadline: self.deadline,
            records: self.store.records(name, step.attempt),
            running: self.store.running(),
            schema: Some(schema),
            step,
        }
    }

    /// Let an agent answer until the answer can be used, in a copy of the project
    /// of its own: it may run whatever helps it to understand.
    async fn ask<T>(
        &self,
        turn: Turn,
        read: impl Fn(&str) -> Result<T, Trouble>,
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
            Ok(()) => self.converse(turn, read, stop, bill).await,
            Err(error) => Err(format!("no working directory: {error}")),
        };
        remove_tree(dir).await;
        result
    }

    async fn converse<T>(
        &self,
        mut turn: Turn,
        read: impl Fn(&str) -> Result<T, Trouble>,
        stop: &watch::Receiver<bool>,
        bill: &mut Bill,
    ) -> Result<T, String> {
        let all = turn.cap_usd;
        let mut stop = stop.clone();
        let mut spent = 0.0;
        loop {
            let began = now_ms();
            let report = run_in_time(self.executor.as_ref(), turn.clone(), &mut stop).await;
            // The cost of a session includes its earlier turns.
            let so_far = report.session_usd.unwrap_or_else(|| {
                spent + turn.cap_usd * share_of_time(began, turn.deadline, now_ms())
            });
            *bill += Bill {
                usd: so_far - spent,
                estimated: report.session_usd.is_none(),
            };
            spent = so_far;
            let problem = match answer(&report).and_then(|text| read(&text)) {
                Ok(answer) => return Ok(answer),
                Err(Trouble::Plan(problem)) => problem,
                Err(Trouble::End(why)) => return Err(why),
            };
            let left = all - spent;
            if turn.step.turn > REPAIRS || left < all * 0.05 {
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

enum Trouble {
    /// The agent can put it right.
    Plan(String),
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

#[derive(Serialize, Deserialize)]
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
fn schema(whole: bool) -> Value {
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
                },
            }},
            "look_at": texts,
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

fn read(board: &Board, text: &str) -> Result<Cut, Trouble> {
    let plan = |problem: String| Trouble::Plan(problem);
    let answer: Answer =
        serde_json::from_str(text).map_err(|error| plan(format!("it is not readable: {error}")))?;
    let title = answer.title.trim();
    areas::check(board, &answer.areas).map_err(plan)?;
    let mut edit = Edit {
        // Only the first plan names the goal. After that the user knows it by its
        // title, and a planner who adds something small would name it after that.
        title: (!board.tickets.iter().any(Ticket::is_wanted) && !title.is_empty())
            .then(|| headline(title)),
        add: answer.add.into_iter().map(new_ticket).collect(),
        change: answer
            .change
            .into_iter()
            .map(|draft| changed_ticket(board, draft))
            .collect::<Result<_, _>>()
            .map_err(plan)?,
        remove: answer.remove,
    };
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
        check.localhost = known.is_some_and(|known| known.localhost);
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
            "\nLook at every picture before you plan. The agents of your tickets do not get these \
             words, so copy the line about a picture into the instructions of each ticket whose \
             agent has to see it.\n",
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
         Write titles, `look_at` and the note in the language of the user's wish.\n",
        areas = areas::explain(),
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
    format!(
        "\n# How the tickets are worked on\n\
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

const HOW_TO_CUT: &str = "\n# How to cut the work\n\
         \n\
         1. If tickets have to agree on something, such as an interface, a data format or a file \
         layout, decide it now. Write it into the `promise` of the one ticket that makes it, exact \
         enough to write code against without seeing it. The others name that ticket in \
         `relies_on`, and all of them are worked on at the same time.\n\
         2. Use `depends_on` only for tickets that cannot begin without the files of another one, \
         for example after code was moved. Long lines of tickets are slow, however many agents \
         there are.\n\
         3. Give every ticket its own files. Where many tickets would have to touch the same \
         file, such as an index or a list of routes, let one last ticket do that.\n\
         4. A ticket should take an agent 5 to 20 minutes and be easy to judge. Agents are faster \
         than you may think: a small module with its tests takes them less than a minute, and every \
         ticket costs as much as several of those before its first line is written. So put small \
         things into one ticket until it is worth it, also if they have nothing to do with each \
         other, and do not split what belongs together: a small wish is one ticket.\n\
         5. Every check must fail before the work and pass after it. Prefer tests that the ticket \
         adds, and add the project's own tests or linter if they run without a network.\n\
         6. Run every kind of command that you use in a check once yourself, on something that \
         exists already, such as one of the project's tests. Agents cannot change their checks, so \
         one that never works here stops everybody who has it.\n";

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
    let mut checks = spec.checks;
    for check in &mut checks {
        // Not the planner's to give, see `changed_ticket`.
        check.localhost = false;
    }
    Draft {
        id: spec.id,
        title: spec.title,
        instructions: spec.instructions,
        depends_on: spec.depends_on,
        relies_on: spec.relies_on,
        promise: spec.promise.unwrap_or_default(),
        write: spec.mandate.write,
        checks,
        look_at: spec.look_at,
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
    fn a_ticket_can_be_given_back_as_it_was_shown() {
        let mut goal = board(&[("a", &[], "a"), ("b", &["a"], "b"), ("c", &[], "c")]);
        let mut spec = goal.ticket_spec(1).clone();
        spec.instructions = "Many words. ".repeat(200);
        spec.model = Some("haiku".into());
        spec.look_at = vec!["Is it easy to read?".into()];
        spec.promise = Some("load(path) -> Store".into());
        // The planner does not see these, so it cannot take them away either.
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
        assert!(!line.contains("localhost") && !line.contains("example.org"));
        let json = line.strip_prefix("- `b` (not started): ").unwrap();
        let draft: Draft = serde_json::from_str(json).unwrap();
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
