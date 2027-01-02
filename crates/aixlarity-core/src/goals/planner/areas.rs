//! Plans that are too large for one planner.
//!
//! A planner that writes a hundred tickets gets careless, and everybody waits for
//! it. So it may divide the work into areas instead: parts of the project that share
//! no files. It writes only the tickets that several areas build on, with a promise
//! each. Then every area gets a planner of its own, all at the same time, which sees
//! these promises and the wish for its area. Cursor describes the same with planners
//! that have planners below them (docs/research/large-scale-agents.md, section 5).
//! Two levels are enough for the thousand tickets that a goal can have.

use std::collections::HashSet;

use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::super::board::Board;
use super::super::scope::{Occupied, Scope};
use super::super::spec::{Edit, TicketSpec};
use super::{conditions, in_full_spec, needs, new_ticket, schema, Bill, Cut, Draft, Job, Review};
use super::{Trouble, FIELDS, HOW_TO_CUT};

pub const MOST: usize = 12;
/// In one area.
const MOST_TICKETS: usize = 40;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Area {
    /// Its tickets get names that begin with this.
    pub id: String,
    pub title: String,
    /// What has to be done there.
    pub wish: String,
    /// Its tickets may write nowhere else.
    pub write: Vec<String>,
}

/// What the planner of one area answers.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    #[serde(default)]
    note: String,
    add: Vec<Draft>,
}

pub(super) fn explain() -> String {
    format!(
        "- `areas`: empty, unless the wish needs more than about 30 tickets. Then write only those \
         tickets yourself that several parts build on, such as shared interfaces, each with its \
         `promise`, and those that come at the very end. Divide the rest into 2 to {MOST} areas. \
         Each gets a planner of its own, all at the same time. These planners see your tickets, \
         but not each other's. So whatever two areas have to agree on must be a promise of one of \
         your tickets. A ticket of yours that needs a whole area to be finished names the area in \
         `depends_on`.\n\
         \u{20}   - `id`: short, at most 20 letters.\n\
         \u{20}   - `title`: one line for the user.\n\
         \u{20}   - `wish`: what has to be done there, for somebody who has not seen your plan.\n\
         \u{20}   - `write`: files and folders that only this area changes.\n"
    )
}

fn scope(board: &Board, area: &Area) -> Result<Scope, String> {
    let scope = Scope::new(&area.write, &[], &board.spec.protected);
    scope.map_err(|error| format!("area '{}': {error}", area.id))
}

/// Whether the areas can be planned and worked on apart from each other.
pub(super) fn check(board: &Board, areas: &[Area]) -> Result<(), String> {
    if areas.len() > MOST {
        return Err(format!(
            "it has {} areas, and {MOST} is the most",
            areas.len()
        ));
    }
    let mut taken = Occupied::default();
    let mut names = HashSet::new();
    for area in areas {
        let id = &area.id;
        let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if id.is_empty() || id.len() > 20 || id.starts_with('-') || !id.chars().all(is_plain) {
            return Err(format!(
                "'{id}' cannot be the id of an area: at most 20 lower case letters, digits and '-'"
            ));
        }
        if !names.insert(id) {
            return Err(format!("there are two areas '{id}'"));
        }
        if area.wish.trim().is_empty() || area.write.is_empty() {
            return Err(format!("area '{id}' needs a wish and files it may write"));
        }
        let scope = scope(board, area)?;
        if taken.clashes_with(&scope) {
            return Err(format!(
                "area '{id}' may write the same files as another one, and then their tickets would \
                 wait for each other"
            ));
        }
        taken.add(&scope);
    }
    Ok(())
}

/// Tickets of an area do not exist yet, so nothing can depend on them. Remember who
/// wants to.
pub(super) fn take_out(edit: &mut Edit, areas: &[Area]) -> Vec<(usize, String)> {
    let is_area = |name: &String| areas.iter().any(|area| area.id == *name);
    let is_ticket: HashSet<String> = edit.add.iter().map(|new| new.id.clone()).collect();
    let mut after = Vec::new();
    for (position, ticket) in edit.add.iter_mut().enumerate() {
        ticket.depends_on.retain(|name| {
            let waits = is_area(name) && !is_ticket.contains(name);
            if waits {
                after.push((position, name.clone()));
            }
            !waits
        });
    }
    after
}

pub(super) async fn plan(
    job: &Job,
    cut: Cut,
    stop: &watch::Receiver<bool>,
    bill: &mut Bill,
) -> Result<(Edit, String), String> {
    let Cut {
        mut edit,
        note,
        areas,
        after,
    } = cut;
    job.announce(&format!("{} more planners, one for each area", areas.len()));
    let share = (job.cap_usd - bill.usd).max(0.0) / areas.len() as f64;
    let shared = edit.clone();
    let plans = stream::iter(0..areas.len())
        .map(|index| plan_one(job, &areas, index, &shared, share, stop))
        .buffered(job.board.planning_workers().clamp(1, MOST));
    let plans: Vec<_> = plans.collect().await;

    let mut notes = vec![note];
    let mut missing = Vec::new();
    for (area, (result, cost)) in areas.iter().zip(plans) {
        *bill += cost;
        match result {
            Ok((tickets, note)) => {
                for (position, _) in after.iter().filter(|(_, name)| *name == area.id) {
                    let ids = tickets.iter().map(|ticket| ticket.id.clone());
                    edit.add[*position].depends_on.extend(ids);
                }
                edit.add.extend(tickets);
                if !note.is_empty() {
                    notes.push(format!("{}: {note}", area.title.trim()));
                }
            }
            Err(why) => missing.push((area, why)),
        }
    }
    if *stop.borrow() {
        return Err("it was stopped".to_string());
    }
    if let Some((area, why)) = missing.first().filter(|_| missing.len() == areas.len()) {
        return Err(format!("no area could be planned. '{}': {why}", area.title));
    }
    // What the others have planned is worth something without it, and costs again if
    // it is thrown away.
    for (area, why) in &missing {
        notes.push(format!(
            "There are no tickets for \"{}\" yet, because its planner failed: {why}. Ask for this \
             part again. Tickets that should come after it do not wait for it.",
            area.title.trim()
        ));
    }
    let fits = job.board.with(&edit);
    fits.map_err(|why| format!("the parts of the plan do not fit together: {why}"))?;
    notes.retain(|note| !note.is_empty());
    Ok((edit, notes.join("\n\n")))
}

type Planned = (Result<(Vec<TicketSpec>, String), String>, Bill);

async fn plan_one(
    job: &Job,
    areas: &[Area],
    index: usize,
    shared: &Edit,
    share: f64,
    stop: &watch::Receiver<bool>,
) -> Planned {
    let area = &areas[index];
    let mut turn = job.turn(
        &format!("_area-{}", area.id),
        prompt(job, areas, index, shared),
        schema(false),
    );
    turn.cap_usd = share;
    let mut bill = Bill::default();
    let read = |text: &str| read(&job.board, area, shared, text);
    let review = |(tickets, _): &(Vec<TicketSpec>, String)| {
        let mut edit = shared.clone();
        edit.add.extend(tickets.iter().cloned());
        Review {
            needs: needs(&job.board, &edit, tickets),
            doubt: None,
        }
    };
    let result = job.ask(turn, read, review, stop, &mut bill).await;
    (result, bill)
}

fn read(
    board: &Board,
    area: &Area,
    shared: &Edit,
    text: &str,
) -> Result<(Vec<TicketSpec>, String), Trouble> {
    let answer: Answer = serde_json::from_str(text)
        .map_err(|error| Trouble::Plan(format!("it is not readable: {error}")))?;
    if answer.add.is_empty() {
        return Err(Trouble::End(match answer.note.trim() {
            "" => "it found nothing to do".to_string(),
            note => note.to_string(),
        }));
    }
    let tickets = named(area, answer.add.into_iter().map(new_ticket).collect());
    let home = scope(board, area).map_err(Trouble::Plan)?;
    for ticket in &tickets {
        super::require_evidence(ticket)?;
        // What is wrong with a scope as such, `with` says below.
        let scope = board.spec.scope(ticket).map_err(Trouble::Plan)?;
        if !home.contains(&scope) {
            return Err(Trouble::Plan(format!(
                "'{}' may write {}, but this area only has {}",
                ticket.id,
                scope.describe(),
                home.describe()
            )));
        }
    }
    let mut edit = shared.clone();
    edit.add.extend(tickets.iter().cloned());
    board.with(&edit).map_err(Trouble::Plan)?;
    Ok((tickets, answer.note.trim().to_string()))
}

/// Planners do not see each other's names, so two of them could choose the same.
fn named(area: &Area, mut tickets: Vec<TicketSpec>) -> Vec<TicketSpec> {
    let beginning = format!("{}-", area.id);
    let own: HashSet<String> = tickets.iter().map(|ticket| ticket.id.clone()).collect();
    let rename = |name: &mut String| {
        if own.contains(name.as_str()) && !name.starts_with(&beginning) {
            name.insert_str(0, &beginning);
        }
    };
    for ticket in &mut tickets {
        rename(&mut ticket.id);
        ticket.depends_on.iter_mut().for_each(rename);
        ticket.relies_on.iter_mut().for_each(rename);
    }
    tickets
}

fn prompt(job: &Job, areas: &[Area], index: usize, shared: &Edit) -> String {
    let area = &areas[index];
    let files = area.write.join(", ");
    let others: Vec<String> = areas
        .iter()
        .filter(|other| other.id != area.id)
        .map(|other| {
            format!(
                "- {} (writes {})",
                other.title.trim(),
                other.write.join(", ")
            )
        })
        .collect();
    let mut text = format!(
        "You plan one part of a larger piece of work of many coding agents on the project in your \
         current directory. Read what you need to understand your part, then answer with a list of \
         tickets for it. Do not do the work yourself, and do not change files.\n\
         \n\
         # What the user wants, all in all\n\
         \n\
         {wish}\n\
         \n\
         # Your part: {title}\n\
         \n\
         {part}\n\
         \n\
         Your tickets may only write here: {files}\n",
        wish = job.request.wish().trim(),
        title = area.title.trim(),
        part = area.wish.trim(),
    );
    if !others.is_empty() {
        text.push_str(&format!(
            "\n# The other parts\n\
             \n\
             Others plan them at this moment. You will not see their tickets, so do not plan \
             anything for them, and do not count on what is only said here:\n\
             \n\
             {}\n",
            others.join("\n")
        ));
    }
    if !shared.add.is_empty() {
        let shared: Vec<String> = shared.add.iter().map(in_full_spec).collect();
        text.push_str(&format!(
            "\n# Tickets that all parts can build on\n\
             \n\
             They are on the list already. Name them in `relies_on` if their promise is enough for \
             you to begin, and in `depends_on` if you need their files.\n\
             \n\
             {}\n",
            shared.join("\n")
        ));
    }
    text.push_str(&conditions(&job.board));
    text.push_str(HOW_TO_CUT);
    text.push_str(&format!(
        "\n# Your answer\n\
         \n\
         - `add`: the tickets, at most {MOST_TICKETS}.\n\
         {FIELDS}\
         - `note`: what the user should know about this part before the work starts, in one or two \
         sentences. If nothing, leave it empty.\n\
         \n\
         Write titles, `look_at` and the note in the language of the user's wish.\n",
    ));
    text
}
