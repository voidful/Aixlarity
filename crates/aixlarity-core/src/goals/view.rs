//! What people see of a goal: numbers first, then what needs them.
//!
//! One person can follow a handful of conversations and no more, so this shows
//! none. It counts states, names the bottleneck, and puts requests with the
//! same cause into one line. The CLI and the collaboration page both draw from here.

mod deliveries;
pub use deliveries::{
    deliveries, CorrectionProof, Corrections, Deliveries, Delivery, FollowUp, FollowUpState,
    InstructionCheck, Verdict,
};
mod waits;
pub(crate) use waits::summary as wait_summary;
pub use waits::{report as wait_report, WaitReport, WaitStep, WaitSummary, WaitTrace};

use std::collections::BTreeMap;

use serde::Serialize;

use super::activity::Activity;
use super::board::{Board, Note, Phase, Planning, Ticket};
use super::journal::{Cause, CheckResult, Evidence, Mode};
use super::launch;
use super::repo::opening;
use super::scheduler::plan;
use super::spec::{Edit, Reviewer, TicketSpec, MAX_WORKERS};
use super::store::Store;
use super::throttle::{room, Brake, Room};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GoalView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub funding: Option<super::spec::Funding>,
    /// Inclusive upper bound for a recap of this exact view.
    pub sequence: u64,
    /// Changes only on integration. A progress update or a new budget
    /// must not invalidate a result someone is still reading.
    pub result_revision: String,
    /// A quick signal for the acceptance card. The owner can inspect the
    /// exact gaps in the report without putting commands in the live view.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub weak_checks: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_decisions: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_plan_decisions: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_workers: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub quotas: Vec<super::allocation::Allocation>,
    pub id: String,
    pub title: String,
    pub workspace: String,
    pub executor: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub team: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<Reviewer>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supervise: bool,
    pub state: State,
    pub mode: Mode,
    pub mode_reason: Option<String>,
    /// Whether a process is working on it right now.
    pub running: bool,
    pub counts: Counts,
    /// The most agents that may work at the same time.
    pub workers: usize,
    /// How many may do so now, and why not all of them.
    pub room: Room,
    /// The user wants them all, whatever speaks against it.
    pub exactly: bool,
    /// As many as this kind of agent allows.
    pub most_workers: usize,
    pub spent_usd: f64,
    /// Some agent was cut off before it could report its cost.
    pub estimated: bool,
    pub budget_usd: Option<f64>,
    pub bottleneck: Option<String>,
    pub needs: Vec<Need>,
    /// What the user last asked for in their own words.
    pub request: Option<RequestView>,
    /// What the user told everyone, oldest first.
    pub guidance: Vec<Guidance>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_messages: bool,
    /// How many findings of agents others go by.
    pub findings: usize,
    /// When something the user wanted came too late, and why.
    pub refused: Option<(u64, String)>,
    pub accepted: bool,
    /// The result as a branch on GitHub, or wherever `origin` is.
    pub published: Option<PublishedView>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PublishedView {
    pub branch: String,
    /// Where a pull request can be opened.
    pub page: Option<String>,
    /// Nothing was integrated since.
    pub newest: bool,
}

/// What the user wants and what is happening, in one word.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Draft,
    /// A draft whose tickets are being written.
    Planning,
    Running,
    /// Starts nothing new.
    Finishing,
    /// Told to end, but its agents are not gone yet.
    Stopping,
    /// Nothing can go on without the user.
    NeedsYou,
    /// Should be running, but no process works on it.
    Interrupted,
    Paused,
    Stopped,
    Finished,
    /// The result is in the project.
    Accepted,
}

/// Every ticket is in exactly one of these. "Says it is done", "passed alone"
/// and "integrated" are three different things and never added up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Counts {
    pub total: usize,
    pub integrated: usize,
    pub verified: usize,
    pub claimed: usize,
    pub working: usize,
    pub waiting: usize,
    /// Cannot go on without the user.
    pub blocked: usize,
    /// The user wants them left alone for now, wherever they stand.
    pub held: usize,
    /// Of those that are handed in, the ones that cannot be judged before
    /// something they rely on is integrated.
    pub early: usize,
    /// Of all of them, those that came after the agents had begun. A plan that
    /// grows while people wait for its end should say so.
    pub late: usize,
}

/// What the user told everyone.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Guidance {
    pub id: u64,
    pub text: String,
    /// Agents that have yet to read it.
    pub unread: usize,
}

/// What one agent found out and others are told.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FindingView {
    pub id: usize,
    pub ticket: String,
    pub text: String,
    pub files: Vec<String>,
    /// Something that did not work.
    pub failed: bool,
    /// The ticket that has changed one of the files since. Nobody goes by it now.
    pub outdated_by: Option<String>,
    /// Others are told.
    pub holds: bool,
}

/// All but those that the user threw away, the newest first.
pub fn findings(board: &Board) -> Vec<FindingView> {
    let known = board.findings.iter().rev().filter(|known| !known.forgotten);
    let id = |index: usize| board.ticket_spec(index).id.clone();
    known
        .map(|known| FindingView {
            id: known.id,
            ticket: id(known.ticket),
            text: known.finding.text.clone(),
            files: known.finding.files.clone(),
            failed: known.finding.failed,
            outdated_by: known.outdated.map(id),
            holds: known.holds(board),
        })
        .collect()
}

/// The next plan is either a proposal on a running goal or the draft before
/// the first start. Earlier proposals belong to the journal.
pub(super) fn plan_tickets(board: &Board) -> impl Iterator<Item = &TicketSpec> {
    let edit = match board.request.as_ref().map(|request| &request.state) {
        Some(Planning::Ready { edit, .. }) => Some(edit),
        _ => None,
    };
    let drafted = edit.is_none() && board.mode == Mode::Draft;
    edit.into_iter()
        .flat_map(|edit| edit.add.iter().chain(&edit.change))
        .chain(
            board
                .tickets
                .iter()
                .zip(&board.spec.tickets)
                .filter(move |(ticket, _)| drafted && ticket.is_wanted())
                .map(|(_, spec)| spec),
        )
}

/// Words on their way to become tickets.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RequestView {
    pub text: String,
    /// Tickets the words refer to.
    pub about: Vec<String>,
    /// They say what should be different about a suggestion, which is still there.
    pub revises: bool,
    pub stage: RequestStage,
    pub at: u64,
    /// While an agent works on it: since when, and until when at most.
    pub since: Option<u64>,
    pub deadline: Option<u64>,
    /// What the agent does right now. Only for those who can see its records.
    pub doing: Option<Activity>,
    /// What the agent wants the user to know about its plan.
    pub note: String,
    /// Why there is no plan, or why it does not fit any more.
    pub why: Option<String>,
    /// What a suggestion would do to the list.
    pub add: Vec<String>,
    pub change: Vec<String>,
    pub remove: Vec<String>,
    /// The most that the added tickets may cost.
    pub most_usd: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestStage {
    Waiting,
    Busy,
    /// Tickets are ready, and the user has to say yes.
    Ready,
    /// The tickets are on the list.
    Adopted,
    Failed,
}

/// One decision for the user, however many tickets it concerns.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Need {
    pub kind: NeedKind,
    pub title: String,
    /// Distinct tickets waiting on any item, even through several paths.
    /// Other prerequisites may still remain after the user decides.
    pub holds_up: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedKind {
    /// A high-impact command waits for a yes or no.
    Approve,
    /// Out of tries.
    Look,
    /// Tickets that an agent wrote for the user's words.
    Suggestion,
    /// The user's words did not become tickets.
    NoPlan,
    Quotas,
    Budget,
    /// Nothing is left but tickets on hold.
    Held,
    /// It stopped itself.
    Paused,
    /// Finished; the result can go into the project.
    Accept,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub ticket: String,
    pub title: String,
    /// The full command, why the ticket failed, or what would happen to it.
    pub detail: String,
    /// What its agent says about that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_seq: Option<u64>,
    pub since: u64,
    /// Tickets currently waiting to start or be checked, directly or indirectly.
    pub holds_up: usize,
    /// Its work is there and only failed its checks. If something else was wrong,
    /// it can be judged once more without an agent.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_be_checked: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub context_blocked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<u64>,
}

/// One ticket with everything known about it.
#[derive(Clone, Debug, Serialize)]
pub struct TicketView {
    pub id: String,
    pub title: String,
    pub state: &'static str,
    /// Standalone ticket reads use stable names. The live UI receives the
    /// same decision on its timeline row so it can refresh without a dossier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<TicketDispatch>,
    pub held: bool,
    pub since: u64,
    pub depends_on: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up_of: Option<String>,
    pub relies_on: Vec<String>,
    /// Of these, the ones that have to be integrated before it is judged.
    pub promised: usize,
    /// What others may rely on before it is done.
    pub promise: Option<String>,
    pub scope: String,
    pub attempt: u32,
    pub failures: u32,
    pub tries: u32,
    pub spent_usd: f64,
    pub budget_usd: f64,
    /// The agent's own words, not a finding.
    pub summary: String,
    pub evidence: Evidence,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<Reviewer>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supervise: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_review: Option<super::board::PendingReview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_model: Option<super::models::ModelCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_model: Option<super::models::ModelCheck>,
    pub last_failure: Option<LastFailure>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub context_blocked: bool,
    /// What the user said about it, oldest first.
    pub notes: Vec<Note>,
    /// Only broadcasts that applied to this ticket, including its initial
    /// prompt. A later broadcast to everyone cannot change a past handoff.
    pub guidance_ids: Vec<u64>,
    pub session: String,
    /// Where its files are while it is unfinished.
    pub directory: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TicketDispatch {
    pub reason: super::scheduler::Reason,
    pub executor: Option<String>,
    /// Unix milliseconds, when an executor has reported a cooldown.
    pub until: Option<u64>,
    /// One actual predecessor or another ticket with overlapping scope.
    pub other: Option<String>,
    /// Only the requested ticket gets the full explanation. The live timeline
    /// still sends each relationship once, not once per downstream ticket.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<WaitTrace>,
}

impl TicketDispatch {
    /// Numeric row positions are local to one scheduler pass. Give command
    /// line and UI clients the stable ticket ID instead.
    pub(crate) fn from_decision(board: &Board, d: &super::scheduler::Dispatch) -> Self {
        Self {
            reason: d.reason,
            executor: d.executor.clone(),
            until: d.until,
            other: d.other.map(|i| board.ticket_spec(i).id.clone()),
            trace: None,
        }
    }
}

pub fn dispatch(board: &Board, index: usize, now: u64) -> Option<TicketDispatch> {
    let workers = room(board, agents(board)).agents;
    let decisions = super::scheduler::explain(board, workers, now);
    let mut dispatch = TicketDispatch::from_decision(board, decisions.get(index)?.as_ref()?);
    dispatch.trace = waits::trace(board, &decisions, index);
    Some(dispatch)
}

#[derive(Clone, Debug, Serialize)]
pub struct LastFailure {
    pub cause: Cause,
    pub text: &'static str,
    pub detail: String,
}

fn ticket_counts(board: &Board) -> Counts {
    let mut counts = Counts::default();
    for ticket in board.tickets.iter().filter(|ticket| ticket.is_wanted()) {
        counts.total += 1;
        counts.late += usize::from(ticket.late);
        let handed_in = matches!(ticket.phase, Phase::Claimed | Phase::Verified { .. });
        counts.early += usize::from(handed_in && !ticket.held && !ticket.can_be_judged());
        *match ticket.phase {
            Phase::Integrated { .. } => &mut counts.integrated,
            _ if ticket.held => &mut counts.held,
            Phase::Verified { .. } => &mut counts.verified,
            Phase::Claimed => &mut counts.claimed,
            Phase::Working | Phase::Review { running: true, .. } => &mut counts.working,
            Phase::Review { running: false, .. } => &mut counts.waiting,
            Phase::Queued(_) | Phase::Dropped => &mut counts.waiting,
            Phase::Asking(_) | Phase::Parked(_) => &mut counts.blocked,
        } += 1;
    }
    counts
}

pub fn goal(board: &Board, running: bool, now: u64) -> GoalView {
    let counts = ticket_counts(board);
    let request = request(board);
    let mut quotas = board.allocations(now);
    let workers = agents(board);
    let room = room(board, workers);
    if !quotas.is_empty() && board.mode == Mode::Draft && !board.planning_busy() {
        let starts = super::scheduler::preview(board, room.agents, now);
        super::allocation::count_starts(board, &mut quotas, &starts);
    }
    GoalView {
        funding: board.spec.limits.funding,
        sequence: board.sequence,
        result_revision: board.head.clone(),
        weak_checks: board.accepted.is_none() && board.is_done() && weak_checks(board),
        has_decisions: board
            .tickets
            .iter()
            .zip(&board.spec.tickets)
            .any(|(ticket, spec)| ticket.is_wanted() && spec.decision.is_some()),
        has_plan_decisions: plan_tickets(board).any(|ticket| ticket.decision.is_some()),
        requested_workers: (!quotas.is_empty()).then_some(board.workers),
        quotas,
        id: board.goal.clone(),
        title: board.spec.title.clone(),
        workspace: board.workspace.clone(),
        executor: board.spec.executor.clone(),
        team: board.spec.team.clone(),
        reviewer: board.spec.reviewer.clone(),
        supervise: board.spec.supervise,
        state: goal_state(board, &counts, running),
        mode: board.mode,
        mode_reason: board.mode_reason.clone(),
        running,
        counts,
        workers,
        room,
        exactly: board.spec.limits.exactly,
        most_workers: most_workers(board),
        spent_usd: board.spent_usd(),
        estimated: board.tickets.iter().any(|ticket| ticket.estimated),
        budget_usd: board.budget_usd,
        bottleneck: bottleneck(board, &counts, now),
        needs: needs(board, &counts, request.as_ref(), running),
        request,
        has_messages: !board.guidance.is_empty()
            || board.tickets.iter().any(|t| t.words().next().is_some()),
        guidance: board
            .guidance
            .iter()
            .map(|note| Guidance {
                id: note.id,
                text: note.text.clone(),
                unread: board.not_read_by(note.id),
            })
            .collect(),
        findings: {
            let findings = board.findings.iter();
            findings.filter(|known| known.holds(board)).count()
        },
        refused: board.refused.clone(),
        accepted: board.accepted.is_some(),
        published: board.published.as_ref().map(|published| PublishedView {
            branch: published.branch.clone(),
            page: published.page.clone(),
            newest: published.head == board.head,
        }),
        created_at: board.created_at,
        updated_at: board.updated_at,
    }
}

/// How many agents may work at the same time: what the user wants, as far as this
/// kind of agent allows it.
pub fn agents(board: &Board) -> usize {
    board.workers.min(most_workers(board))
}

/// Together, if several kinds work on this goal.
fn most_workers(board: &Board) -> usize {
    // Match Crew::max_workers. Per-provider ceilings are applied by the
    // scheduler, not a second time against the whole team. Otherwise two
    // agents finishing under a newly lowered limit steal another team's slot.
    board
        .spec
        .executors()
        .into_iter()
        .map(launch::most_workers)
        .sum::<usize>()
        .min(MAX_WORKERS)
}

fn request(board: &Board) -> Option<RequestView> {
    let request = board.request.as_ref()?;
    let mut view = RequestView {
        text: request.text.clone(),
        about: request.about.clone(),
        revises: request.before.is_some(),
        stage: RequestStage::Waiting,
        at: request.at,
        since: None,
        deadline: None,
        doing: None,
        note: String::new(),
        why: None,
        add: Vec::new(),
        change: Vec::new(),
        remove: Vec::new(),
        most_usd: 0.0,
    };
    if let Some(edit) = request.suggestion() {
        let ids = |list: &[super::spec::TicketSpec]| -> Vec<String> {
            list.iter().map(|ticket| ticket.id.clone()).collect()
        };
        (view.add, view.change) = (ids(&edit.add), ids(&edit.change));
        view.remove.clone_from(&edit.remove);
    }
    match &request.state {
        Planning::Waiting => {}
        Planning::Busy {
            since, deadline, ..
        } => {
            view.stage = RequestStage::Busy;
            (view.since, view.deadline) = (Some(*since), Some(*deadline));
        }
        Planning::Ready { edit, note } => {
            view.stage = RequestStage::Ready;
            view.note.clone_from(note);
            // The goal went on while the user was thinking.
            view.why = board.with(edit).err();
            let budgets = edit
                .add
                .iter()
                .map(|ticket| board.spec.ticket_budget(ticket));
            view.most_usd = budgets.sum();
        }
        Planning::Adopted { note } => {
            view.stage = RequestStage::Adopted;
            view.note.clone_from(note);
        }
        Planning::Failed { why } => {
            view.stage = RequestStage::Failed;
            view.why = Some(why.clone());
        }
    }
    Some(view)
}

/// Whether an agent writes tickets, or is about to.
fn is_planning(board: &Board) -> bool {
    let state = board.request.as_ref().map(|request| &request.state);
    matches!(state, Some(Planning::Waiting | Planning::Busy { .. }))
}

pub(super) fn current_state(board: &Board, running: bool) -> State {
    goal_state(board, &ticket_counts(board), running)
}

fn goal_state(board: &Board, counts: &Counts, running: bool) -> State {
    if board.is_done() {
        return match board.accepted {
            Some(_) => State::Accepted,
            None => State::Finished,
        };
    }
    let could_go_on = || !is_quiet(counts) || !plan(board, usize::MAX).starts.is_empty();
    match (board.mode, running) {
        (Mode::Draft, true) if is_planning(board) => State::Planning,
        (Mode::Draft, _) => State::Draft,
        (Mode::Running, true) => State::Running,
        (Mode::Draining, true) => State::Finishing,
        (Mode::Running | Mode::Draining, false) if could_go_on() => State::Interrupted,
        (Mode::Running | Mode::Draining, false) => State::NeedsYou,
        (Mode::Paused | Mode::Stopped, true) => State::Stopping,
        (Mode::Paused, false) => State::Paused,
        (Mode::Stopped, false) => State::Stopped,
    }
}

/// No agent, no check and no merge is at work or due.
fn is_quiet(counts: &Counts) -> bool {
    counts.working + counts.claimed + counts.verified == counts.early
}

/// The plan's transitive closure also includes agents that can already work.
/// Build just the live dependency edges, only when there is a decision. Reuse
/// the marks across walks so a thousand unrelated questions cost linear time.
struct Waiters {
    children: Vec<Vec<usize>>,
    seen: Vec<usize>,
    walk: usize,
    queue: Vec<usize>,
}

impl Waiters {
    fn new(board: &Board) -> Self {
        let n = board.tickets.len();
        let mut children = vec![Vec::new(); n];
        for child in 0..n {
            if let Some((_, names)) = super::scheduler::waiting_on(board, child) {
                for parent in names.iter().filter_map(|id| board.position(id)) {
                    if board.tickets[parent].is_unfinished() {
                        children[parent].push(child);
                    }
                }
            }
        }
        Self {
            children,
            seen: vec![0; n],
            walk: 0,
            queue: Vec::new(),
        }
    }

    fn count(&mut self, roots: impl IntoIterator<Item = usize>) -> usize {
        self.walk += 1;
        self.queue.clear();
        for root in roots {
            self.seen[root] = self.walk;
            self.queue.push(root);
        }
        let mut count = 0;
        while let Some(index) = self.queue.pop() {
            for &next in &self.children[index] {
                if self.seen[next] != self.walk {
                    self.seen[next] = self.walk;
                    count += 1;
                    self.queue.push(next);
                }
            }
        }
        count
    }
}

fn needs(
    board: &Board,
    counts: &Counts,
    request: Option<&RequestView>,
    running: bool,
) -> Vec<Need> {
    let mut groups: BTreeMap<(NeedKind, String), Vec<Item>> = BTreeMap::new();
    let mut waits = None;
    for (index, ticket) in board.tickets.iter().enumerate() {
        let (key, detail, said, call) = match &ticket.phase {
            // The user knows, and wants to deal with it later.
            _ if ticket.held => continue,
            Phase::Asking(ask) => (
                (NeedKind::Approve, ask.cause.clone()),
                ask.action.clone(),
                None,
                Some(ask.call.clone()),
            ),
            Phase::Parked(_) => {
                let failure = ticket.last_failure.as_ref();
                let cause = failure.map_or("stopped", |failure| failure.cause.describe());
                let detail = failure.map_or(String::new(), |failure| failure.detail.clone());
                let said = failure
                    .filter(|failure| failure.cause.follows_a_claim())
                    .map(|_| opening(&ticket.summary))
                    .filter(|said| !said.is_empty());
                ((NeedKind::Look, cause.to_string()), detail, said, None)
            }
            _ => continue,
        };
        let spec = board.ticket_spec(index);
        groups.entry(key).or_default().push(Item {
            ticket: spec.id.clone(),
            title: spec.title.clone(),
            detail,
            said,
            call,
            failure_seq: ticket.failure_seq,
            since: ticket.since,
            holds_up: waits
                .get_or_insert_with(|| Waiters::new(board))
                .count([index]),
            can_be_checked: ticket.can_be_judged_again(),
            context_blocked: ticket.context_blocked(),
            review: ticket.pending_review.as_ref().map(|p| p.review),
        });
    }
    let mut needs: Vec<Need> = groups
        .into_iter()
        .map(|((kind, title), items)| {
            let holds_up = if items.len() == 1 {
                items[0].holds_up
            } else {
                let roots = items.iter().filter_map(|item| board.position(&item.ticket));
                waits.as_mut().expect("a group has items").count(roots)
            };
            Need {
                kind,
                title,
                items,
                holds_up,
            }
        })
        .collect();
    // Two approvals can hold up the very same release.
    needs.sort_by_key(|need| std::cmp::Reverse(need.holds_up));

    let single = |kind, title: String| Need {
        kind,
        title,
        holds_up: 0,
        items: Vec::new(),
    };
    if let Some(request) = request {
        match &request.stage {
            RequestStage::Ready => needs.push(Need {
                kind: NeedKind::Suggestion,
                holds_up: 0,
                title: describe_edit(request),
                items: suggested(board),
            }),
            RequestStage::Failed => {
                let why = request.why.as_deref().unwrap_or("no reason given");
                needs.push(single(NeedKind::NoPlan, format!("No plan: {why}")));
            }
            RequestStage::Waiting if !running => {
                let title = "Nobody has looked at your request yet";
                needs.push(single(NeedKind::NoPlan, title.to_string()));
            }
            RequestStage::Waiting | RequestStage::Busy | RequestStage::Adopted => {}
        }
    }
    if let (Mode::Paused, Some(reason)) = (board.mode, &board.mode_reason) {
        needs.push(single(NeedKind::Paused, reason.clone()));
    }
    let blocked = is_quiet(counts)
        .then(|| plan(board, usize::MAX))
        .filter(|next| next.starts.is_empty());
    let quota_blocked = blocked.as_ref().is_some_and(|next| next.quota_blocked > 0);
    if board.mode == Mode::Running && quota_blocked {
        needs.push(single(
            NeedKind::Quotas,
            "Provider limits reached. Adjust the allocation.".into(),
        ));
    }
    let out_of_money = blocked.as_ref().is_some_and(|next| next.unaffordable > 0);
    if board.mode == Mode::Running && out_of_money {
        let title = format!(
            "${:.2} of ${:.2} is left. That is too little for the next ticket",
            board.money_left().max(0.0),
            board.budget_usd.unwrap_or(0.0)
        );
        needs.push(single(NeedKind::Budget, title));
    }
    let only_held = counts.held > 0 && counts.blocked == 0 && blocked.is_some() && !quota_blocked;
    if board.mode == Mode::Running && only_held && !out_of_money && !is_planning(board) {
        let title = match counts.held {
            1 => "Nothing is left to do but a ticket on hold".to_string(),
            held => format!("Nothing is left to do but {held} tickets on hold"),
        };
        needs.push(single(NeedKind::Held, title));
    }
    if board.is_done() && board.accepted.is_none() {
        let title = "All tickets are integrated. The result is not in your project yet.";
        needs.push(Need {
            kind: NeedKind::Accept,
            holds_up: 0,
            title: title.to_string(),
            items: to_look_at(board),
        });
    }
    needs
}

fn weak_checks(board: &Board) -> bool {
    use super::checks::quality::gap;

    gap(&board.spec.integration_checks).is_some()
        || board.tickets.iter().enumerate().any(|(index, ticket)| {
            ticket.is_integrated() && gap(&board.ticket_spec(index).checks).is_some()
        })
}

/// What the user has to judge themselves before they take the result.
fn to_look_at(board: &Board) -> Vec<Item> {
    let tickets = board.tickets.iter().enumerate();
    tickets
        .filter(|(index, ticket)| {
            ticket.is_integrated() && !board.ticket_spec(*index).look_at.is_empty()
        })
        .map(|(index, ticket)| {
            let spec = board.ticket_spec(index);
            Item {
                ticket: spec.id.clone(),
                title: spec.title.clone(),
                detail: spec.look_at.join("\n"),
                said: None,
                call: None,
                failure_seq: None,
                since: ticket.since,
                holds_up: 0,
                can_be_checked: false,
                context_blocked: false,
                review: None,
            }
        })
        .collect()
}

/// "Add 6 tickets, remove 1".
fn describe_edit(request: &RequestView) -> String {
    let parts = [
        ("add", request.add.len()),
        ("change", request.change.len()),
        ("remove", request.remove.len()),
    ];
    let mut words = Vec::new();
    for (verb, count) in parts.into_iter().filter(|(_, count)| *count > 0) {
        let noun = match (words.is_empty(), count) {
            (false, _) => "",
            (true, 1) => " ticket",
            (true, _) => " tickets",
        };
        words.push(format!("{verb} {count}{noun}"));
    }
    let mut text = words.join(", ");
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// What a suggestion would do, ticket by ticket.
fn suggested(board: &Board) -> Vec<Item> {
    let Some(Planning::Ready { edit, .. }) = board.request.as_ref().map(|request| &request.state)
    else {
        return Vec::new();
    };
    let at = board.updated_at;
    let item = |id: &str, title: &str, what: &str| Item {
        ticket: id.to_string(),
        title: title.to_string(),
        detail: what.to_string(),
        said: None,
        call: None,
        failure_seq: None,
        since: at,
        holds_up: 0,
        can_be_checked: false,
        context_blocked: false,
        review: None,
    };
    let Edit {
        add,
        change,
        remove,
        ..
    } = edit;
    let title = |id: &String| {
        let index = board.position(id);
        index.map_or("", |index| board.ticket_spec(index).title.as_str())
    };
    let added = add.iter().map(|new| item(&new.id, &new.title, "new"));
    let changed = change
        .iter()
        .map(|new| item(&new.id, &new.title, "changed"));
    let removed = remove.iter().map(|id| item(id, title(id), "removed"));
    added.chain(changed).chain(removed).collect()
}

fn ready(board: &Board) -> impl Iterator<Item = usize> + '_ {
    (0..board.tickets.len()).filter(|&index| board.tickets[index].ready_for_agent())
}

/// Why it is not faster, in one sentence. More agents only help if the answer
/// is "all agents are busy".
fn bottleneck(board: &Board, counts: &Counts, now: u64) -> Option<String> {
    let active = matches!(board.mode, Mode::Draft | Mode::Running | Mode::Draining);
    if !active || board.is_done() {
        return None;
    }
    let workers = agents(board);
    let next = plan(board, workers);
    if next.quota_blocked > 0 && next.starts.is_empty() {
        return Some("Provider limits reached. Adjust the allocation.".into());
    }
    if board.mode == Mode::Draft {
        return (next.unaffordable > 0).then(|| {
            format!(
                "The budget is enough for only {} of {workers} agents at the same time: each \
                 begins with at least a quarter of what its ticket may cost",
                next.starts.len()
            )
        });
    }
    // A service cooling down need not be the one the next ticket needs.
    if let Some((name, until, reason)) = super::scheduler::next_retry(board, now) {
        let minutes = (until - now).div_ceil(60_000);
        return Some(match board.spec.executors().len() {
            1 => format!("Nobody can work for {minutes} min: {reason}"),
            _ => format!("{name} cannot work for {minutes} min: {reason}"),
        });
    }
    let checkers = board.spec.limits.checkers;
    let ready = ready(board).count();
    let room = room(board, workers);
    let next = plan(board, room.agents);
    let to_check = counts.claimed.saturating_sub(counts.early);
    Some(if to_check > 2 * checkers {
        format!("Checks are slower than the agents: {to_check} wait for {checkers} slots")
    } else if counts.verified > 3 {
        format!(
            "{} tickets wait to be integrated, one at a time",
            counts.verified
        )
    } else if let Some(why) = room
        .brake
        .filter(|_| counts.working >= room.agents && ready > 0)
    {
        held_back(why, room.agents, workers)
    } else if counts.working >= workers && ready > 0 {
        let busy = match counts.working {
            1 => "The agent is busy".to_string(),
            many => format!("All {many} agents are busy"),
        };
        match ready {
            1 => format!("{busy}; 1 more ticket is ready"),
            many => format!("{busy}; {many} more tickets are ready"),
        }
    } else if next.unaffordable > 0 {
        "More tickets are ready, but the rest of the budget is set aside for the ones being \
         worked on"
            .to_string()
    } else if next.clashing > 0 {
        "The next tickets change files that others are still working on".to_string()
    } else if !next.starts.is_empty() {
        // Dispatch can already proceed, including via another approved agent.
        return None;
    } else if counts.waiting + counts.early > 0 && counts.blocked > 0 && counts.working == 0 {
        "The rest waits for tickets that need you".to_string()
    } else if counts.waiting + counts.early > 0 && counts.held > 0 && is_quiet(counts) {
        "The rest waits for tickets on hold".to_string()
    } else if counts.waiting > 0 {
        "The next tickets wait for the ones being worked on".to_string()
    } else {
        return None;
    })
}

fn held_back(why: Brake, now: usize, most: usize) -> String {
    let some = match now {
        1 => format!("1 of {most} agents works"),
        _ => format!("{now} of {most} agents work"),
    };
    match why {
        Brake::Starting => format!("{some} to begin with. More follow when the results hold up"),
        Brake::Failures => {
            format!("{some}, because at least half of the latest results were not good enough")
        }
        Brake::Service => format!("{some}, because their service asked to slow down"),
        Brake::Queue => format!("{some}, because finished work waits to be integrated"),
        Brake::You => format!("{some}, because many tickets wait for you"),
    }
}

pub fn ticket(board: &Board, store: &Store, name: &str) -> Option<TicketView> {
    let index = board.position(name)?;
    let ticket = &board.tickets[index];
    let spec = board.ticket_spec(index);
    let unfinished = ticket.attempt > 0 && ticket.is_unfinished();
    Some(TicketView {
        id: spec.id.clone(),
        title: spec.title.clone(),
        state: state(ticket),
        dispatch: None,
        held: ticket.held,
        since: ticket.since,
        depends_on: spec.depends_on.clone(),
        follow_up_of: ticket.follow_up_of.map(|i| board.ticket_spec(i).id.clone()),
        relies_on: spec.relies_on.clone(),
        promised: ticket.promised,
        promise: spec.promise.clone(),
        scope: board.scope(index).describe(),
        attempt: ticket.attempt,
        failures: ticket.failures,
        tries: board.spec.limits.tries,
        spent_usd: ticket.spent_usd(),
        budget_usd: board.ticket_ceiling(index),
        summary: ticket.summary.clone(),
        evidence: ticket.evidence.clone(),
        reviewer: board.spec.reviewer_for(spec),
        supervise: board.spec.supervise,
        approval: ticket.approval.clone(),
        pending_review: ticket.pending_review.clone(),
        author_model: ticket.author_model.clone(),
        review_model: ticket.review_model.clone(),
        context_blocked: ticket.context_blocked(),
        last_failure: ticket.last_failure.as_ref().map(|failure| LastFailure {
            cause: failure.cause,
            text: failure.cause.describe(),
            detail: failure.detail.clone(),
        }),
        notes: ticket.words().cloned().collect(),
        guidance_ids: deliveries::guidance_ids(board, ticket),
        session: ticket.session.clone(),
        directory: unfinished.then(|| {
            let tree = store.tree(&spec.id, ticket.attempt);
            tree.to_string_lossy().into_owned()
        }),
    })
}

pub fn state(ticket: &Ticket) -> &'static str {
    match ticket.phase {
        Phase::Integrated { .. } => "integrated",
        Phase::Dropped => "removed",
        _ if ticket.held => "on hold",
        Phase::Queued(_) => "waiting",
        Phase::Working => "working",
        Phase::Review { running: true, .. } => "under peer review",
        Phase::Review { running: false, .. } => "waiting for peer review",
        Phase::Claimed => "says it is done",
        Phase::Verified { .. } => "passed alone",
        Phase::Asking(_) => "waits for your answer",
        Phase::Parked(_) => "needs a look",
    }
}

/// One line per failed or passed check.
pub fn describe_check(check: &CheckResult) -> String {
    if check.known {
        return format!("{}: passed on the same files before", check.name);
    }
    let result = if check.passed { "passed" } else { "FAILED" };
    format!("{}: {result} ({} s)", check.name, check.seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, claimed, end, integrate, put, start};
    use crate::goals::journal::{Ask, Event, Failure, Next, PlanOutcome, TurnOutcome};
    use crate::goals::scheduler::{turns_to_start, why_stuck, Stuck};
    use crate::goals::spec::TicketSpec;

    fn set_mode(board: &mut Board, mode: Mode) {
        let event = Event::Mode {
            mode,
            reason: None,
            command: None,
        };
        put(board, event).unwrap();
    }

    /// One ticket in almost every state.
    fn busy() -> Board {
        let rows: Vec<(String, String)> =
            (0..7).map(|n| (format!("t{n}"), format!("d{n}"))).collect();
        let rows: Vec<(&str, &[&str], &str)> = rows
            .iter()
            .map(|(id, write)| (id.as_str(), &[][..], write.as_str()))
            .collect();
        let mut board = board(&rows);
        set_mode(&mut board, Mode::Running);
        integrate(&mut board, "t0").unwrap();
        for (ticket, action) in [("t1", "rm -rf a"), ("t2", "rm -rf b")] {
            let step = start(&mut board, ticket);
            let ask = Ask {
                call: format!("call-{ticket}"),
                tool: "Bash".into(),
                action: action.into(),
                cause: "destructive operation".into(),
            };
            end(&mut board, &step, TurnOutcome::Asked { ask }).unwrap();
        }
        let step = start(&mut board, "t3");
        let failure = Failure {
            cause: Cause::TimedOut,
            detail: "too slow".into(),
            next: Next::Fresh { hint: None },
            gave_up: true,
        };
        end(&mut board, &step, TurnOutcome::Failed { failure }).unwrap();
        let step = start(&mut board, "t4");
        end(&mut board, &step, claimed()).unwrap();
        start(&mut board, "t5");
        board
    }

    #[test]
    fn counts_every_ticket_once_and_merges_requests_with_one_cause() {
        let view = goal(&busy(), true, 0);
        let counts = view.counts;
        assert_eq!(
            (counts.integrated, counts.claimed, counts.working),
            (1, 1, 1)
        );
        assert_eq!((counts.waiting, counts.blocked, counts.verified), (1, 3, 0));
        let sum = counts.integrated + counts.verified + counts.claimed;
        assert_eq!(
            sum + counts.working + counts.waiting + counts.blocked + counts.held,
            counts.total
        );

        assert_eq!(view.needs.len(), 2, "{:?}", view.needs);
        let approve = &view.needs[0];
        assert_eq!(approve.kind, NeedKind::Approve);
        assert_eq!(approve.items.len(), 2);
        assert_eq!(approve.items[1].detail, "rm -rf b");
        assert_eq!(approve.items[1].call.as_deref(), Some("call-t2"));
        assert_eq!(view.needs[1].title, "ran out of time");
    }

    fn ask(board: &mut Board, id: &str, cause: &str) {
        let step = start(board, id);
        let ask = Ask {
            call: format!("call-{id}"),
            tool: "Bash".into(),
            action: format!("publish {id}"),
            cause: cause.into(),
        };
        end(board, &step, TurnOutcome::Asked { ask }).unwrap();
    }

    #[test]
    fn shared_waiters_count_once_when_ranking_decisions() {
        let mut b = board(&[
            ("web", &[], "w"),
            ("api", &[], "a"),
            ("preview", &["web", "api"], "p"),
            ("deploy", &["preview"], "d"),
            ("schema", &[], "s"),
            ("docs", &["schema"], "q"),
            ("ios", &["schema"], "i"),
            ("android", &["schema"], "g"),
        ]);
        set_mode(&mut b, Mode::Running);
        ask(&mut b, "web", "publish");
        ask(&mut b, "api", "publish");
        ask(&mut b, "schema", "update");
        let needs = goal(&b, true, 0).needs;
        assert_eq!(needs[0].title, "update", "3 distinct tickets before 2");
        assert_eq!((needs[0].holds_up, needs[1].holds_up), (3, 2));
        assert_eq!(needs[1].items.len(), 2);
        assert!(needs[1].items.iter().all(|item| item.holds_up == 2));
    }

    #[test]
    fn impact_stops_at_holds_and_counts_promises_only_when_checks_wait() {
        let mut b = board(&[
            ("schema", &[], "s"),
            ("web", &[], "w"),
            ("preview", &["web"], "p"),
            ("ios", &["schema"], "i"),
            ("store", &["ios"], "u"),
        ]);
        let mut change = b.spec.tickets.clone();
        change[0].promise = Some("load()".into());
        change[1].relies_on = vec!["schema".into()];
        put(
            &mut b,
            Event::Edited {
                command: "c".into(),
                edit: Box::new(Edit {
                    change,
                    ..Edit::default()
                }),
            },
        )
        .unwrap();
        set_mode(&mut b, Mode::Running);
        ask(&mut b, "schema", "update");
        let count = |board: &Board| goal(board, true, 0).needs[0].items[0].holds_up;
        let source = |b: &Board| {
            wait_report(b, true, 0, Some("schema"))
                .unwrap()
                .sources
                .remove(0)
                .source
        };
        assert_eq!(source(&b).waiting, 2);
        assert_eq!(count(&b), 2, "web can start");
        let step = start(&mut b, "web");
        assert_eq!(count(&b), 2, "web is working");
        end(&mut b, &step, claimed()).unwrap();
        assert_eq!(source(&b).waiting, 4);
        assert_eq!(count(&b), 4, "web needs the schema to run checks");
        let trace = dispatch(&b, 2, 0).unwrap().trace.unwrap();
        assert_eq!(trace.roots, [2]);
        assert_eq!(
            trace.steps[1].reason,
            Some(super::super::scheduler::Reason::CheckDependency)
        );
        assert_eq!(trace.steps[2].ticket, "schema");
        put(
            &mut b,
            Event::Held {
                command: "pause-ios".into(),
                tickets: vec!["ios".into()],
                on: true,
            },
        )
        .unwrap();
        assert_eq!(source(&b).waiting, 2);
        let report = wait_report(&b, true, 0, None).unwrap();
        assert_eq!(report.source_count, 2);
        assert_eq!(report.counts.waiting, 3);
        assert_eq!(count(&b), 2, "ios has an independent hold");
        let trace = dispatch(&b, 4, 0).unwrap().trace.unwrap();
        assert_eq!(trace.roots, [1]);
        assert_eq!(trace.steps[1].ticket, "ios");
        assert_eq!(trace.steps[1].state, "on hold");
        assert_eq!(
            trace.steps.len(),
            2,
            "held tickets have their own release decision"
        );
    }

    #[test]
    fn names_the_state_in_one_word() {
        let mut goals = board(&[("a", &[], "a"), ("b", &["a"], "b")]);
        let state = |board: &Board, running| goal(board, running, 0).state;
        assert_eq!(state(&goals, false), State::Draft);
        for (mode, at_work, at_rest) in [
            (Mode::Running, State::Running, State::Interrupted),
            (Mode::Paused, State::Stopping, State::Paused),
            (Mode::Stopped, State::Stopping, State::Stopped),
        ] {
            set_mode(&mut goals, mode);
            assert_eq!(
                (state(&goals, true), state(&goals, false)),
                (at_work, at_rest)
            );
        }

        // Nothing can go on without the user, so nobody has to resume it.
        set_mode(&mut goals, Mode::Running);
        goals.budget_usd = Some(0.4);
        let view = goal(&goals, false, 0);
        assert_eq!(view.state, State::NeedsYou);
        assert_eq!(view.needs[0].kind, NeedKind::Budget);

        goals.budget_usd = None;
        integrate(&mut goals, "a").unwrap();
        integrate(&mut goals, "b").unwrap();
        assert_eq!(state(&goals, false), State::Finished);
    }

    #[test]
    fn what_is_on_hold_does_not_ask_for_attention_until_nothing_else_is_left() {
        let mut goals = busy();
        let hold = |tickets: &[&str], on| Event::Held {
            command: "x".into(),
            tickets: tickets.iter().map(|name| name.to_string()).collect(),
            on,
        };
        put(&mut goals, hold(&["t1", "t2", "t6"], true)).unwrap();
        let view = goal(&goals, true, 0);
        assert_eq!((view.counts.held, view.counts.waiting), (3, 0));
        assert_eq!(view.needs.len(), 1, "only the one that is out of tries");

        let mut goals = board(&[("a", &[], "a"), ("b", &["a"], "b")]);
        set_mode(&mut goals, Mode::Running);
        put(&mut goals, hold(&["a"], true)).unwrap();
        let view = goal(&goals, false, 0);
        assert_eq!(view.state, State::NeedsYou);
        assert_eq!(view.needs[0].kind, NeedKind::Held);
        assert_eq!(
            view.bottleneck.as_deref(),
            Some("The rest waits for tickets on hold")
        );
        put(&mut goals, hold(&["a"], false)).unwrap();
        assert_eq!(goal(&goals, false, 0).state, State::Interrupted);
    }

    #[test]
    fn cooldown_names_only_a_service_that_can_release_ready_work() {
        let mut goals = board(&[("a", &[], "a"), ("b", &["a"], "b")]);
        goals.spec.tickets[1].executor = Some("codex".into());
        set_mode(&mut goals, Mode::Running);
        for (name, until) in [("codex", 20_000), ("fake", 100_000)] {
            put(
                &mut goals,
                Event::UsageLimit {
                    executor: Some(name.into()),
                    until,
                    reason: format!("{name} limit"),
                },
            )
            .unwrap();
        }
        let view = goal(&goals, true, 10_000);
        assert_eq!(
            view.bottleneck.as_deref(),
            Some("fake cannot work for 2 min: fake limit")
        );
        assert_eq!(why_stuck(&goals, 10_000), Stuck::UsageLimit(100_000));
        assert!(turns_to_start(&goals, view.room.agents, 99_999).is_empty());
        assert_eq!(
            turns_to_start(&goals, view.room.agents, 100_000)[0].ticket,
            0
        );
        assert_eq!(goal(&goals, true, 100_000).bottleneck, None);

        goals.tickets[0].held = true;
        let held = goal(&goals, false, 10_000);
        assert_eq!(
            held.bottleneck.as_deref(),
            Some("The rest waits for tickets on hold")
        );
        assert_eq!(held.needs[0].kind, NeedKind::Held);
    }

    #[test]
    fn cooldown_does_not_explain_a_ticket_that_can_run_on_another_provider() {
        let mut goals = board(&[("a", &[], "a")]);
        goals.spec.executor = "claude".into();
        goals.spec.team = vec!["codex".into()];
        goals.spec.limits.quotas = serde_json::from_value(serde_json::json!({
            "claude": {"usd": 3, "workers": 1}, "codex": {"usd": 1, "workers": 1}
        }))
        .unwrap();
        goals.budget_usd = Some(4.0);
        goals.spec.limits.budget_usd = goals.budget_usd;
        goals.spec.validate().unwrap();
        goals.automatic.insert("a".into());
        set_mode(&mut goals, Mode::Running);
        put(
            &mut goals,
            Event::UsageLimit {
                executor: Some("claude".into()),
                until: 120_000,
                reason: "usage limit".into(),
            },
        )
        .unwrap();
        let view = goal(&goals, true, 10_000);
        assert_eq!(
            turns_to_start(&goals, view.room.agents, 10_000)[0].route,
            Some(1)
        );
        assert_eq!(view.bottleneck, None);
        assert!(view.needs.is_empty());
        goals.automatic.clear();
        let pinned = goal(&goals, true, 10_000);
        assert!(turns_to_start(&goals, pinned.room.agents, 10_000).is_empty());
        assert_eq!(
            pinned.bottleneck.as_deref(),
            Some("claude cannot work for 2 min: usage limit")
        );
    }

    #[test]
    fn a_suggestion_waits_for_the_user_and_can_become_outdated() {
        let mut goals = board(&[("a", &[], "a"), ("b", &[], "b")]);
        set_mode(&mut goals, Mode::Running);
        let plan = |goals: &mut Board, outcome| {
            let requested = Event::Requested {
                command: "x".into(),
                text: "more".into(),
                about: vec![],
            };
            let started = Event::PlanStarted {
                session: "s".into(),
                deadline: 9,
                reserved_usd: 1.0,
            };
            put(goals, requested).unwrap();
            put(goals, started).unwrap();
            let view = goal(goals, true, 0).request.unwrap();
            assert_eq!(
                (view.stage, view.deadline),
                (RequestStage::Busy, Some(9)),
                "while an agent writes tickets"
            );
            let ended = Event::PlanEnded {
                outcome,
                session_usd: 0.5,
                estimated: false,
            };
            put(goals, ended).unwrap();
        };
        let why = "it took too long".to_string();
        plan(&mut goals, PlanOutcome::Failed { why });
        let view = goal(&goals, true, 0);
        assert_eq!(view.needs[0].kind, NeedKind::NoPlan);
        assert!(view.needs[0].title.contains("took too long"));
        assert_eq!(view.spent_usd, 0.5);

        let new = |id: &str| TicketSpec {
            id: id.into(),
            ..goals.ticket_spec(0).clone()
        };
        let edit = Edit {
            add: vec![new("c"), new("d")],
            remove: vec!["b".into()],
            ..Edit::default()
        };
        let note = "I left out the tests".to_string();
        plan(&mut goals, PlanOutcome::Ready { edit, note });
        let view = goal(&goals, true, 0);
        assert_eq!(view.needs[0].kind, NeedKind::Suggestion);
        assert_eq!(view.needs[0].title, "Add 2 tickets, remove 1");
        assert_eq!(view.needs[0].items.len(), 3);
        assert_eq!(view.counts.total, 2, "nothing has changed yet");
        let request = view.request.unwrap();
        assert_eq!((request.most_usd, request.why), (4.0, None));

        integrate(&mut goals, "b").unwrap();
        let request = goal(&goals, true, 0).request.unwrap();
        assert!(request.why.unwrap().contains("integrated already"));
    }

    #[test]
    fn says_before_the_start_that_the_budget_allows_fewer_agents() {
        let mut goals = board(&[("a", &[], "a"), ("b", &[], "b"), ("c", &[], "c")]);
        assert_eq!(goal(&goals, false, 0).bottleneck, None);
        // Each ticket may cost 2.00 (the default), and begins with 0.50 or more.
        goals.budget_usd = Some(1.4);
        let words = goal(&goals, false, 0).bottleneck.unwrap();
        assert!(words.contains("only 2 of 4 agents"), "{words}");

        // What a planner has set aside is theirs again before they begin.
        goals.budget_usd = Some(6.0);
        let requested = Event::Requested {
            command: "x".into(),
            text: "more".into(),
            about: vec![],
        };
        let started = Event::PlanStarted {
            session: "s".into(),
            deadline: 9,
            reserved_usd: 5.0,
        };
        put(&mut goals, requested).unwrap();
        put(&mut goals, started).unwrap();
        assert_eq!(goal(&goals, true, 0).bottleneck, None);
        set_mode(&mut goals, Mode::Running);
        let words = goal(&goals, true, 0).bottleneck.unwrap();
        assert!(words.contains("set aside"), "{words}");
    }

    #[test]
    fn says_what_nobody_has_read_and_how_far_the_plan_has_grown() {
        let mut goals = board(&[("a", &[], "a"), ("b", &[], "b")]);
        let new = |id: &str| TicketSpec {
            id: id.into(),
            ..goals.ticket_spec(0).clone()
        };
        let add = |ticket: TicketSpec| Event::Edited {
            command: "x".into(),
            edit: Box::new(Edit {
                add: vec![ticket],
                ..Edit::default()
            }),
        };
        let (early, late) = (add(new("c")), add(new("d")));
        put(&mut goals, early).unwrap();
        set_mode(&mut goals, Mode::Running);
        put(&mut goals, late).unwrap();
        start(&mut goals, "a");
        let said = Event::Said {
            command: "y".into(),
            tickets: vec![],
            text: "use tabs".into(),
        };
        put(&mut goals, said).unwrap();
        let view = goal(&goals, true, 0);
        assert_eq!((view.counts.total, view.counts.late), (4, 1));
        assert_eq!(view.guidance[0].unread, 1);
    }

    #[test]
    fn reminds_of_what_no_check_can_judge() {
        let mut goals = board(&[("a", &[], "a"), ("b", &["a"], "b")]);
        let mut spec = goals.ticket_spec(1).clone();
        spec.look_at = vec!["Is it easy to read?".into(), "Do the colors fit?".into()];
        let edit = Box::new(Edit {
            change: vec![spec],
            ..Edit::default()
        });
        let command = "x".into();
        put(&mut goals, Event::Edited { command, edit }).unwrap();
        integrate(&mut goals, "a").unwrap();
        integrate(&mut goals, "b").unwrap();
        let needs = goal(&goals, false, 0).needs;
        assert_eq!((needs[0].kind, needs[0].items.len()), (NeedKind::Accept, 1));
        assert_eq!(needs[0].items[0].ticket, "b");
        assert!(needs[0].items[0].detail.ends_with("\nDo the colors fit?"));
    }

    #[test]
    fn asks_to_accept_only_when_everything_is_integrated() {
        let mut board = board(&[("a", &[], "a"), ("b", &["a"], "b")]);
        integrate(&mut board, "a").unwrap();
        let wants_accept = |board: &Board| {
            let view = goal(board, false, 0);
            view.needs.iter().any(|need| need.kind == NeedKind::Accept)
        };
        assert!(!wants_accept(&board));
        integrate(&mut board, "b").unwrap();
        assert!(wants_accept(&board));
        let accepted = Event::Accepted {
            before: "x".into(),
            after: "y".into(),
            files: 2,
        };
        put(&mut board, accepted).unwrap();
        assert!(!wants_accept(&board));
    }
}
