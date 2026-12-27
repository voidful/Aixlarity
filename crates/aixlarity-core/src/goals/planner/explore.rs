//! Looking around before planning.
//!
//! In an experiment with agents that share out their work, more of them kept
//! helping as long as they only read, and stopped helping early once they wrote
//! (docs/research/large-scale-agents.md, section 4). So several agents with a cheap
//! model read at the same time, each with a question of its own, and the planner
//! begins with their answers. Claude Code has a read-only `Explore` agent for the
//! same reason: what it reads does not fill up the memory of the one who decides.
//!
//! None of this has to succeed. The planner can look for itself, only slower.

use futures_util::future::join_all;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::watch;

use super::super::journal::now_ms;
use super::super::remarks::is_inside;
use super::super::repo::shorten;
use super::{Bill, Job, Review, Trouble};

/// What to look up: a short name, and the question.
const QUESTIONS: &[(&str, &str)] = &[
    (
        "Where it belongs",
        "Which files and functions have to change for this, and where does the project already do \
         something similar that new code should follow?",
    ),
    (
        "How to prove it",
        "Which commands build, test and lint the project, as a whole and for a single part? Which \
         of them work here, without a network? How long do they take, and how are tests written?",
    ),
    (
        "What is shared",
        "Which interfaces, types, data formats and files do several parts of the project have in \
         common? Which files would many of the changes have to touch, such as indexes, lists of \
         routes, or settings?",
    ),
    (
        "What could break",
        "Who else uses what has to change? Which rules, documents, or older decisions in the \
         project speak about it, and what is easy to overlook?",
    ),
];

/// Up to this many files, a planner reads the project faster than it reads what
/// others write about it.
const SMALL: usize = 80;
const LARGE: usize = 400;

/// Of the money for the plan, for each of them.
const PART: f64 = 0.07;
/// The planner waits for them, so the slowest must not take long.
const TIME_MS: u64 = 5 * 60 * 1000;
const MOST: usize = 12;
const LONGEST: usize = 500;

/// How many questions somebody can be sent out with.
pub const ALL: usize = QUESTIONS.len();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seen {
    found: Vec<Sight>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sight {
    text: String,
    #[serde(default)]
    files: Vec<String>,
}

fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["found"],
        "properties": {"found": {"type": "array", "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["text", "files"],
            "properties": {
                "text": {"type": "string"},
                "files": {"type": "array", "items": {"type": "string"}},
            },
        }}},
    })
}

/// What they have seen, as a part of the planner's task.
pub(super) async fn look_around(
    job: &Job,
    stop: &watch::Receiver<bool>,
    bill: &mut Bill,
) -> String {
    // Whoever changes a suggestion starts from what is known already.
    let known = job.request.before.is_some();
    let count = match job.board.spec.limits.explorers {
        _ if known => 0,
        Some(count) => count.min(ALL),
        None => how_many(job.hub.count_files(&job.board.head).await.unwrap_or(0)),
    };
    let count = if job.board.spec.limits.quotas.is_empty() {
        count
    } else {
        count.min(job.board.planning_workers())
    };
    if count == 0 {
        return String::new();
    }
    job.announce(&format!("{count} agents to look around first"));
    let looks = QUESTIONS[..count].iter().enumerate();
    let looks = looks.map(|(index, question)| look(job, index, question.1, count, stop));
    let mut text = Vec::new();
    for ((title, _), (seen, cost)) in QUESTIONS.iter().zip(join_all(looks).await) {
        *bill += cost;
        if !seen.is_empty() {
            text.push(format!("{title}:\n{}", seen.join("\n")));
        }
    }
    text.join("\n\n")
}

fn how_many(files: usize) -> usize {
    if files <= SMALL {
        0
    } else if files <= LARGE {
        2
    } else {
        ALL
    }
}

async fn look(
    job: &Job,
    index: usize,
    question: &str,
    count: usize,
    stop: &watch::Receiver<bool>,
) -> (Vec<String>, Bill) {
    let others: Vec<&str> = QUESTIONS[..count]
        .iter()
        .map(|(_, other)| *other)
        .filter(|other| *other != question)
        .collect();
    let mut turn = job.turn(
        &format!("_look-{}", index + 1),
        prompt(&job.request.wish(), question, &others),
        schema(),
    );
    turn.model = job.executor.cheap_model().or(turn.model);
    turn.cap_usd = job.cap_usd * PART;
    turn.deadline = turn.deadline.min(now_ms() + TIME_MS);
    let dir = turn.dir.clone();
    let read = |text: &str| -> Result<Vec<String>, Trouble> {
        let seen: Seen = serde_json::from_str(text)
            .map_err(|error| Trouble::End(format!("it is not readable: {error}")))?;
        let line = |sight: Sight| {
            let there = |file: &String| is_inside(file) && dir.join(file).exists();
            let files: Vec<String> = sight.files.into_iter().filter(there).collect();
            let text = sight.text.split_whitespace().collect::<Vec<_>>().join(" ");
            let text = shorten(&text, LONGEST);
            match files.is_empty() {
                true => format!("- {text}"),
                false => format!("- {text} (see {})", files.join(", ")),
            }
        };
        Ok(seen.found.into_iter().take(MOST).map(line).collect())
    };
    let mut bill = Bill::default();
    let seen = job
        .ask(turn, read, |_| Review::default(), stop, &mut bill)
        .await;
    (seen.unwrap_or_default(), bill)
}

fn prompt(wish: &str, question: &str, others: &[&str]) -> String {
    let mut text = format!(
        "You look something up for an agent that plans the work of several others on the project in \
         your current directory. Read what you need, then answer. Do not change files, and do not \
         plan.\n\
         \n\
         # What the user wants\n\
         \n\
         {}\n\
         \n\
         # What you look up\n\
         \n\
         {question}\n",
        wish.trim()
    );
    if !others.is_empty() {
        let others: Vec<String> = others.iter().map(|other| format!("- {other}")).collect();
        text.push_str(&format!(
            "\nOther agents look up the rest at the same time, so leave that to them:\n\n{}\n",
            others.join("\n")
        ));
    }
    text.push_str(&format!(
        "\n# Your answer\n\
         \n\
         - `found`: at most {MOST} things that matter for the plan, the most important first. Only \
         what you have seen in the files or tried, not what is usual elsewhere.\n\
         \u{20}   - `text`: one or two sentences, with the names of functions, types and commands.\n\
         \u{20}   - `files`: paths of the files that show it.\n\
         \n\
         You have {} minutes, and the planner waits for you.\n",
        TIME_MS / 60_000
    ));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_sent_to_look_around_in_a_small_project() {
        assert_eq!(how_many(12), 0);
        assert_eq!(how_many(200), 2);
        assert_eq!(how_many(14_000), ALL);
    }

    #[test]
    fn everybody_knows_what_the_others_look_up() {
        let text = prompt("Make it faster", "Where?", &["How?"]);
        let place = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}: {text}"));
        assert!(place("Make it faster") < place("Where?") && place("Where?") < place("- How?"));
        assert!(!prompt("x", "Where?", &[]).contains("Other agents"));
    }
}
