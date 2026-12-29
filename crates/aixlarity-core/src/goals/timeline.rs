//! What the main screen draws: every ticket in its part of the project and in
//! time, from the plan to the result.
//!
//! The picture has no transcripts. A person can follow a handful of agents by
//! reading along, not a hundred; what still works at that size is where the work
//! is, how it moves, and what is stuck. The words behind a ticket ([`story`])
//! are read on request.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;

use super::activity::{self, Activity};
use super::board::{Board, Moment, Phase, Stage};
use super::journal::{
    Cause, CheckOutcome, CheckResult, Event, Evidence, MergeOutcome, Mode, PlanOutcome, Record,
    ReviewOutcome, TurnOutcome,
};
use super::spec::Edit;
use super::store::Store;

/// More would not fit on a screen next to each other.
const MOST_AREAS: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub version: u64,
    pub title: String,
    /// See [`areas`].
    pub area: String,
    pub stage: Stage,
    /// Positions of the tickets it needs to begin.
    pub depends_on: Vec<usize>,
    /// An explicit dependency the owner pinned by creating a correction.
    /// Only its position belongs here. Personal assessments stay local.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up_of: Option<usize>,
    /// Positions of those whose promise is enough to begin.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relies_on: Vec<usize>,
    /// Others can begin before it is done, because it says what they get.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub promises: bool,
    /// Everything it needs to begin is integrated.
    pub ready: bool,
    /// The next dispatch has tighter constraints than dependency readiness.
    /// The follower fills this for the current board, never for a proposal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<super::scheduler::Dispatch>,
    /// What it relies on is not integrated yet, so it cannot be judged.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub promised: bool,
    /// When an agent first began with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub began: Option<u64>,
    /// When it got to where it stands now.
    pub since: u64,
    /// What went wrong last, if anything did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// Every stage it has been in. Only [`super::picture`] needs them all.
    #[serde(skip)]
    pub past: Vec<Moment>,
    pub failures: u32,
    pub spent_usd: f64,
    /// The user wants it left alone for now.
    pub held: bool,
    /// The user wants it done before others.
    pub first: bool,
    /// The user said something that its agent does not know yet.
    pub unread: bool,
    /// Only if the user chose one for this ticket.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Which agent does it, if not the goal's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
    /// Who is about to review, or reviewing now, without replacing the author.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_by: Option<super::spec::Reviewer>,
    /// A reviewer has its own log. Only its clock may leave that log.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_at: Option<u64>,
    /// Wall clock limit of this turn, distinct from the goal forecast.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline: Option<u64>,
    /// What its agent did last, while one is at work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doing: Option<Activity>,
    /// What would happen to it if the user says yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested: Option<Suggested>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Suggested {
    Add,
    Change,
    Remove,
}

/// Tickets keep their position for the whole life of a goal, also those that the
/// user removed.
pub fn rows(board: &Board, store: &Store, areas: &[String]) -> Vec<Row> {
    let positions = |names: &[String]| -> Vec<usize> {
        let names = names.iter();
        names.filter_map(|name| board.position(name)).collect()
    };
    let now = super::journal::now_ms();
    let row = |(index, area): (usize, &String)| {
        let ticket = &board.tickets[index];
        let spec = board.ticket_spec(index);
        let watch = activity::Watch::for_ticket(store, &spec.id, ticket);
        let last = watch.as_ref().and_then(|slot| slot.latest(now));
        let (doing, review_at) = match ticket.phase {
            Phase::Working => (last, None),
            _ => (None, last.map(|entry| entry.at)),
        };
        Row {
            id: spec.id.clone(),
            version: ticket.version,
            title: spec.title.clone(),
            area: area.clone(),
            stage: ticket.phase.stage(),
            depends_on: positions(&spec.depends_on),
            follow_up_of: ticket.follow_up_of,
            relies_on: positions(&spec.relies_on),
            promises: spec.promise.is_some(),
            ready: ticket.waiting_for == 0,
            dispatch: None,
            promised: ticket.promised > 0,
            began: ticket
                .past
                .iter()
                .find(|moment| moment.stage == Stage::Working)
                .map(|moment| moment.at),
            since: ticket.since,
            cause: ticket.past.iter().rev().find_map(|moment| moment.cause),
            past: ticket.past.clone(),
            failures: ticket.failures,
            spent_usd: ticket.spent_usd(),
            held: ticket.held,
            first: ticket.first > 0,
            unread: ticket.has_unread(),
            model: spec.model.clone(),
            executor: spec.executor.clone(),
            review_by: match &ticket.phase {
                Phase::Review { reviewer, .. } => Some(reviewer.clone()),
                _ => None,
            },
            doing,
            review_at,
            deadline: watch
                .filter(|_| ticket.deadline > 0)
                .map(|_| ticket.deadline),
            suggested: None,
        }
    };
    areas.iter().enumerate().map(row).collect()
}

/// Show in the rows what a suggestion would change. `after`: the goal as it would
/// be, with `areas` for all of its tickets.
pub fn suggest(rows: &mut Vec<Row>, edit: &Edit, after: &Board, store: &Store, areas: &[String]) {
    let mut mark = |id: &String, what: Suggested| {
        if let Some(row) = after.position(id).and_then(|index| rows.get_mut(index)) {
            row.suggested = Some(what);
        }
    };
    edit.change
        .iter()
        .for_each(|new| mark(&new.id, Suggested::Change));
    edit.remove
        .iter()
        .for_each(|id| mark(id, Suggested::Remove));
    // One that was removed and comes back is in the list already.
    for id in edit.add.iter().map(|new| &new.id) {
        mark(id, Suggested::Add);
    }
    let new = self::rows(after, store, areas).into_iter().skip(rows.len());
    let new: Vec<Row> = new
        .map(|row| Row {
            suggested: Some(Suggested::Add),
            ..row
        })
        .collect();
    rows.extend(new);
}

/// Something that went right or wrong without the user.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct News {
    /// Position of the ticket.
    pub ticket: usize,
    pub at: u64,
    /// `None` if it was integrated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// It tries again by itself.
    pub again: bool,
}

/// The newest first.
pub fn lately(board: &Board, most: usize) -> Vec<News> {
    let mut news = Vec::new();
    for (ticket, entry) in board.tickets.iter().enumerate() {
        for moment in &entry.past {
            if moment.stage == Stage::Integrated || moment.cause.is_some() {
                news.push(News {
                    ticket,
                    at: moment.at,
                    cause: moment.cause,
                    again: moment.stage == Stage::Waiting,
                });
            }
        }
    }
    news.sort_unstable_by_key(|news| (Reverse(news.at), news.ticket));
    news.truncate(most);
    news
}

/// The part of the project each ticket belongs to: a folder that is deep enough
/// to tell tickets apart and shallow enough to have company. Empty for files at
/// the top, `**` for tickets that may change anything.
pub fn areas(board: &Board) -> Vec<String> {
    let folders: Vec<Vec<&str>> = (0..board.tickets.len())
        .map(|index| folder(board, index))
        .collect();
    let mut groups: BTreeMap<Vec<&str>, Vec<usize>> = BTreeMap::new();
    for (index, folder) in folders.iter().enumerate() {
        let first = folder.iter().take(1).copied().collect();
        groups.entry(first).or_default().push(index);
    }
    // Split the most crowded folder into its subfolders as long as that helps.
    let mut settled: Vec<Vec<&str>> = Vec::new();
    loop {
        let crowded = groups
            .iter()
            .filter(|(key, members)| {
                members.len() * 4 > folders.len() && !key.is_empty() && !settled.contains(key)
            })
            .max_by_key(|(_, members)| members.len())
            .map(|(key, _)| key.clone());
        let Some(key) = crowded else {
            break;
        };
        let members = groups.remove(&key).unwrap_or_default();
        let mut parts: BTreeMap<Vec<&str>, Vec<usize>> = BTreeMap::new();
        for &index in &members {
            let deeper = folders[index].iter().take(key.len() + 1).copied().collect();
            parts.entry(deeper).or_default().push(index);
        }
        if parts.contains_key(&key) && parts.len() == 1 || groups.len() + parts.len() > MOST_AREAS {
            settled.push(key.clone());
            groups.insert(key, members);
        } else {
            groups.extend(parts);
        }
    }
    let mut areas = vec![String::new(); folders.len()];
    for (key, members) in groups {
        for index in members {
            areas[index] = key.join("/");
        }
    }
    areas
}

/// Find a place for tickets that came later, without moving the others: whoever
/// watches a goal knows by now where to look.
pub fn extend_areas(areas: &mut Vec<String>, board: &Board) {
    for index in areas.len()..board.tickets.len() {
        let home = folder(board, index);
        let fits = |area: &&String| match area.as_str() {
            "" => home.is_empty(),
            area => {
                home.join("/").starts_with(area) && {
                    let depth = area.split('/').count();
                    home.iter().take(depth).copied().eq(area.split('/'))
                }
            }
        };
        let known = areas.iter().filter(fits).max_by_key(|area| area.len());
        let area = known
            .cloned()
            .unwrap_or_else(|| home.iter().take(1).copied().collect());
        areas.push(area);
    }
}

/// The folder of the first thing a ticket may write.
fn folder(board: &Board, index: usize) -> Vec<&str> {
    let home = board.scope(index).home();
    let mut parts: Vec<&str> = home.split('/').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        return vec!["**"];
    }
    // `src/lib.rs` is a file; `src/api` is most likely a folder.
    if parts.last().is_some_and(|last| last.contains('.')) {
        parts.pop();
    }
    parts
}

/// Something that happened to a ticket.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub at: u64,
    pub what: What,
    /// Which try, counted from 1.
    pub attempt: u32,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckResult>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Routed,
    /// A new agent with a fresh copy of the project.
    Started,
    /// The same agent went on.
    Continued,
    Claimed,
    Asked,
    Allowed,
    Refused,
    Interrupted,
    /// Its own checks passed.
    Verified,
    ReviewStarted,
    ReviewApproved,
    ReviewFlagged,
    ReviewConfirmed,
    ReviewRejected,
    ReviewIncomplete,
    Integrated,
    Failed,
    /// The user sent it back to work.
    Retried,
    RevisedAndRestarted,
    /// The user had the same files judged once more.
    Rechecked,
    /// The user had something to say after it was handed in.
    Reopened,
    /// The user said something to its agent.
    Told,
    /// And took it back.
    Untold,
    Added,
    Changed,
    Removed,
    Held,
    Released,
    /// The user wants it done before others.
    First,
}

/// The life of one ticket, oldest first.
pub fn story(records: &[Record], ticket: &str) -> Vec<Entry> {
    let mut attempt = 0;
    let mut story = Vec::new();
    let mut mode = Mode::Draft;
    let mut said: Vec<(u64, &String)> = Vec::new();
    let mut suggestion: Option<&Edit> = None;
    let named = |tickets: &[String]| tickets.iter().any(|name| name == ticket);
    for record in records {
        let (what, text, checks) = match &record.event {
            Event::TurnStarted { step, .. } if step.ticket == ticket => {
                attempt = step.attempt;
                match step.turn {
                    1 => (What::Started, String::new(), Vec::new()),
                    _ => (What::Continued, String::new(), Vec::new()),
                }
            }
            Event::TurnEnded { step, outcome, .. } if step.ticket == ticket => match outcome {
                TurnOutcome::Claimed { summary, .. } => {
                    (What::Claimed, summary.clone(), Vec::new())
                }
                TurnOutcome::Asked { ask } => (What::Asked, ask.action.clone(), Vec::new()),
                TurnOutcome::Interrupted { why, .. } => {
                    (What::Interrupted, why.clone(), Vec::new())
                }
                TurnOutcome::Failed { failure } => (What::Failed, failure.to_string(), Vec::new()),
            },
            Event::Checked {
                step,
                outcome,
                evidence: Evidence { checks, .. },
            } if step.ticket == ticket => match outcome {
                CheckOutcome::Passed { .. } => (What::Verified, String::new(), checks.clone()),
                CheckOutcome::Failed { failure } => {
                    (What::Failed, failure.to_string(), checks.clone())
                }
            },
            Event::ReviewStarted { step, reviewer, .. } if step.ticket == ticket => {
                (What::ReviewStarted, reviewer.to_string(), Vec::new())
            }
            Event::ReviewConfirmed {
                ticket: name,
                commit,
                ..
            } if name == ticket => (What::ReviewConfirmed, commit.clone(), Vec::new()),
            Event::ReviewEnded { step, outcome, .. } if step.ticket == ticket => match outcome {
                ReviewOutcome::Approved { reason } => {
                    (What::ReviewApproved, reason.clone(), Vec::new())
                }
                ReviewOutcome::Flagged { reason } => {
                    (What::ReviewFlagged, reason.clone(), Vec::new())
                }
                ReviewOutcome::Failed { failure } => {
                    let what = if failure.cause == Cause::ReviewRejected {
                        What::ReviewRejected
                    } else {
                        What::ReviewIncomplete
                    };
                    (what, failure.detail.clone(), Vec::new())
                }
                ReviewOutcome::Interrupted => (What::Interrupted, String::new(), Vec::new()),
            },
            Event::Merged {
                step,
                outcome,
                checks,
            } if step.ticket == ticket => match outcome {
                MergeOutcome::Integrated { .. } => {
                    (What::Integrated, String::new(), checks.clone())
                }
                MergeOutcome::Failed { failure } => {
                    (What::Failed, failure.to_string(), checks.clone())
                }
            },
            Event::Answered {
                ticket: name,
                allowed,
                note,
                ..
            } if name == ticket => {
                let what = if *allowed {
                    What::Allowed
                } else {
                    What::Refused
                };
                (what, note.clone().unwrap_or_default(), Vec::new())
            }
            Event::Retried { tickets, note, .. } if named(tickets) => {
                (What::Retried, note.clone().unwrap_or_default(), Vec::new())
            }
            Event::Rechecked { tickets, .. } if named(tickets) => {
                (What::Rechecked, String::new(), Vec::new())
            }
            Event::Reopened { step, .. } if step.ticket == ticket => {
                (What::Reopened, String::new(), Vec::new())
            }
            // What was said to everyone is not part of one ticket's life.
            Event::Said { tickets, text, .. } if named(tickets) => {
                said.push((record.seq, text));
                (What::Told, text.clone(), Vec::new())
            }
            Event::Unsaid { note, .. } => match said.iter().find(|(id, _)| id == note) {
                Some((_, text)) => (What::Untold, text.to_string(), Vec::new()),
                None => continue,
            },
            Event::Held { tickets, on, .. } if named(tickets) => {
                let what = if *on { What::Held } else { What::Released };
                (what, String::new(), Vec::new())
            }
            Event::First {
                tickets, on: true, ..
            } if named(tickets) => (What::First, String::new(), Vec::new()),
            Event::Mode { mode: new, .. } => {
                mode = *new;
                continue;
            }
            Event::Routed {
                ticket: id,
                executor,
            } if id == ticket => (What::Routed, executor.clone(), Vec::new()),
            Event::Edited { edit, .. } => match edited(edit, ticket) {
                Some(what) => (what, String::new(), Vec::new()),
                None => continue,
            },
            Event::RevisedAndRestarted { ticket: spec, .. } if spec.id == ticket => {
                (What::RevisedAndRestarted, String::new(), Vec::new())
            }
            Event::PlanEnded {
                outcome: PlanOutcome::Ready { edit, .. },
                ..
            } => match edited(edit, ticket).filter(|_| mode == Mode::Draft) {
                Some(what) => (what, String::new(), Vec::new()),
                None => {
                    suggestion = Some(edit);
                    continue;
                }
            },
            Event::Decided { accepted, .. } => {
                let edit = suggestion.take().filter(|_| *accepted);
                match edit.and_then(|edit| edited(edit, ticket)) {
                    Some(what) => (what, String::new(), Vec::new()),
                    None => continue,
                }
            }
            _ => continue,
        };
        story.push(Entry {
            at: record.at,
            what,
            attempt,
            text,
            checks,
        });
    }
    story
}

fn edited(edit: &Edit, ticket: &str) -> Option<What> {
    if edit.add.iter().any(|new| new.id == ticket) {
        Some(What::Added)
    } else if edit.change.iter().any(|new| new.id == ticket) {
        Some(What::Changed)
    } else if edit.remove.iter().any(|name| name == ticket) {
        Some(What::Removed)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, claimed, end, integrate, put, start};
    use crate::goals::journal::{Cause, Failure, Next};

    fn areas_of(paths: &[&str]) -> Vec<String> {
        let ids: Vec<String> = (0..paths.len()).map(|n| format!("t{n}")).collect();
        let rows: Vec<(&str, &[&str], &str)> = ids
            .iter()
            .zip(paths)
            .map(|(id, path)| (id.as_str(), &[][..], *path))
            .collect();
        areas(&board(&rows))
    }

    #[test]
    fn groups_tickets_by_folders_that_tell_them_apart() {
        assert_eq!(
            areas_of(&["README.md", "docs/a.md", "**", "tests/x/y.rs"]),
            ["", "docs", "**", "tests"]
        );
        // Everything is below `crates/core/src`, so that alone says nothing.
        let deep = areas_of(&[
            "crates/core/src/api/a.rs",
            "crates/core/src/api/b.rs",
            "crates/core/src/db/a.rs",
            "crates/core/src/lib.rs",
            "docs",
        ]);
        assert_eq!(
            deep,
            [
                "crates/core/src/api",
                "crates/core/src/api",
                "crates/core/src/db",
                "crates/core/src",
                "docs"
            ]
        );
        // A hundred folders do not become a hundred areas.
        let many: Vec<String> = (0..100).map(|n| format!("src/part{n}/a.rs")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(areas_of(&many).iter().all(|area| area == "src"));
        // And files side by side stay together.
        assert!(areas_of(&["src/a.rs", "src/b.rs"])
            .iter()
            .all(|area| area == "src"));
    }

    #[test]
    fn a_new_ticket_joins_its_neighbours_without_moving_them() {
        let goal = board(&[
            ("a", &[], "src/api/a.rs"),
            ("b", &[], "src/db/b.rs"),
            ("c", &[], "docs/c.md"),
            ("d", &[], "src/api/v2/d.rs"),
            ("e", &[], "src/apiary/e.rs"),
            ("f", &[], "web/f.ts"),
            ("g", &[], "README.md"),
        ]);
        let mut areas = vec!["src/api".into(), "src/db".into(), "docs".into()];
        extend_areas(&mut areas, &goal);
        assert_eq!(
            areas,
            ["src/api", "src/db", "docs", "src/api", "src", "web", ""]
        );
    }

    #[test]
    fn a_row_remembers_every_stage_and_why_it_fell_back() {
        let mut goal = board(&[("a", &[], "a"), ("b", &["a"], "b")]);
        let step = start(&mut goal, "a");
        let failure = Failure {
            cause: Cause::TimedOut,
            detail: String::new(),
            next: Next::Fresh { hint: None },
            gave_up: false,
        };
        end(&mut goal, &step, TurnOutcome::Failed { failure }).unwrap();
        integrate(&mut goal, "a").unwrap();
        let store = Store::new(std::path::Path::new("/nowhere"), "g");
        let rows = rows(&goal, &store, &areas(&goal));
        let stages: Vec<(Stage, Option<Cause>)> = rows[0]
            .past
            .iter()
            .map(|moment| (moment.stage, moment.cause))
            .collect();
        assert_eq!(
            stages,
            [
                (Stage::Working, None),
                (Stage::Waiting, Some(Cause::TimedOut)),
                (Stage::Working, None),
                (Stage::Claimed, None),
                (Stage::Verified, None),
                (Stage::Integrated, None),
            ]
        );
        assert_eq!(
            (rows[1].depends_on.as_slice(), rows[1].ready),
            (&[0][..], true)
        );
    }

    #[test]
    fn tells_the_story_of_one_ticket() {
        let mut goal = board(&[("a", &[], "a"), ("b", &[], "b")]);
        let mut records = Vec::new();
        let step = goal.next_step(0);
        let mut tell = |goal: &mut Board, event: Event| {
            put(goal, event.clone()).unwrap();
            records.push(Record {
                seq: goal.updated_at / 1_000,
                at: goal.updated_at,
                event,
            });
        };
        let started = |step: &super::super::journal::Step| Event::TurnStarted {
            step: step.clone(),
            base: "base".into(),
            session: "s".into(),
            deadline: 0,
            reserved_usd: 1.0,
        };
        tell(&mut goal, started(&step));
        let other = goal.next_step(1);
        tell(&mut goal, started(&other));
        for tickets in [vec!["b".to_string()], vec!["a".to_string()]] {
            let (command, text) = ("x".to_string(), format!("hello {}", tickets[0]));
            let said = Event::Said {
                command: command.clone(),
                tickets,
                text,
            };
            tell(&mut goal, said);
            let note = goal.updated_at / 1_000;
            tell(&mut goal, Event::Unsaid { command, note });
        }
        tell(
            &mut goal,
            Event::TurnEnded {
                step,
                models: Default::default(),
                outcome: claimed(),
                session_usd: 0.1,
                estimated: false,
            },
        );
        let story = story(&records, "a");
        let told: Vec<(What, &str)> = story
            .iter()
            .map(|entry| (entry.what, entry.text.as_str()))
            .collect();
        assert_eq!(
            told,
            [
                (What::Started, ""),
                (What::Told, "hello a"),
                (What::Untold, "hello a"),
                (What::Claimed, "done")
            ]
        );
    }
}
