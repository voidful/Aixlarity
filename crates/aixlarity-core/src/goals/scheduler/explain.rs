//! Why each ticket waits, using one pass of the real dispatch algorithm.
//! No second ranking of agents, replay per ticket, or guesses based on totals.

use serde::Serialize;

use super::{plan_with, rests, Board, Mode, Phase, Stage};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Ready,
    Prerequisite,
    CheckDependency,
    Held,
    Draining,
    Planning,
    Workers,
    ProviderCapacity,
    Cooldown,
    Quota,
    Budget,
    Overlap,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Dispatch {
    pub reason: Reason,
    /// The selected author or reviewer, or the service imposing a limit.
    pub executor: Option<String>,
    /// End of an actual usage limit in milliseconds. Not an estimated start.
    pub until: Option<u64>,
    /// Index of one unfinished prerequisite, promise or conflicting ticket.
    pub other: Option<usize>,
}

/// Indexed like `board.tickets`. A preview, like [super::preview]: a pause or
/// draft prevents actual dispatch but still lets the user inspect the queue.
pub fn explain(board: &Board, workers: usize, now: u64) -> Vec<Option<Dispatch>> {
    with_plan(board, workers, now).1
}

/// A what-if comparison needs both spending caps and reasons for waiting.
/// Capture them in the same pass so a contested slot has only one winner.
pub(crate) fn with_plan(
    board: &Board,
    workers: usize,
    now: u64,
) -> (super::Plan, Vec<Option<Dispatch>>) {
    let mut report = Report(vec![None; board.tickets.len()]);
    let plan = plan_with(
        board,
        workers,
        now,
        |name| !rests(board, name, now),
        &mut report,
    );
    (plan, report.0)
}

/// A promise can let two authors work at once. Only count it when the
/// dependent actually has to wait for judgement. A hold takes precedence.
/// Keep the reasons on a row and the impact of user decisions in agreement.
pub(crate) fn waiting_on(board: &Board, i: usize) -> Option<(Reason, &[String])> {
    let ticket = &board.tickets[i];
    if ticket.held || !ticket.is_unfinished() {
        None
    } else if ticket.phase.stage() == Stage::Waiting && ticket.waiting_for > 0 {
        Some((Reason::Prerequisite, &board.ticket_spec(i).depends_on))
    } else if ticket.promised > 0
        && matches!(
            ticket.phase,
            Phase::Claimed | Phase::Verified { .. } | Phase::Review { running: false, .. }
        )
    {
        Some((Reason::CheckDependency, &board.ticket_spec(i).relies_on))
    } else {
        None
    }
}

/// Ordinary dispatch passes an empty report. It neither allocates rows nor
/// walks dependency lists to explain a decision that nobody requested.
#[derive(Default)]
pub(super) struct Report(Vec<Option<Dispatch>>);

impl Report {
    /// Account for tickets that never enter the candidate loop. Eligible
    /// tickets default to waiting for a worker: the loop stops when slots run
    /// out and replaces this default for every candidate that it considers.
    pub fn waiting(&mut self, board: &Board, planning: bool) {
        if self.0.is_empty() {
            return;
        }
        let missing = |names: &[String]| {
            names
                .iter()
                .filter_map(|name| board.position(name))
                .find(|&i| board.tickets[i].is_unfinished())
        };
        for (i, ticket) in board.tickets.iter().enumerate() {
            let waiting = ticket.phase.stage() == Stage::Waiting;
            let (reason, other) = if ticket.held && ticket.is_unfinished() {
                (Reason::Held, None)
            } else if let Some((reason, names)) = waiting_on(board, i) {
                (reason, missing(names))
            } else if !waiting {
                continue;
            } else if board.mode == Mode::Draining && ticket.attempt == 0 {
                (Reason::Draining, None)
            } else if planning {
                (Reason::Planning, None)
            } else {
                (Reason::Workers, None)
            };
            self.record(i, reason, None, None, other);
        }
    }

    pub fn record(
        &mut self,
        ticket: usize,
        reason: Reason,
        executor: Option<&str>,
        until: Option<u64>,
        other: Option<usize>,
    ) {
        if let Some(row) = self.0.get_mut(ticket) {
            *row = Some(Dispatch {
                reason,
                executor: executor.map(str::to_owned),
                until,
                other,
            });
        }
    }
}
