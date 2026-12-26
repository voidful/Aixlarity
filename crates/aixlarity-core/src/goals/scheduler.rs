//! What runs next, and what happens after a failure.
//!
//! Plain functions of the board. No model decides here: Cursor and others
//! report that agents coordinating themselves mostly wait for each other
//! (docs/research/large-scale-agents.md, section 4).

use std::cmp::Reverse;

use super::board::{Board, Phase, Stage};
use super::journal::{Cause, Failure, Mode, Next};
use super::launch::most_workers;
use super::scope::Holders;

mod explain;
#[cfg(test)]
mod explain_tests;
pub(crate) use explain::waiting_on;
use explain::Report;
pub use explain::{explain, Dispatch, Reason};

/// A turn may begin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub ticket: usize,
    /// Index in the approved team. Only a new, unpinned ticket may move.
    pub route: Option<usize>,
    /// The most this turn may cost: all that its ticket still may, or a share of
    /// what the goal has left. See [`Purse`].
    pub cap_usd: f64,
}

/// Why nothing can move without help or time.
#[derive(Clone, Debug, PartialEq)]
pub enum Stuck {
    /// Requests or parked tickets are waiting for the user.
    NeedsYou,
    /// Too little is left of the goal's budget for one more turn.
    Budget,
    /// The agent's service asked us to wait until this time.
    UsageLimit(u64),
}

/// What the free slots are used for, and what keeps them empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub starts: Vec<Start>,
    /// Ready, but others are changing the same files.
    pub clashing: usize,
    /// Ready, but the rest of the goal's budget is spent or set aside for others.
    pub unaffordable: usize,
    pub quota_blocked: usize,
}

/// What is left of the goal's budget, for turns that begin together.
///
/// Each gets all that its ticket may still cost, if the goal has that much. If not,
/// they share. Setting aside the full amount would leave most agents idle for
/// money that is hardly ever spent: a ticket that may cost 2 dollars often costs
/// ten cents. Whoever needs more than its share goes on where it stopped, as soon
/// as others have returned what they did not use.
pub struct Purse {
    left: f64,
    typical_usd: Option<f64>,
    /// The sums of what the turns need at least, and may use at most.
    least: f64,
    most: f64,
}

impl Purse {
    pub fn new(left: f64, typical_usd: Option<f64>) -> Self {
        Self {
            left,
            typical_usd,
            least: 0.0,
            most: 0.0,
        }
    }

    /// Whether there is enough for one more turn, of a ticket that may still cost
    /// `most`.
    pub fn has_room(&self, most: f64) -> bool {
        most > 0.0 && self.least + self.least_for(most) <= self.left + 1e-9
    }

    pub fn add(&mut self, most: f64) {
        self.least += self.least_for(most);
        self.most += most;
    }

    /// How much of `most` a turn gets, once all of them are added.
    pub fn share(&self, most: f64) -> f64 {
        let least = self.least_for(most);
        let part = match self.most - self.least {
            wanted if wanted > 0.0 => ((self.left - self.least) / wanted).clamp(0.0, 1.0),
            _ => 1.0,
        };
        least + (most - least) * part
    }

    /// Being cut off costs time, so a share should be enough for most tickets.
    fn least_for(&self, most: f64) -> f64 {
        let enough = match self.typical_usd {
            Some(usd) => (usd * 2.0).max(most * SLIVER),
            // Nobody knows yet what a ticket costs here.
            None => most * 0.25,
        };
        enough.min(most)
    }
}

/// With a smaller part of its budget than this, a turn would be cut off before it
/// gets anywhere.
const SLIVER: f64 = 0.05;

/// Pick turns for the free slots. Refills one slot at a time as agents finish,
/// instead of waiting for a whole batch.
pub fn turns_to_start(board: &Board, workers: usize, now: u64) -> Vec<Start> {
    if !matches!(board.mode, Mode::Running | Mode::Draining) {
        return Vec::new();
    }
    preview(board, workers, now)
}

pub fn preview(board: &Board, workers: usize, now: u64) -> Vec<Start> {
    plan_with(
        board,
        workers,
        now,
        |name| !rests(board, name, now),
        &mut Report::default(),
    )
    .starts
}

/// The same without looking at whether the goal is running, for those who want
/// to know what would happen.
pub fn plan(board: &Board, workers: usize) -> Plan {
    plan_with(
        board,
        workers,
        board.updated_at,
        |_| true,
        &mut Report::default(),
    )
}

/// Whether the service of these agents has asked us to wait.
pub fn rests(board: &Board, executor: &str, now: u64) -> bool {
    let until = board.resting.get(executor).map(|(until, _)| *until);
    until.is_some_and(|until| now < until)
}

/// How many more of each kind may begin.
struct Seats<'a>(Vec<(&'a str, usize)>);

impl<'a> Seats<'a> {
    fn of(board: &'a Board) -> Self {
        let mut seats = Self(Vec::new());
        for index in 0..board.tickets.len() {
            if board.tickets[index].phase.stage() == Stage::Working {
                seats.take(board.next_executor(index));
            }
        }
        seats
    }

    fn left(&mut self, name: &'a str) -> &mut usize {
        let known = self.0.iter().position(|(other, _)| *other == name);
        let at = known.unwrap_or_else(|| {
            self.0.push((name, most_workers(name)));
            self.0.len() - 1
        });
        &mut self.0[at].1
    }

    fn take(&mut self, name: &'a str) {
        let left = self.left(name);
        *left = left.saturating_sub(1);
    }
}

fn plan_with(
    board: &Board,
    workers: usize,
    now: u64,
    may_begin: impl Fn(&str) -> bool,
    report: &mut Report,
) -> Plan {
    let working = count(board, |phase| phase.stage() == Stage::Working);
    let mut free = workers.saturating_sub(working);
    let mut plan = Plan::default();
    let planning = !board.spec.limits.quotas.is_empty() && board.planning_busy();
    report.waiting(board, free > 0 && planning);
    if free == 0 || planning {
        return plan;
    }

    let mut candidates: Vec<usize> = (0..board.tickets.len())
        .filter(|&index| {
            let ticket = &board.tickets[index];
            ticket.ready_for_agent()
                // Draining finishes what was started and begins nothing new.
                && (board.mode != Mode::Draining || ticket.attempt > 0)
        })
        .collect();
    candidates.sort_by_key(|&index| priority(board, index));

    let mut occupied = Holders::default();
    for (index, ticket) in board.tickets.iter().enumerate() {
        if ticket.holds_files() && !board.is_in_its_own_way(index) {
            occupied.add(board.scope(index), index);
        }
    }
    let mut seats = Seats::of(board);
    let typical = board.typical_usd();
    let mut purse = Purse::new(board.money_left(), typical);
    let allocations = board.allocations(now);
    let mut purses: Vec<_> = allocations
        .iter()
        .map(|a| Purse::new(a.remaining_usd, typical))
        .collect();
    let mut assigned = vec![0; allocations.len()];
    let mut providers = Vec::new();
    for index in candidates {
        if free == 0 {
            break;
        }
        let ticket = &board.tickets[index];
        let executor = board.next_executor(index);
        let most = board.ticket_money_left(index);
        // A timer cannot restore the goal's budget. Explain that shortfall
        // without counting an unavailable route as a failed allocation.
        let mut cooldown = |name: &str, until| {
            if purse.has_room(most) {
                report.record(index, Reason::Cooldown, Some(name), until, None);
            } else {
                report.record(index, Reason::Budget, None, None, None);
            }
        };
        let mut provider = None;
        if allocations.is_empty() {
            if !may_begin(executor) {
                let until = board.resting.get(executor).map(|p| p.0);
                cooldown(executor, until);
                continue;
            }
            if *seats.left(executor) == 0 {
                report.record(index, Reason::ProviderCapacity, Some(executor), None, None);
                continue;
            }
        } else {
            let flexible = board.flexible(index);
            let mut best = -1.0;
            let mut cooling = None;
            let mut full = None;
            let mut depleted = None;
            let mut blocked = false;
            for (i, a) in allocations.iter().enumerate() {
                let eligible = if flexible {
                    i <= board.spec.team.len()
                } else {
                    a.executor == executor
                };
                if !eligible {
                    continue;
                }
                let available = may_begin(&a.executor);
                // Even a pinned executor needs a seat and enough quota when
                // its cooldown ends. Only available routes count in the plan.
                if a.active + assigned[i] >= a.capacity {
                    full.get_or_insert(a.executor.as_str());
                    continue;
                }
                if !purses[i].has_room(most) {
                    depleted.get_or_insert(a.executor.as_str());
                    blocked |= available;
                    continue;
                }
                if !available {
                    if let Some(until) = a.resting_until {
                        if cooling.is_none_or(|(first, _)| until < first) {
                            cooling = Some((until, a.executor.as_str()));
                        }
                    }
                    continue;
                }
                let score = a.weight(assigned[i]);
                if score > best || (score == best && a.executor == executor) {
                    provider = Some(i);
                    best = score;
                }
            }
            if provider.is_none() {
                plan.quota_blocked += usize::from(blocked);
                // For an automatic assignment a refusal by one service does
                // not block the ticket until all eligible routes have failed.
                if let Some((until, name)) = cooling {
                    cooldown(name, Some(until));
                } else if full.is_some() {
                    report.record(index, Reason::ProviderCapacity, full, None, None);
                } else {
                    report.record(index, Reason::Quota, depleted, None, None);
                }
                continue;
            }
        }
        if !purse.has_room(most) {
            plan.unaffordable += 1;
            report.record(index, Reason::Budget, None, None, None);
            continue;
        }
        if !board.spec.allow_overlap && !ticket.holds_files() {
            let conflict = board
                .unfinished_overlap(index)
                .or_else(|| occupied.blocking(board.scope(index)));
            if conflict.is_some() {
                plan.clashing += 1;
                report.record(index, Reason::Overlap, None, None, conflict);
                continue;
            }
        }
        occupied.add(board.scope(index), index);
        purse.add(most);
        if let Some(i) = provider {
            purses[i].add(most);
            assigned[i] += 1;
        } else {
            seats.take(executor);
        }
        let selected = provider.map_or(executor, |i| allocations[i].executor.as_str());
        report.record(index, Reason::Ready, Some(selected), None, None);
        providers.push(provider);
        free -= 1;
        plan.starts.push(Start {
            ticket: index,
            route: provider.filter(|&i| allocations[i].executor != executor),
            cap_usd: most,
        });
    }
    for (start, provider) in plan.starts.iter_mut().zip(providers) {
        let most = start.cap_usd;
        start.cap_usd = purse.share(most);
        if let Some(i) = provider {
            start.cap_usd = start.cap_usd.min(purses[i].share(most));
        }
    }
    plan
}

/// The lowest goes first. The user's word counts most. Unfinished work holds files
/// that others wait for. Then comes the ticket with the longest line behind it,
/// then the order of the list.
pub fn priority(board: &Board, index: usize) -> impl Ord {
    (
        Reverse(board.urgency(index)),
        !board.tickets[index].holds_files(),
        Reverse(board.chain(index)),
        index,
    )
}

/// Whose turn it is among tickets in a phase. Checks and merges go first come,
/// first served, unless the user is in a hurry for one.
pub fn next_in_line(board: &Board, wanted: impl Fn(usize, &Phase) -> bool) -> Option<usize> {
    (0..board.tickets.len())
        .filter(|&index| {
            let ticket = &board.tickets[index];
            !ticket.held && wanted(index, &ticket.phase)
        })
        .min_by_key(|&index| {
            let since = board.tickets[index].since;
            (Reverse(board.urgency(index)), since, index)
        })
}

/// The first service whose return would let a ticket start, and why it stopped.
/// A timer for a held ticket or an exhausted budget cannot make progress. Ask
/// the scheduler itself so that flexible authors, pinned reviewers and file
/// conflicts follow the same rules as an actual start.
pub fn next_retry(board: &Board, now: u64) -> Option<(&str, u64, &str)> {
    let mut pending = board
        .resting
        .iter()
        .filter(|(_, (until, _))| now < *until)
        .peekable();
    pending.peek()?;
    let workers = super::throttle::room(board, board.workers).agents;
    // A flexible ticket may already have another available provider.
    if !preview(board, workers, now).is_empty() {
        return None;
    }
    pending
        .filter_map(|(name, (until, reason))| {
            let retry = plan_with(
                board,
                workers,
                *until,
                |executor| executor == name,
                &mut Report::default(),
            );
            (!retry.starts.is_empty()).then_some((name.as_str(), *until, reason.as_str()))
        })
        .min_by_key(|(_, until, _)| *until)
}

/// Call when nothing is running and nothing can start.
pub fn why_stuck(board: &Board, now: u64) -> Stuck {
    if let Some((_, until, _)) = next_retry(board, now) {
        return Stuck::UsageLimit(until);
    }
    // A ready ticket can also be held up by one that waits for an answer and
    // keeps its files meanwhile. More money would not help there.
    let next = plan(board, usize::MAX);
    if next.starts.is_empty() && next.unaffordable + next.quota_blocked > 0 {
        Stuck::Budget
    } else {
        Stuck::NeedsYou
    }
}

/// What a failed try taught us.
#[derive(Clone, Debug)]
pub struct Lesson {
    pub cause: Cause,
    /// For the user and the record.
    pub detail: String,
    /// For the agent that tries next.
    pub message: String,
    /// The same agent should fix it: it knows its own change best. Off when its
    /// session is broken, or when it clashed with someone else's work, where
    /// authors tend to overwrite the other side or give up their own.
    pub same_session: bool,
    /// Where the agent's files start from now, if they were moved.
    pub base: Option<String>,
    /// They still have to be, and this is what they will be.
    pub tree: Option<String>,
    /// Why one more try would only cost money.
    pub pointless: Option<&'static str>,
}

/// Decide between trying again and asking the user. `spent_usd` is the ticket's
/// cost including the turn that just failed.
pub fn after_failure(board: &Board, index: usize, spent_usd: f64, lesson: Lesson) -> Failure {
    let has_tries = board.tickets[index].failures + 1 < board.spec.limits.tries;
    let has_money = may_cost_more(board, index, spent_usd);
    let next = match lesson.same_session {
        true => Next::Continue {
            message: lesson.message,
            base: lesson.base,
            tree: lesson.tree,
        },
        false => Next::Fresh {
            hint: Some(lesson.message).filter(|message| !message.is_empty()),
        },
    };
    let mut detail = lesson.detail;
    if let (true, Some(why)) = (has_tries, lesson.pointless) {
        detail.push_str(&format!("\nNo further try: {why}."));
    } else if has_tries && !has_money {
        detail.push_str("\nNo further try: the ticket's budget is used up.");
    }
    Failure {
        cause: lesson.cause,
        detail,
        next,
        gave_up: !has_tries || !has_money || lesson.pointless.is_some(),
    }
}

/// Whether a ticket that has cost `spent_usd` may go on without asking the user.
pub fn may_cost_more(board: &Board, index: usize, spent_usd: f64) -> bool {
    let budget = board.spec.ticket_budget(board.ticket_spec(index));
    board.ticket_ceiling(index) - spent_usd > budget * SLIVER
}

pub fn count(board: &Board, wanted: impl Fn(&Phase) -> bool) -> usize {
    board
        .tickets
        .iter()
        .filter(|ticket| wanted(&ticket.phase))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, claimed, end, integrate, put, start};
    use crate::goals::journal::{Ask, Event, TurnOutcome};

    fn running(rows: &[(&str, &[&str], &str)]) -> Board {
        let mut board = board(rows);
        set_mode(&mut board, Mode::Running);
        board
    }

    fn set_mode(board: &mut Board, mode: Mode) {
        let event = Event::Mode {
            mode,
            reason: None,
            command: None,
        };
        put(board, event).unwrap();
    }

    fn names(board: &Board, workers: usize) -> Vec<String> {
        turns_to_start(board, workers, u64::MAX)
            .iter()
            .map(|start| board.ticket_spec(start.ticket).id.clone())
            .collect()
    }

    #[test]
    fn starts_the_longest_line_first_and_only_ready_tickets() {
        let mut board = running(&[
            ("short", &[], "s"),
            ("root", &[], "r"),
            ("mid", &["root"], "m"),
            ("leaf", &["mid"], "l"),
        ]);
        assert_eq!(names(&board, 1), ["root"]);
        assert_eq!(names(&board, 9), ["root", "short"]);
        integrate(&mut board, "root").unwrap();
        assert_eq!(names(&board, 9), ["mid", "short"]);
    }

    #[test]
    fn never_lets_two_tickets_change_the_same_file() {
        let mut board = running(&[
            ("a", &[], "src/shared.rs"),
            ("b", &[], "src"),
            ("c", &[], "docs"),
        ]);
        assert_eq!(names(&board, 9), ["a", "c"]);
        // The claim lasts until the change is integrated, not until the agent
        // stops working.
        let step = start(&mut board, "a");
        end(&mut board, &step, claimed()).unwrap();
        assert_eq!(names(&board, 9), ["c"]);
        let mut board = running(&[("a", &[], "src/shared.rs"), ("b", &[], "src")]);
        integrate(&mut board, "a").unwrap();
        assert_eq!(names(&board, 9), ["b"]);
    }

    /// Of ten tickets for the same service, only as many begin as it can bear, and
    /// the free places go to the others. A service that wants a rest stops nobody else.
    #[test]
    fn every_kind_of_agent_has_its_own_limits() {
        let ids: Vec<String> = (0..12).map(|n| format!("t{n:02}")).collect();
        let rows: Vec<(&str, &[&str], &str)> =
            ids.iter().map(|id| (&**id, &[][..], &**id)).collect();
        let mut board = running(&rows);
        for ticket in &mut board.spec.tickets[..10] {
            ticket.executor = Some("copilot".into());
        }
        let most = most_workers("copilot");
        let of = |board: &Board, name: &str, now| {
            let starts = turns_to_start(board, 20, now);
            let own = |start: &&Start| board.executor_of(start.ticket) == name;
            starts.iter().filter(own).count()
        };
        assert_eq!(of(&board, "copilot", 1), most);
        assert_eq!(of(&board, "fake", 1), 2);
        start(&mut board, "t00");
        assert_eq!(of(&board, "copilot", 1), most - 1);

        let limit = |executor: Option<&str>, until| Event::UsageLimit {
            until,
            reason: "slow down".into(),
            executor: executor.map(String::from),
        };
        put(&mut board, limit(Some("copilot"), 500)).unwrap();
        assert_eq!(of(&board, "copilot", 499), 0);
        assert_eq!(of(&board, "fake", 499), 2);
        // Without a name it is the goal's own kind.
        put(&mut board, limit(None, 400)).unwrap();
        assert_eq!(turns_to_start(&board, 20, 399).len(), 0);
        assert_eq!(of(&board, "fake", 400), 2);
        assert_eq!(of(&board, "copilot", 500), most - 1);
    }

    #[test]
    fn a_waiting_request_frees_its_slot() {
        let mut board = running(&[("a", &[], "a"), ("b", &[], "b")]);
        let step = start(&mut board, "a");
        assert!(names(&board, 1).is_empty(), "the only slot is taken");
        let ask = Ask {
            call: "c".into(),
            tool: "Bash".into(),
            action: "x".into(),
            cause: "x".into(),
        };
        end(&mut board, &step, TurnOutcome::Asked { ask }).unwrap();
        assert_eq!(names(&board, 1), ["b"]);
    }

    #[test]
    fn a_ticket_that_waits_for_an_answer_keeps_its_files() {
        let mut board = running(&[("a", &[], "src"), ("b", &[], "src/x.rs")]);
        let step = start(&mut board, "a");
        let ask = Ask {
            call: "c".into(),
            tool: "Bash".into(),
            action: "x".into(),
            cause: "x".into(),
        };
        end(&mut board, &step, TurnOutcome::Asked { ask }).unwrap();
        let next = plan(&board, 9);
        assert_eq!((next.starts.len(), next.clashing), (0, 1));
        assert_eq!(why_stuck(&board, 0), Stuck::NeedsYou);
        put(
            &mut board,
            Event::UsageLimit {
                executor: None,
                until: 30_000,
                reason: "waiting".into(),
            },
        )
        .unwrap();
        assert_eq!(why_stuck(&board, 10_000), Stuck::NeedsYou);
    }

    #[test]
    fn never_promises_more_money_than_there_is() {
        let caps = |board: &Board| -> Vec<f64> {
            let starts = plan(board, 9).starts;
            starts.iter().map(|start| start.cap_usd).collect()
        };
        // Each ticket may cost 2.00 (the default).
        let mut board = running(&[("a", &[], "a"), ("b", &[], "b"), ("c", &[], "c")]);
        assert_eq!(caps(&board), [2.0, 2.0, 2.0], "no limit");
        board.budget_usd = Some(6.0);
        assert_eq!(caps(&board), [2.0, 2.0, 2.0]);
        board.budget_usd = Some(4.5);
        assert_eq!(caps(&board), [1.5, 1.5, 1.5], "they share");
        // A quarter each is the least before anybody knows what a ticket costs.
        board.budget_usd = Some(1.2);
        assert_eq!(caps(&board), [0.6, 0.6]);
        assert_eq!(plan(&board, 9).unaffordable, 1);
        board.budget_usd = Some(0.4);
        assert!(caps(&board).is_empty());
        assert_eq!(why_stuck(&board, 0), Stuck::Budget);

        // Then it is twice of what they do cost.
        integrate(&mut board, "a").unwrap(); // 0.25
        board.budget_usd = Some(1.24);
        assert_eq!(names(&board, 9), ["b"]);
        board.budget_usd = Some(1.25);
        assert_eq!(caps(&board), [0.5, 0.5]);
    }

    #[test]
    fn a_purse_gives_out_all_it_has_and_not_a_cent_more() {
        for left in [0.3, 1.0, 2.5, 3.9, 40.0] {
            for typical in [None, Some(0.0), Some(0.1), Some(3.0)] {
                let mut purse = Purse::new(left, typical);
                // One ticket has used up nearly all it may cost.
                let wanted: Vec<f64> = [2.0, 0.01, 1.0, 2.0]
                    .into_iter()
                    .filter(|&most| {
                        let room = purse.has_room(most);
                        if room {
                            purse.add(most);
                        }
                        room
                    })
                    .collect();
                let shares: Vec<f64> = wanted.iter().map(|&most| purse.share(most)).collect();
                let what = format!("{shares:?} of {wanted:?} from {left}, {typical:?}");
                let all = wanted.iter().sum::<f64>().min(left);
                assert!((shares.iter().sum::<f64>() - all).abs() < 1e-9, "{what}");
                assert!(
                    shares.iter().zip(&wanted).all(|(a, b)| *a > 0.0 && a <= b),
                    "{what}"
                );
            }
        }
        assert!(!Purse::new(0.0, Some(0.0)).has_room(2.0), "for nothing");
        assert!(
            !Purse::new(9.0, None).has_room(0.0),
            "nothing to do with it"
        );
    }

    #[test]
    fn stopping_modes_differ_in_what_still_starts() {
        let mut board = running(&[("a", &[], "a"), ("b", &[], "b")]);
        let step = start(&mut board, "a");
        let next = Next::Continue {
            message: "fix it".into(),
            base: None,
            tree: None,
        };
        let why = String::new();
        end(&mut board, &step, TurnOutcome::Interrupted { next, why }).unwrap();
        set_mode(&mut board, Mode::Draining);
        assert_eq!(names(&board, 9), ["a"], "finish what was started");
        for mode in [Mode::Paused, Mode::Stopped, Mode::Draft] {
            set_mode(&mut board, mode);
            assert!(names(&board, 9).is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn waits_when_the_service_asks_for_it() {
        let mut board = running(&[("a", &[], "a")]);
        let reason = "usage limit".to_string();
        put(
            &mut board,
            Event::UsageLimit {
                until: 500,
                reason,
                executor: None,
            },
        )
        .unwrap();
        assert!(turns_to_start(&board, 9, 499).is_empty());
        assert_eq!(why_stuck(&board, 499), Stuck::UsageLimit(500));
        assert_eq!(turns_to_start(&board, 9, 500).len(), 1);
    }

    #[test]
    fn another_provider_keeps_a_chain_moving_during_a_cooldown() {
        let mut board = running(&[
            ("theirs", &[], "a"),
            ("ours", &[], "b"),
            ("ours-later", &["ours"], "c"),
            ("both", &["theirs", "ours-later"], "d"),
        ]);
        board.spec.tickets[0].executor = Some("codex".into());
        put(
            &mut board,
            Event::UsageLimit {
                until: 500,
                reason: "usage limit".into(),
                executor: Some("codex".into()),
            },
        )
        .unwrap();
        let ready = |board: &Board, now| {
            turns_to_start(board, 4, now)
                .into_iter()
                .map(|start| start.ticket)
                .collect::<Vec<_>>()
        };
        assert_eq!(ready(&board, 490), [1]);
        integrate(&mut board, "ours").unwrap();
        assert_eq!(ready(&board, 495), [2]);
        integrate(&mut board, "ours-later").unwrap();
        assert!(ready(&board, 499).is_empty());
        assert_eq!(ready(&board, 500), [0]);
        integrate(&mut board, "theirs").unwrap();
        assert_eq!(ready(&board, 501), [3]);
    }

    #[test]
    fn cooldown_does_not_hide_a_hold_or_an_empty_budget() {
        let mut board = running(&[("a", &[], "a"), ("b", &[], "b")]);
        board.spec.tickets[1].executor = Some("codex".into());
        board.tickets[1].held = true;
        for (executor, until) in [(None, 30_000), (Some("codex".into()), 20_000)] {
            put(
                &mut board,
                Event::UsageLimit {
                    executor,
                    until,
                    reason: "wait".into(),
                },
            )
            .unwrap();
        }
        assert_eq!(why_stuck(&board, 10_000), Stuck::UsageLimit(30_000));
        board.tickets[0].held = true;
        assert_eq!(why_stuck(&board, 10_000), Stuck::NeedsYou);
        board.tickets[1].held = false;
        board.budget_usd = Some(0.1);
        assert_eq!(why_stuck(&board, 10_000), Stuck::Budget);
        let dispatch = |board: &Board, now| explain(board, 4, now)[1].clone().unwrap();
        let blocked = dispatch(&board, 10_000);
        assert_eq!((blocked.reason, blocked.until), (Reason::Budget, None));
        assert!(turns_to_start(&board, 4, 20_000).is_empty());

        board.budget_usd = Some(2.0);
        let waiting = dispatch(&board, 19_999);
        assert_eq!(
            (waiting.reason, waiting.executor.as_deref(), waiting.until),
            (Reason::Cooldown, Some("codex"), Some(20_000))
        );
        assert_eq!(dispatch(&board, 20_000).reason, Reason::Ready);
        assert_eq!(turns_to_start(&board, 4, 20_000)[0].ticket, 1);
    }

    #[test]
    fn concurrent_cooldown_reports_cannot_shorten_the_same_service_limit() {
        for deadlines in [[30_000, 20_000], [20_000, 30_000]] {
            let mut board = running(&[("a", &[], "a")]);
            for until in deadlines {
                put(
                    &mut board,
                    Event::UsageLimit {
                        executor: None,
                        until,
                        reason: format!("until {until}"),
                    },
                )
                .unwrap();
            }
            assert_eq!(why_stuck(&board, 25_000), Stuck::UsageLimit(30_000));
            assert_eq!(board.resting["fake"].1, "until 30000");
            assert!(turns_to_start(&board, 1, 25_000).is_empty());
            set_mode(&mut board, Mode::Running);
            assert_eq!(turns_to_start(&board, 1, 25_000).len(), 1);
        }
    }

    #[test]
    fn gives_up_after_the_last_try_or_the_last_money() {
        let mut board = running(&[("a", &[], "a")]);
        let lesson = |same_session| Lesson {
            cause: Cause::ChecksFailed,
            detail: "d".into(),
            message: "m".into(),
            same_session,
            base: None,
            tree: None,
            pointless: None,
        };
        let after = |board: &Board, spent, same| after_failure(board, 0, spent, lesson(same));
        let failure = after(&board, 0.1, true);
        assert!(matches!(failure.next, Next::Continue { .. }) && !failure.gave_up);
        let failure = after(&board, 0.1, false);
        assert!(matches!(failure.next, Next::Fresh { .. }) && !failure.gave_up);
        assert!(after(&board, 1.95, true).gave_up, "money");
        board.tickets[0].failures = 2;
        assert!(after(&board, 0.1, true).gave_up, "tries");
        // What it cost before the user sent it back to work does not count.
        board.tickets[0].failures = 0;
        board.tickets[0].forgiven_usd = 1.9;
        assert!(!after(&board, 1.95, true).gave_up);
    }

    #[test]
    fn the_users_wishes_come_first() {
        let mut board = running(&[
            ("a", &[], "a"),
            ("b", &["a"], "b"),
            ("c", &[], "c"),
            ("d", &["c"], "d"),
            ("e", &["d"], "e"),
            ("f", &[], "f"),
        ]);
        assert_eq!(names(&board, 9), ["c", "a", "f"], "longest line first");
        let named = |tickets: &[&str]| tickets.iter().map(|name| name.to_string()).collect();
        let first = |tickets: &[&str], on| Event::First {
            command: "x".into(),
            tickets: named(tickets),
            on,
        };
        put(&mut board, first(&["b"], true)).unwrap();
        // `b` cannot start yet, so what it waits for is in a hurry.
        assert_eq!(names(&board, 9), ["a", "c", "f"]);
        put(&mut board, first(&["b"], false)).unwrap();
        assert_eq!(names(&board, 9), ["c", "a", "f"]);

        let hold = |tickets: &[&str], on| Event::Held {
            command: "x".into(),
            tickets: named(tickets),
            on,
        };
        put(&mut board, hold(&["c"], true)).unwrap();
        assert_eq!(names(&board, 9), ["a", "f"]);
        put(&mut board, hold(&["c"], false)).unwrap();
        assert_eq!(names(&board, 9), ["c", "a", "f"]);
    }
}
