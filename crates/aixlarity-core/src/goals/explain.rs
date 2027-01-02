//! A read-only map of the work. Like poteto/how, start at the outcome,
//! then follow the actual handoffs to files and limitations. The only
//! source is the local journal. No fresh agent call, command or read receipt.
//!
//! The distinction between historical activity and evidence for the current
//! proposal matters: a previous review must never clear a replacement.

use super::board::{Board, Phase, Stage};
use super::checks::quality::{self, Gap};
use super::journal::{
    Cause, CheckOutcome, CheckResult, Event, MergeOutcome, Record, ReviewOutcome, TurnOutcome,
};
use super::models::ModelCheck;
use super::recap::{self, TicketRecap};
use super::spec::{Check, DesignDecision, Reviewer};
use super::view::{self, State, TicketDispatch};
use super::{scheduler, throttle};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io;

#[derive(Debug, Serialize)]
pub struct Report {
    pub goal: String,
    pub title: String,
    pub sequence: u64,
    pub result_revision: String,
    pub state: State,
    pub accepted: bool,
    /// All selected tickets integrated with matching evidence. The owner
    /// still decides whether to take the result into the original project.
    pub complete: bool,
    pub totals: Totals,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plan_decisions: Vec<PlanDecision>,
    pub tickets: Vec<Ticket>,
}

#[derive(Debug, Serialize)]
pub struct PlanDecision {
    pub ticket: String,
    pub title: String,
    pub decision: DesignDecision,
}

#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub tickets: usize,
    pub integrated: usize,
    /// Integrated tickets whose evidence is incomplete.
    pub missing: usize,
    pub approved: usize,
    pub confirmed: usize,
    pub executed: usize,
    pub cached: usize,
    pub manual: usize,
    /// Earlier integrations that share a changed path with a later one.
    pub changed_again: usize,
    /// Handoffs withheld across all attempts, including recovered ones.
    pub withheld: u32,
}

#[derive(Debug, Serialize)]
pub struct Ticket {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<DesignDecision>,
    pub stage: Stage,
    pub state: &'static str,
    pub held: bool,
    pub assigned: Reviewer,
    pub reviewer: Option<Reviewer>,
    pub depends_on: Vec<String>,
    pub relies_on: Vec<String>,
    /// Prerequisites absent from the base of the latest author turn.
    pub began_without: Vec<String>,
    pub follow_up_of: Option<String>,
    pub dispatch: Option<TicketDispatch>,
    pub cause: Option<Cause>,
    pub failure_seq: Option<u64>,
    pub history: TicketRecap,
    /// The latest setback may have been resolved several turns ago. Only
    /// the event type, reason code and position leave the journal.
    pub last_failure: Option<Setback>,
    /// Most recent author start, distinct from the current assignment.
    pub author: Option<Author>,
    pub claim: Option<u64>,
    pub alone: Option<Checks>,
    pub review: Option<Review>,
    pub merged: Option<Checks>,
    pub order: Option<usize>,
    pub files: Vec<String>,
    /// The last subsequent integration per path. A path can be touched
    /// again without invalidating its earlier tests or breaking behavior.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed_again: Vec<LaterEdit>,
    pub restored: usize,
    pub ignored: usize,
    pub manual: usize,
    /// A recognized gap in a check, without exposing the command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_gap: Option<Gap>,
    pub proven: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct LaterEdit {
    pub file: String,
    pub ticket: String,
    pub order: usize,
}

// A filtered report must still notice a later edit outside the selection.
// Ticket positions are stable, but are not ordered by completion. Store only
// the last touch per path, not a quadratic list of every pair of tickets.
fn last_edits(board: &Board) -> io::Result<BTreeMap<&str, (usize, usize)>> {
    let mut last = BTreeMap::new();
    for (i, ticket) in board.tickets.iter().enumerate() {
        if let Phase::Integrated { commit } = &ticket.phase {
            let order = board.integration_number(commit)?;
            for path in &ticket.evidence.files {
                let change = last.entry(path.as_str()).or_insert((order, i));
                if change.0 < order {
                    *change = (order, i);
                }
            }
        }
    }
    Ok(last)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Checkpoint {
    Agent,
    Isolation,
    Review,
    Integration,
}

#[derive(Debug, Serialize)]
pub struct Setback {
    pub seq: u64,
    pub checkpoint: Checkpoint,
    pub cause: Cause,
}

#[derive(Debug, Serialize)]
pub struct Author {
    pub by: Reviewer,
    /// Protocol metadata for this turn only, when supervision is enabled.
    pub model_check: Option<ModelCheck>,
    pub seq: u64,
    pub attempt: u32,
    pub turn: u32,
}

#[derive(Debug, Serialize)]
pub struct Review {
    pub by: Reviewer,
    pub model_check: Option<ModelCheck>,
    pub started: u64,
    pub decided: Option<u64>,
    pub verdict: Verdict,
    /// A flagged change may be confirmed by its owner. That does not
    /// turn the peer's assessment into an approval.
    pub confirmed: Option<u64>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Running,
    Approved,
    Flagged,
    Rejected,
    Interrupted,
    Incomplete,
    Withheld,
}

#[derive(Debug, Serialize)]
pub struct Checks {
    pub seq: u64,
    pub commit: Option<String>,
    pub expected: usize,
    pub executed: usize,
    pub cached: usize,
    pub failed: usize,
    pub passed: bool,
}

impl Checks {
    fn new(seq: u64, commit: Option<&String>, expected: &[Check], actual: &[CheckResult]) -> Self {
        // Historical logs can have an integration commit but no individual
        // results. Even a matching count is insufficient if the names differ.
        let cached = actual.iter().filter(|c| c.known).count();
        let failed = actual.iter().filter(|c| !c.passed).count();
        Self {
            seq,
            expected: expected.len(),
            executed: actual.len() - cached,
            cached,
            failed,
            passed: commit.is_some()
                && failed == 0
                && !expected.is_empty()
                && quality::gap(expected).is_none()
                && expected.len() == actual.len()
                && expected.iter().zip(actual).all(|(a, b)| a.name == b.name),
            commit: commit.cloned(),
        }
    }
}

fn assigned(board: &Board, index: usize) -> Reviewer {
    Reviewer {
        executor: board.executor_of(index).to_owned(),
        model: board.spec.model_of(board.ticket_spec(index)),
    }
}

#[derive(Default)]
struct Trail {
    last_failure: Option<Setback>,
    author: Option<Author>,
    claim: Option<u64>,
    alone: Option<Checks>,
    review: Option<Review>,
    merged: Option<Checks>,
    began_without: Vec<String>,
}

#[derive(Default)]
struct Replay {
    activity: BTreeMap<String, TicketRecap>,
    trails: BTreeMap<String, Trail>,
}

impl Replay {
    fn observe(&mut self, board: &Board, record: &Record) -> Result<(), String> {
        let seq = record.seq;
        recap::count(&mut self.activity, &record.event).map_err(|error| error.to_string())?;
        let id = match &record.event {
            Event::Edited { edit, .. } => {
                for removed in &edit.remove {
                    self.activity.remove(removed);
                    self.trails.remove(removed);
                }
                return Ok(());
            }
            Event::Decided { accepted: true, .. } => {
                // A planner can remove tickets, too. An ID may be reused
                // after removal, even for an unrelated ticket.
                let wanted = |id: &str| {
                    board
                        .position(id)
                        .is_some_and(|i| board.tickets[i].is_wanted())
                };
                self.activity.retain(|id, _| wanted(id));
                self.trails.retain(|id, _| wanted(id));
                return Ok(());
            }
            Event::TurnStarted { step, .. }
            | Event::TurnEnded { step, .. }
            | Event::Checked { step, .. }
            | Event::ReviewStarted { step, .. }
            | Event::ReviewEnded { step, .. }
            | Event::Merged { step, .. } => &step.ticket,
            Event::ReviewConfirmed { ticket, .. } => ticket,
            _ => return Ok(()),
        };
        let i = board.position(id).ok_or("unknown ticket in journal")?;
        let spec = board.ticket_spec(i);
        let trail = self.trails.entry(id.clone()).or_default();
        let failure = match &record.event {
            Event::TurnEnded {
                outcome: TurnOutcome::Failed { failure },
                ..
            } => Some((Checkpoint::Agent, failure)),
            Event::Checked {
                outcome: CheckOutcome::Failed { failure },
                ..
            } => Some((Checkpoint::Isolation, failure)),
            Event::ReviewEnded {
                outcome: ReviewOutcome::Failed { failure },
                ..
            } => Some((Checkpoint::Review, failure)),
            Event::Merged {
                outcome: MergeOutcome::Failed { failure },
                ..
            } => Some((Checkpoint::Integration, failure)),
            _ => None,
        };
        if let Some((checkpoint, failure)) = failure {
            trail.last_failure = Some(Setback {
                seq,
                checkpoint,
                cause: failure.cause,
            });
        }
        match &record.event {
            Event::TurnStarted { step, .. } => {
                *trail = Trail {
                    last_failure: trail.last_failure.take(),
                    author: Some(Author {
                        by: assigned(board, i),
                        model_check: None,
                        seq,
                        attempt: step.attempt,
                        turn: step.turn,
                    }),
                    began_without: board
                        .began_without(i)
                        .into_iter()
                        .map(|other| board.ticket_spec(other).id.clone())
                        .collect(),
                    ..Trail::default()
                };
            }
            Event::TurnEnded { outcome, .. } => {
                if let Some(author) = &mut trail.author {
                    author
                        .model_check
                        .clone_from(&board.tickets[i].author_model);
                }
                if matches!(outcome, TurnOutcome::Claimed { .. }) {
                    trail.claim = Some(seq);
                }
            }
            Event::Checked {
                outcome, evidence, ..
            } => {
                let commit = match outcome {
                    CheckOutcome::Passed { commit, .. } => Some(commit),
                    CheckOutcome::Failed { .. } => None,
                };
                trail.alone = Some(Checks::new(seq, commit, &spec.checks, &evidence.checks));
                // Rechecking the very same author turn invalidates the last
                // review even if the bytes or the commit happen to be equal.
                trail.review = None;
                trail.merged = None;
            }
            Event::ReviewStarted { reviewer, .. } => {
                trail.review = Some(Review {
                    by: reviewer.clone(),
                    model_check: None,
                    started: seq,
                    decided: None,
                    verdict: Verdict::Running,
                    confirmed: None,
                });
            }
            Event::ReviewEnded { outcome, .. } => {
                let review = trail.review.as_mut().ok_or("missing review start")?;
                review.decided = Some(seq);
                review
                    .model_check
                    .clone_from(&board.tickets[i].review_model);
                review.verdict = match outcome {
                    ReviewOutcome::Approved { .. } => Verdict::Approved,
                    ReviewOutcome::Flagged { .. } => Verdict::Flagged,
                    ReviewOutcome::Interrupted => Verdict::Interrupted,
                    ReviewOutcome::Failed { failure } => match failure.cause {
                        Cause::ReviewRejected => Verdict::Rejected,
                        Cause::ContextBlocked => Verdict::Withheld,
                        _ => Verdict::Incomplete,
                    },
                };
            }
            Event::ReviewConfirmed { .. } => {
                trail.review.as_mut().ok_or("missing review")?.confirmed = Some(seq);
            }
            Event::Merged {
                outcome, checks, ..
            } => {
                let commit = match outcome {
                    MergeOutcome::Integrated { commit } => Some(commit),
                    MergeOutcome::Failed { .. } => None,
                };
                trail.merged = Some(Checks::new(
                    seq,
                    commit,
                    board.spec.merged_checks(spec),
                    checks,
                ));
            }
            _ => (),
        }
        Ok(())
    }

    fn ticket(
        &mut self,
        board: &Board,
        i: usize,
        dispatch: Option<TicketDispatch>,
        last: &BTreeMap<&str, (usize, usize)>,
    ) -> io::Result<Ticket> {
        let spec = board.ticket_spec(i);
        let ticket = &board.tickets[i];
        let id = &spec.id;
        let history = self.activity.remove(id).unwrap_or_else(|| TicketRecap {
            id: id.clone(),
            ..TicketRecap::default()
        });
        let mut trail = self.trails.remove(id).unwrap_or_default();
        let order = match &ticket.phase {
            Phase::Integrated { commit } => Some(board.integration_number(commit)?),
            _ => None,
        };
        // A restart, an edit, or a recheck can be waiting to run. The board
        // may retain old evidence for diagnosis. Never present it as current.
        let failed = matches!(ticket.phase, Phase::Parked(_));
        let checked = matches!(
            ticket.phase,
            Phase::Review { .. } | Phase::Verified { .. } | Phase::Integrated { .. }
        ) || (failed
            && ticket.failure_seq.is_some_and(|seq| {
                trail.alone.as_ref().is_some_and(|c| c.seq == seq)
                    || trail
                        .review
                        .as_ref()
                        .is_some_and(|r| r.decided == Some(seq))
                    || trail.merged.as_ref().is_some_and(|c| c.seq == seq)
            }));
        if !checked {
            trail.alone = None;
            trail.review = None;
            trail.merged = None;
            if !matches!(ticket.phase, Phase::Claimed) {
                trail.claim = None;
            }
        }
        let evidence = (checked && !ticket.context_blocked()).then_some(&ticket.evidence);
        let files = evidence.map(|e| e.files.clone()).unwrap_or_default();
        let changed_again = files
            .iter()
            .filter_map(|file| {
                let &(newer, index) = last.get(file.as_str())?;
                (newer > order?).then(|| LaterEdit {
                    file: file.clone(),
                    ticket: board.ticket_spec(index).id.clone(),
                    order: newer,
                })
            })
            .collect();
        let reviewer = board.spec.reviewer_for(spec);
        let check_gap =
            quality::gap(&spec.checks).or_else(|| quality::gap(&board.spec.integration_checks));
        let proven = order.is_some()
            && check_gap.is_none()
            && trail.author.is_some()
            && trail.claim.is_some()
            && trail.alone.as_ref().is_some_and(|c| c.passed)
            && trail.merged.as_ref().is_some_and(|c| c.passed)
            && (reviewer.is_none()
                || trail
                    .review
                    .as_ref()
                    .is_some_and(|r| r.verdict == Verdict::Approved || r.confirmed.is_some()));
        Ok(Ticket {
            id: id.clone(),
            title: spec.title.clone(),
            decision: spec.decision.clone(),
            stage: ticket.phase.stage(),
            state: view::state(ticket),
            held: ticket.held,
            assigned: assigned(board, i),
            reviewer,
            depends_on: spec.depends_on.clone(),
            relies_on: spec.relies_on.clone(),
            began_without: trail.began_without,
            follow_up_of: ticket
                .follow_up_of
                .map(|idx| board.ticket_spec(idx).id.clone()),
            dispatch,
            cause: ticket
                .last_failure
                .as_ref()
                .filter(|_| failed)
                .map(|f| f.cause),
            failure_seq: ticket.failure_seq,
            history,
            last_failure: trail.last_failure,
            author: trail.author,
            claim: trail.claim,
            alone: trail.alone,
            review: trail.review,
            merged: trail.merged,
            order,
            files,
            changed_again,
            restored: evidence.map_or(0, |e| e.restored.len()),
            ignored: evidence.map_or(0, |e| e.ignored.len()),
            manual: spec.look_at.len(),
            check_gap,
            proven,
        })
    }
}

/// Read one complete prefix. Work may advance while it is displayed. Only the
/// engine writes to the goal, and no caller here can mark activity as read.
pub fn report(
    records: &[Record],
    running: bool,
    now: u64,
    only: Option<&str>,
) -> io::Result<Report> {
    let mut replay = Replay::default();
    let board =
        Board::replay_with(records, |b, r| replay.observe(b, r)).map_err(io::Error::other)?;
    let workers = throttle::room(&board, view::agents(&board)).agents;
    let decisions = scheduler::explain(&board, workers, now);
    let last = last_edits(&board)?;
    let mut tickets = Vec::new();
    let mut totals = Totals::default();
    for (i, decision) in decisions.iter().enumerate() {
        if !board.tickets[i].is_wanted() || only.is_some_and(|id| id != board.ticket_spec(i).id) {
            continue;
        }
        let dispatch = decision
            .as_ref()
            .map(|d| TicketDispatch::from_decision(&board, d));
        let item = replay.ticket(&board, i, dispatch, &last)?;
        totals.changed_again += usize::from(!item.changed_again.is_empty());
        totals.tickets += 1;
        totals.integrated += usize::from(item.order.is_some());
        totals.missing += usize::from(item.order.is_some() && !item.proven);
        totals.manual += item.manual;
        totals.withheld += item.history.withheld;
        if let Some(review) = &item.review {
            totals.approved += usize::from(review.verdict == Verdict::Approved);
            totals.confirmed += usize::from(review.confirmed.is_some());
        }
        for checks in item.alone.iter().chain(item.merged.iter()) {
            totals.executed += checks.executed;
            totals.cached += checks.cached;
        }
        tickets.push(item);
    }
    if let Some(id) = only.filter(|_| tickets.is_empty()) {
        return Err(super::unknown(id));
    }
    let plan_decisions = view::plan_tickets(&board)
        .filter(|ticket| only.is_none_or(|id| id == ticket.id))
        .filter_map(|ticket| {
            Some(PlanDecision {
                ticket: ticket.id.clone(),
                title: ticket.title.clone(),
                decision: ticket.decision.clone()?,
            })
        })
        .collect();
    let complete = !tickets.is_empty() && tickets.iter().all(|t| t.proven);
    Ok(Report {
        state: view::current_state(&board, running),
        accepted: board.accepted.is_some(),
        goal: board.goal,
        title: board.spec.title,
        sequence: board.sequence,
        result_revision: board.head,
        complete,
        totals,
        plan_decisions,
        tickets,
    })
}
