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

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::board::{Board, Phase, Planning, Request, Ticket};
use super::brought::remove_tree;
use super::engine::run_in_time;
use super::executor::{End, Executor, Input, Report, Turn};
use super::journal::{now_ms, Cause, PlanOutcome, Step};
use super::prompts;
use super::repo::{headline, shorten, Hub};
use super::spec::{Check, Edit, HighRisk, Mandate, TicketSpec};
use super::store::Store;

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

/// Everything needed to plan apart from the engine.
pub struct Job {
    pub hub: Hub,
    pub executor: Arc<dyn Executor>,
    /// The goal when the work on the plan began.
    pub board: Board,
    pub turn: Turn,
}

pub struct Planned {
    pub outcome: PlanOutcome,
    /// `None` if the agent was cut off before it could say.
    pub session_usd: Option<f64>,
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
        let spec = &board.spec;
        let step = Step {
            ticket: STEP.to_string(),
            attempt: number(request),
            turn: 1,
        };
        let dir = store.tree(STEP, step.attempt);
        let turn = Turn {
            round: 1,
            environment: hub.environment(&dir),
            dir,
            session: uuid::Uuid::new_v4().to_string(),
            input: Input::Start(prompt(board, request)),
            instructions: request.wish(),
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
            cap_usd,
            deadline,
            records: records(store, request),
            running: store.running(),
            schema: Some(schema()),
            step,
        };
        Self {
            hub,
            executor,
            board: board.clone(),
            turn,
        }
    }

    pub async fn run(mut self, mut stop: watch::Receiver<bool>) -> io::Result<Planned> {
        let dir = self.turn.dir.clone();
        fs::create_dir_all(dir.parent().unwrap_or(&dir))?;
        if let Some(folder) = self.turn.records.parent() {
            fs::create_dir_all(folder)?;
        }
        // It may run whatever helps it to understand the project, so it gets a
        // copy of its own like everyone else.
        self.hub.make_tree(&dir, &self.board.head).await?;
        let planned = self.converse(&mut stop).await;
        remove_tree(dir).await;
        Ok(planned)
    }

    async fn converse(&mut self, stop: &mut watch::Receiver<bool>) -> Planned {
        let all = self.turn.cap_usd;
        loop {
            let report = run_in_time(self.executor.as_ref(), self.turn.clone(), stop).await;
            let session_usd = report.session_usd;
            let problem = match answer(&report).and_then(|text| read(&self.board, &text)) {
                Ok((edit, note)) => {
                    return Planned {
                        outcome: PlanOutcome::Ready { edit, note },
                        session_usd,
                    }
                }
                Err(Trouble::Plan(problem)) => problem,
                Err(Trouble::End(why)) => {
                    return Planned {
                        outcome: PlanOutcome::Failed { why },
                        session_usd,
                    }
                }
            };
            let left = all - session_usd.unwrap_or(all);
            if self.turn.step.turn > REPAIRS || left < all * 0.05 {
                return Planned {
                    outcome: PlanOutcome::Failed {
                        why: format!("the plan cannot be used: {problem}"),
                    },
                    session_usd,
                };
            }
            self.turn.cap_usd = left;
            self.turn.step.turn += 1;
            self.turn.input = Input::Continue(format!(
                "This plan cannot be used: {problem}.\n\nCorrect it and answer again with the \
                 whole plan, not only the part that was wrong."
            ));
        }
    }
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
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    id: String,
    title: String,
    instructions: String,
    #[serde(default)]
    depends_on: Vec<String>,
    write: Vec<String>,
    checks: Vec<Check>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    look_at: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
}

fn schema() -> Value {
    let texts = json!({"type": "array", "items": {"type": "string"}});
    let ticket = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["id", "title", "instructions", "depends_on", "write", "checks"],
        "properties": {
            "id": {"type": "string", "pattern": "^[a-z0-9][a-z0-9_.-]{0,59}$"},
            "title": {"type": "string"},
            "instructions": {"type": "string"},
            "depends_on": texts,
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
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "note", "add", "change", "remove"],
        "properties": {
            "title": {"type": "string"},
            "note": {"type": "string"},
            "add": tickets,
            "change": tickets,
            "remove": texts,
        },
    })
}

fn read(board: &Board, text: &str) -> Result<(Edit, String), Trouble> {
    let plan = |problem: String| Trouble::Plan(problem);
    let answer: Answer =
        serde_json::from_str(text).map_err(|error| plan(format!("it is not readable: {error}")))?;
    let title = answer.title.trim();
    let edit = Edit {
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
    if edit.add.is_empty() && edit.change.is_empty() && edit.remove.is_empty() {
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
    board.with(&edit).map_err(plan)?;
    Ok((edit, answer.note.trim().to_string()))
}

fn new_ticket(draft: Draft) -> TicketSpec {
    TicketSpec {
        id: draft.id,
        title: draft.title,
        instructions: draft.instructions,
        depends_on: draft.depends_on,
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
        model: new.model.or(old.model),
        mandate: Mandate {
            write: new.mandate.write,
            ..old.mandate
        },
        allow_no_changes: old.allow_no_changes,
        ..new
    })
}

fn prompt(board: &Board, request: &Request) -> String {
    let limits = &board.spec.limits;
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

    text.push_str(&format!(
        "\n# How the tickets are worked on\n\
         \n\
         - Up to {workers} agents work at the same time, each on one ticket and in its own copy of \
         the files. They cannot talk to each other. What an agent has to know must be in its \
         ticket or in the project.\n\
         - A ticket starts when everything it depends on is integrated, and then has that work in \
         its files.\n\
         - Two tickets that may write the same file never run at the same time.\n\
         - The system runs a ticket's checks on a clean copy and without a network. {ignored} A \
         check passes if its command exits with 0. Try commands you are not sure about.\n\
         - Nothing can be installed. If the work needs a package that is not there, leave that part \
         out and say in the note what the user has to install before you can plan it.\n\
         - An agent has {minutes} minutes for a ticket.\n",
        workers = board.workers,
        ignored = match prompts::installed(board) {
            Some(folders) => format!("Of what git ignores, only this is there: {folders}."),
            None => "Files that git ignores, such as build results, are not there.".to_string(),
        },
        minutes = (limits.timeout_seconds / 60).max(1),
    ));
    text.push_str(
        "\n# How to cut the work\n\
         \n\
         1. If several tickets have to agree on something, such as an interface, a data format or \
         a file layout, put it into a small ticket of its own that comes first and writes it down \
         as real code or types. The others depend on it and not on each other.\n\
         2. Otherwise let tickets depend on others only if they cannot begin without them. Long \
         lines of tickets are slow, however many agents there are.\n\
         3. Give every ticket its own files. Where many tickets would have to touch the same \
         file, such as an index or a list of routes, let one last ticket do that.\n\
         4. A ticket should take an agent 5 to 20 minutes and be easy to judge. Do not split what \
         belongs together just to have more of them: a small wish is one ticket.\n\
         5. Every check must fail before the work and pass after it. Prefer tests that the ticket \
         adds, and add the project's own tests or linter if they run without a network.\n",
    );
    text.push_str(&format!(
        "\n# Your answer\n\
         \n\
         - `add`: new tickets, at most {MOST_TICKETS}. If that is not enough, plan the first part \
         and say in the note what is left.\n\
         \u{20}   - `id`: short, lower case, says what it is about, such as `login-form`.\n\
         \u{20}   - `title`: one line for the user.\n\
         \u{20}   - `instructions`: what to do and what not, names of files and functions, and how \
         the result should behave. Written for somebody who has not seen your plan.\n\
         \u{20}   - `depends_on`: ids of other tickets.\n\
         \u{20}   - `write`: files and folders it may change, as narrow as possible, such as \
         `src/login/**`. New files count too, also those for tests.\n\
         \u{20}   - `checks`: commands that prove it is done.\n\
         \u{20}   - `look_at`: what no command can judge and the user has to see for themselves, such \
         as how a page looks or whether a text sounds right. One short sentence each. Most tickets \
         need none.\n\
         \u{20}   - `model`: only if the user asked for one.\n\
         - `change`: existing tickets with their new contents, in full.\n\
         - `remove`: ids of existing tickets that are not needed any more.\n\
         - `title`: a short title for the whole goal.\n\
         - `note`: what the user should know before the work starts, in a few sentences: what you \
         assumed, what you left out, what they have to do themselves. If nothing, leave it \
         empty.\n\
         \n\
         Write titles, `look_at` and the note in the language of the user's wish.\n",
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
        };
        let json = serde_json::to_string(&last).unwrap_or_default();
        text.push_str(&format!(
            "\n# Your last suggestion\n\nNothing of it is on the list yet.\n\n{json}\n"
        ));
    }
    text
}

/// A ticket that can still be changed, as it would stand in an answer.
fn in_full(board: &Board, index: usize) -> String {
    let draft = draft_of(board.ticket_spec(index));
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
        prompt(board, board.request.as_ref().unwrap())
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
        let text = prompt(&goal, &request);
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
