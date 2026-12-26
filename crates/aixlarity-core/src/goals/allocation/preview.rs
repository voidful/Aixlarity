//! Compare the next dispatch from a single journal snapshot. The scheduler
//! decides twice at the same instant. No command, executor or file is opened.
use std::collections::BTreeMap;

use serde::Serialize;

use super::{Allocation, Board, Phase};
use crate::goals::{
    commands::Command,
    journal::Mode,
    scheduler::{with_plan, Dispatch, Reason},
    spec::Quotas,
    throttle::{room, Room},
    view::{agents, TicketDispatch},
};

#[derive(Clone, Debug, Serialize)]
pub struct Preview {
    pub sequence: u64,
    pub at: u64,
    /// A cooldown or a plan usage window can expire without any new event.
    pub valid_until: Option<u64>,
    pub mode: Mode,
    pub before: Batch,
    pub after: Batch,
    /// At most twice the worker limit, even for a project with 5,000 tickets.
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Batch {
    pub room: Room,
    pub starts: usize,
    /// Upper bound for the new turns only. Neither an invoice nor a promise
    /// that they will spend this much.
    pub reserve_usd: f64,
    pub providers: Vec<Allocation>,
    pub waiting: BTreeMap<Reason, usize>,
}

/// Surface a lost place first. Equal headcounts can hide a complete change
/// in which tickets or reviewers get to work.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Wait,
    Switch,
    Start,
    Resize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub effect: Effect,
    pub ticket: String,
    pub title: String,
    pub review: bool,
    pub before: TicketDispatch,
    pub after: TicketDispatch,
    pub before_usd: Option<f64>,
    pub after_usd: Option<f64>,
}

struct Projection {
    batch: Batch,
    decisions: Vec<Option<Dispatch>>,
    caps: BTreeMap<usize, f64>,
}

fn project(board: &Board, now: u64) -> Projection {
    // The global throttle and each provider's limit are independent. Count
    // already occupied seats just as the running engine would.
    let room = room(board, agents(board));
    let (plan, decisions) = with_plan(board, room.agents, now);
    let mut providers = board.allocations(now);
    let mut waiting = BTreeMap::new();
    for decision in decisions.iter().flatten() {
        if decision.reason != Reason::Ready {
            *waiting.entry(decision.reason).or_default() += 1;
        }
    }
    super::count_starts(board, &mut providers, &plan.starts);
    Projection {
        batch: Batch {
            room,
            starts: plan.starts.len(),
            reserve_usd: plan.starts.iter().map(|s| s.cap_usd).sum(),
            providers,
            waiting,
        },
        decisions,
        caps: plan
            .starts
            .into_iter()
            .map(|s| (s.ticket, s.cap_usd))
            .collect(),
    }
}

/// Accept an owned snapshot so even the validation error path cannot change
/// a running board. The two sides differ only in the provider limits.
pub fn compare(mut board: Board, quotas: Quotas, now: u64) -> Result<Preview, String> {
    Command::Quotas {
        quotas: quotas.clone(),
    }
    .fit(&board)?;
    let before = project(&board, now);
    board.spec.limits.quotas = quotas;
    let after = project(&board, now);
    let valid_until = after
        .batch
        .providers
        .iter()
        .flat_map(|q| {
            [q.resting_until, q.window.map(|w| w.until)]
                .into_iter()
                .flatten()
        })
        .min();
    let mut changes = Vec::new();
    for (i, (old, new)) in before
        .decisions
        .into_iter()
        .zip(after.decisions)
        .enumerate()
    {
        let (Some(old), Some(new)) = (old, new) else {
            continue;
        };
        let before_usd = before.caps.get(&i).copied();
        let after_usd = after.caps.get(&i).copied();
        let effect = match (before_usd, after_usd) {
            (Some(_), None) => Effect::Wait,
            (None, Some(_)) => Effect::Start,
            (Some(_), Some(_)) if old.executor != new.executor => Effect::Switch,
            (Some(a), Some(b)) if (a - b).abs() > 1e-9 => Effect::Resize,
            _ => continue,
        };
        let spec = board.ticket_spec(i);
        changes.push(Change {
            effect,
            ticket: spec.id.clone(),
            title: spec.title.clone(),
            review: matches!(board.tickets[i].phase, Phase::Review { .. }),
            before: TicketDispatch::from_decision(&board, &old),
            after: TicketDispatch::from_decision(&board, &new),
            before_usd,
            after_usd,
        });
    }
    changes.sort_by_key(|c| c.effect);
    Ok(Preview {
        sequence: board.sequence,
        at: now,
        valid_until,
        mode: board.mode,
        before: before.batch,
        after: after.batch,
        changes,
    })
}
