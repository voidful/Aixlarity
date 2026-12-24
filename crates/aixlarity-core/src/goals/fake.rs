//! An agent that follows a script, for tests and for trying things offline.
//!
//! The script is the ticket's `instructions`, one step per line:
//!
//! ```text
//! write notes/a.txt some text
//! append notes/a.txt more text
//! remove notes/old.txt
//! sleep 200            (milliseconds)
//! cost 0.05            (dollars, added to the session)
//! read src/lib.rs      (only says so, like `run` and `say`)
//! run cargo test
//! say Looks simple.
//! ask rm -rf build     (wait for the user's answer)
//! hang                 (until it is stopped, or has been told something)
//! crash                (end without a result)
//! claim all done       (the final message)
//! ```
//!
//! `[2] write ...` runs only in the second try, `[again] write ...` when the user
//! sent the ticket back to work, to the same agent or a new one. Lines without a
//! mark run whenever the ticket starts in a fresh directory. That is enough to play a liar, a laggard, a
//! trespasser and a colleague who edits the same file.
//!
//! It also does what the user says while it works, as far as that is a step from
//! the list above. And asked for a plan, it makes one ticket of every line.

use std::collections::VecDeque;
use std::fs;
use std::io::Write as _;
use std::time::Duration;

use tokio::sync::watch;

use super::activity::Act;
use super::executor::{told_to_stop, End, Executor, Input, Obstacle, Report, Turn};
use super::gate::high_impact;
use super::journal::{Ask, Cause};
use super::mail;
use super::pictures::MARK;
use super::prompts::ONLY_HERE;
use super::repo::beside;

const VERBS: &[&str] = &[
    "write", "append", "remove", "sleep", "cost", "read", "run", "say", "ask", "hang", "crash",
    "claim",
];

#[derive(Debug, Default)]
pub struct FakeExecutor;

/// What a session remembers between turns.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Memory {
    /// Whether this try began in a fresh directory.
    fresh: bool,
    /// Whether the user sent the ticket back to work.
    again: bool,
    /// Steps already done in this try, for going on after an answer.
    done: usize,
    usd: f64,
}

#[async_trait::async_trait]
impl Executor for FakeExecutor {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn max_workers(&self) -> usize {
        super::spec::MAX_WORKERS
    }

    fn survives_restart(&self) -> bool {
        false
    }

    async fn ready(&self) -> Result<String, Obstacle> {
        Ok("built in".to_string())
    }

    fn restrictions(&self) -> Option<String> {
        None
    }

    async fn run_turn(&self, turn: Turn, mut stop: watch::Receiver<bool>) -> Report {
        let memory_file = beside(&turn.records, "memory.json");
        let mut memory: Memory = fs::read(&memory_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if !matches!(turn.input, Input::Decide { .. }) {
            memory.done = 0;
            memory.fresh = matches!(turn.input, Input::Start(_));
            // It has begun before, and no failure led to this.
            memory.again = turn.round == 1 && (turn.step.attempt > 1 || !memory.fresh);
        }

        let script = script(&turn, &memory);
        let mut script = script.iter().skip(memory.done);
        // What it was told comes last; what it is told now comes first.
        let mut told: VecDeque<String> = match &turn.input {
            Input::Start(text) | Input::Continue(text) => orders(text),
            Input::Decide { .. } => VecDeque::new(),
        };
        let mut heard: VecDeque<String> = VecDeque::new();
        let mut was_told = false;
        let mut summary = "done".to_string();
        let mut end = None;
        while end.is_none() {
            heard.extend(listen(&turn));
            was_told |= !heard.is_empty();
            let step = if let Some(step) = heard.pop_front() {
                step
            } else if let Some(step) = script.next() {
                memory.done += 1;
                step.clone()
            } else if let Some(step) = told.pop_front() {
                step
            } else {
                break;
            };
            let (verb, rest) = step.split_once(' ').unwrap_or((&step, ""));
            let result = match verb {
                "write" | "append" | "remove" => {
                    turn.note(Act::Edit, rest.split(' ').next().unwrap_or(""));
                    touch(&turn, verb, rest)
                }
                "read" | "run" | "say" => {
                    let act = match verb {
                        "read" => Act::Read,
                        "run" => Act::Run,
                        _ => Act::Say,
                    };
                    turn.note(act, rest);
                    Ok(())
                }
                "cost" => {
                    memory.usd += rest.parse::<f64>().unwrap_or(0.0);
                    Ok(())
                }
                "claim" => {
                    summary = rest.to_string();
                    Ok(())
                }
                "hang" if was_told => Ok(()),
                "sleep" | "hang" => {
                    let forever = Duration::from_secs(86_400);
                    let time = rest.parse().map_or(forever, Duration::from_millis);
                    tokio::select! {
                        _ = tokio::time::sleep(time) => {}
                        words = wait_for_words(&turn) => heard.extend(words),
                        _ = told_to_stop(&mut stop) => end = Some(End::Interrupted),
                    }
                    Ok(())
                }
                "ask" => {
                    let causes = high_impact(rest);
                    end = Some(End::Asked(Ask {
                        call: format!("{}-{}", turn.session, memory.done),
                        tool: "Bash".to_string(),
                        action: rest.to_string(),
                        cause: match causes.is_empty() {
                            true => rest.split(' ').next().unwrap_or("").to_string(),
                            false => causes.join(", "),
                        },
                    }));
                    Ok(())
                }
                "crash" => Err("the script says so".to_string()),
                // Only a planner has this one.
                "answer" => {
                    summary = rest.to_string();
                    Ok(())
                }
                other => Err(format!("unknown step '{other}'")),
            };
            if let Err(detail) = result {
                end = Some(End::Failed {
                    cause: Cause::Crashed,
                    detail,
                });
            }
        }
        if let Some(folder) = memory_file.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let _ = fs::write(
            &memory_file,
            serde_json::to_vec(&memory).unwrap_or_default(),
        );
        Report::new(end.unwrap_or(End::Claimed { summary }), Some(memory.usd))
    }
}

fn script(turn: &Turn, memory: &Memory) -> Vec<String> {
    if turn.schema.is_some() {
        return planning(turn);
    }
    let step = |line: &str| match marked(line) {
        Some(("again", rest)) => memory.again.then(|| rest.into()),
        Some((round, rest)) => (round.parse() == Ok(turn.round)).then(|| rest.into()),
        None => memory.fresh.then(|| line.to_string()),
    };
    let lines = turn.instructions.lines().map(str::trim);
    lines
        .filter(|line| !line.is_empty())
        .filter_map(step)
        .collect()
}

/// Steps in the user's words, which are quoted in messages to agents.
fn orders(text: &str) -> VecDeque<String> {
    let quoted = text.lines().filter_map(|line| line.strip_prefix('>'));
    quoted
        .map(str::trim)
        .filter(is_step)
        .map(str::to_string)
        .collect()
}

fn is_step(line: &&str) -> bool {
    VERBS.contains(&line.split(' ').next().unwrap_or(""))
}

fn listen(turn: &Turn) -> Vec<String> {
    let mut steps = Vec::new();
    for letter in mail::take(&turn.records, usize::MAX) {
        turn.note(Act::Hear, &letter.text);
        if letter.news {
            // Whatever it says is quoted, like in a message that begins a turn.
            steps.extend(orders(&letter.text));
            continue;
        }
        steps.extend(
            letter
                .text
                .lines()
                .map(str::trim)
                .filter(is_step)
                .map(str::to_string),
        );
    }
    steps
}

/// Real agents hear something with their next tool call. This one has none while
/// it sleeps, so it wakes up for it.
async fn wait_for_words(turn: &Turn) -> Vec<String> {
    loop {
        let steps = listen(turn);
        if !steps.is_empty() {
            return steps;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `sleep`, `hang`, `crash` and `cost` do what they always do. `answer {...}` is an
/// answer as it is, and `[2] answer {...}` the second one, after the first was not
/// good enough. Every other line becomes a ticket.
///
/// `look {...}` is what those who look around answer, and `area ui {...}` the
/// planner of that area. The others do not care about these lines.
fn planning(turn: &Turn) -> Vec<String> {
    let name = turn.step.ticket.as_str();
    let begins = match name.strip_prefix("_area-") {
        Some(area) => Some(format!("area {area} ")),
        None => name.starts_with("_look-").then(|| "look ".to_string()),
    };
    if let Some(begins) = begins {
        let mut lines = turn.instructions.lines().filter_map(|line| {
            let (round, line) = marked(line.trim()).unwrap_or(("", line.trim()));
            let now = round.is_empty() || round.parse() == Ok(turn.step.turn);
            line.strip_prefix(&begins).filter(|_| now)
        });
        let answer = lines.next_back().unwrap_or("{\"found\": []}");
        let steps = match answer {
            "crash" => vec![answer.to_string()],
            _ => vec!["sleep 300".to_string(), format!("answer {answer}")],
        };
        return steps;
    }
    let mut steps = Vec::new();
    let mut wishes = Vec::new();
    let mut answered = false;
    for line in turn.instructions.lines().map(str::trim) {
        let (now, line) = match marked(line) {
            Some((round, rest)) => (round.parse() == Ok(turn.step.turn), rest),
            None => (true, line),
        };
        let verb = line.split(' ').next().unwrap_or("");
        match verb {
            "" => {}
            "sleep" | "hang" | "crash" | "cost" | "answer" if now => {
                answered |= verb == "answer";
                steps.push(line.to_string());
            }
            "sleep" | "hang" | "crash" | "cost" | "answer" | "look" | "area" => {}
            _ => wishes.push(line),
        }
    }
    if !answered {
        steps.push("sleep 1500".to_string());
        let place = place_for_notes(&turn.input);
        // Passed on like a real planner would. No verb begins like that, so an agent
        // of ours reads over it.
        let lines = turn.instructions.lines();
        let shown: String = lines
            .filter(|line| line.starts_with(MARK))
            .map(|line| format!("\n{line}"))
            .collect();
        steps.push(format!(
            "answer {}",
            plan(&wishes, turn.step.attempt, &place, &shown)
        ));
    }
    steps
}

/// In the first of the folders that agents get, if they do not get all of them.
fn place_for_notes(input: &Input) -> String {
    let (Input::Start(text) | Input::Continue(text)) = input else {
        return "notes".to_string();
    };
    let folder = text.split_once(ONLY_HERE).and_then(|(_, rest)| {
        let (folder, _) = rest.strip_prefix('`')?.split_once('`')?;
        Some(format!("{folder}/notes"))
    });
    folder.unwrap_or_else(|| "notes".to_string())
}

fn plan(wishes: &[&str], number: u32, place: &str, shown: &str) -> serde_json::Value {
    let ticket = |(index, wish): (usize, &&str)| {
        let words: String = wish
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
            .collect();
        let words: Vec<&str> = words.split_whitespace().take(6).collect();
        // The number of the request keeps names apart that would be the same.
        let name = match words.is_empty() {
            true => format!("part-{number}-{}", index + 1),
            false => format!("{}-{number}", words.join("-")),
        };
        let file = format!("{place}/{name}.md");
        serde_json::json!({
            "id": name,
            "title": wish,
            "instructions": format!("read README.md\nsleep 4000\nwrite {file} {wish}{shown}"),
            "depends_on": [],
            "write": [file],
            "checks": [{"name": "The file is there", "run": format!("test -s {file}")}],
        })
    };
    serde_json::json!({
        "title": wishes.first().unwrap_or(&"Nothing"),
        "note": "A pretend planner made this: one ticket for every line. It has not looked at your \
                 project, and its agents only write a note each.",
        "add": wishes.iter().enumerate().map(ticket).collect::<Vec<_>>(),
        "change": [],
        "remove": [],
    })
}

/// `[2] write x` -> ("2", "write x")
fn marked(line: &str) -> Option<(&str, &str)> {
    let (mark, rest) = line.strip_prefix('[')?.split_once(']')?;
    Some((mark, rest.trim()))
}

fn touch(turn: &Turn, verb: &str, rest: &str) -> Result<(), String> {
    let (path, text) = rest.split_once(' ').unwrap_or((rest, ""));
    let path = turn.dir.join(path);
    let write = || -> std::io::Result<()> {
        if verb == "remove" {
            return fs::remove_file(&path);
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::File::options()
            .create(true)
            .write(true)
            .append(verb == "append")
            .truncate(verb == "write")
            .open(&path)?
            .write_all(format!("{text}\n").as_bytes())
    };
    write().map_err(|error| format!("{}: {error}", path.display()))
}
