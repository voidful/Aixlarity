//! When the rest could be done, and how many agents are worth having.
//!
//! The unfinished tickets are played through with the scheduler's own rules: who
//! waits for whom, who would change the same files, how much money is set aside,
//! how many checks fit at once, and that results are integrated one at a time.
//! Only durations and costs are guessed, from the tickets that are integrated
//! already. So it cannot foresee trouble, but it does show what more agents
//! cannot speed up: long lines of dependent tickets, and the single merge queue.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, VecDeque};

use serde::Serialize;

use super::board::{Board, Phase, Stage, Ticket};
use super::scheduler::{priority, Purse};
use super::scope::Occupied;

mod limits;

/// Without a finished ticket to learn from, each counts as one step of this
/// length. The order means something then, the time does not.
pub const STEP_MS: u64 = 60_000;

/// What one ticket takes on average.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Pace {
    pub work_ms: u64,
    pub check_ms: u64,
    pub merge_ms: u64,
    pub usd: f64,
    /// Integrated tickets behind these numbers. 0: see [`STEP_MS`].
    pub basis: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Forecast {
    /// When it was made.
    pub at: u64,
    pub pace: Pace,
    /// Milliseconds from now until the last ticket that can be done.
    pub finish: u64,
    /// `[ticket, start, end]` for every ticket that can be done, in milliseconds
    /// from now. A ticket that is being worked on starts at 0. Missing are those
    /// on hold, what waits for them, and what the budget is not enough for. The page
    /// gets it as places in the picture, see [`super::picture`].
    #[serde(skip)]
    pub plan: Vec<(usize, u64, u64)>,
    /// Tickets that have no finish in this estimate, including dependents
    /// of a ticket whose service budget cannot pay for its next turn.
    pub unaffordable: usize,
}

/// The quick tickets are integrated first, and going by them alone, the rest would
/// always be done in a moment. So whoever has worked longer than that counts too.
pub fn pace(board: &Board, now: u64) -> Pace {
    let mut done: Vec<&Ticket> = board
        .tickets
        .iter()
        .filter(|ticket| ticket.is_integrated())
        .collect();
    if done.is_empty() {
        return Pace {
            work_ms: STEP_MS,
            ..Pace::default()
        };
    }
    done.sort_by_key(|ticket| ticket.since);
    let mut sum = Pace::default();
    let mut merge_free = 0;
    for ticket in &done {
        let mut entered = None;
        let mut verified = ticket.since;
        for moment in &ticket.past {
            if let Some(start) = entered.take() {
                sum.work_ms += board.worked_ms(start, moment.at);
            }
            match moment.stage {
                Stage::Working => entered = Some(moment.at),
                Stage::Verified => verified = moment.at,
                _ => {}
            }
        }
        let seconds: f64 = ticket.evidence.checks.iter().map(|c| c.seconds).sum();
        sum.check_ms += (seconds * 1000.0) as u64;
        // Waiting in the queue is not part of the merge itself.
        sum.merge_ms += board.worked_ms(verified.max(merge_free), ticket.since);
        merge_free = ticket.since;
        sum.usd += ticket.spent_usd();
    }
    let count = done.len();
    let usual = sum.work_ms / count as u64;
    let long: Vec<u64> = (board.tickets.iter())
        .filter(|ticket| ticket.phase.stage() == Stage::Working)
        .map(|ticket| board.worked_ms(ticket.since, now))
        .filter(|&used| used > usual)
        .collect();
    let work_ms = (sum.work_ms + long.iter().sum::<u64>()) / (count + long.len()) as u64;
    Pace {
        work_ms: work_ms.max(1),
        check_ms: sum.check_ms / count as u64,
        merge_ms: sum.merge_ms / count as u64,
        usd: sum.usd / count as f64,
        basis: count,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Doing {
    Work,
    Check,
    Merge,
}

/// As if every open question were answered now.
pub fn forecast(board: &Board, workers: usize, now: u64) -> Forecast {
    let pace = pace(board, now);
    let count = board.tickets.len();
    let mut time = 0u64;
    // More can be at work than there should be, after the user asked for fewer.
    let mut busy = 0;
    let planning = !board.spec.limits.quotas.is_empty() && board.planning_busy();
    let mut free_checkers = board.spec.limits.checkers;
    let mut merging = false;
    let mut to_check: VecDeque<usize> = VecDeque::new();
    let mut to_merge: VecDeque<usize> = VecDeque::new();
    let mut occupied = Occupied::default();
    let mut money_left = board.money_left();
    let typical_usd = board.typical_usd();
    let mut waiting_for: Vec<usize> = board.tickets.iter().map(|t| t.waiting_for).collect();
    let mut promised: Vec<usize> = board.tickets.iter().map(|t| t.promised).collect();
    // Worked on, but what it relies on is missing to judge it.
    let mut early = vec![false; count];
    let mut holds = vec![false; count];
    let mut over: Vec<bool> = board.tickets.iter().map(|t| !t.is_unfinished()).collect();
    let in_its_own_way = |index: usize, over: &[bool]| {
        let mut shared = board.shares_files_with(index).iter();
        shared.any(|&other| !over[other])
    };
    let mut start: Vec<Option<u64>> = vec![None; count];
    let mut limits = limits::Limits::new(board, now, pace);
    let mut doing = vec![Doing::Work; count];
    let mut plan = Vec::new();
    // Sorted by priority, which does not change while a ticket waits.
    let mut ready = BTreeSet::new();
    let mut events: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();

    // Those that wait longest come first, as in the engine.
    let (held, mut open): (Vec<usize>, Vec<usize>) = (0..count)
        .filter(|&index| board.tickets[index].is_unfinished())
        .partition(|&index| board.tickets[index].held);
    open.sort_by_key(|&index| (board.tickets[index].since, index));
    let behind_held = board.behind(&held);
    let possible = open
        .iter()
        .filter(|index| !behind_held.contains(index))
        .count();
    for index in open {
        let ticket = &board.tickets[index];
        if ticket.holds_files() && !in_its_own_way(index, &over) {
            holds[index] = true;
            occupied.add(board.scope(index));
        }
        match &ticket.phase {
            Phase::Working | Phase::Review { running: true, .. } => {
                busy += 1;
                start[index] = Some(0);
                // The longer it has taken, the longer it may still take.
                let used = board.worked_ms(ticket.since, now);
                let left = limits.turn_ms.saturating_sub(used).max(used / 4);
                events.push(Reverse((left, index)));
            }
            Phase::Verified { .. } if promised[index] == 0 => {
                start[index] = Some(0);
                to_merge.push_back(index);
            }
            Phase::Claimed | Phase::Verified { .. } => {
                start[index] = Some(0);
                match promised[index] {
                    0 => to_check.push_back(index),
                    _ => early[index] = true,
                }
            }
            Phase::Queued(_)
            | Phase::Review { running: false, .. }
            | Phase::Asking(_)
            | Phase::Parked(_) => {
                if limits.reviewing(index) && promised[index] != 0 {
                    early[index] = true;
                } else if waiting_for[index] == 0 {
                    ready.insert((priority(board, index), index));
                }
            }
            Phase::Integrated { .. } | Phase::Dropped => {}
        }
    }

    loop {
        if !merging {
            if let Some(index) = to_merge.pop_front() {
                merging = true;
                doing[index] = Doing::Merge;
                events.push(Reverse((time.saturating_add(pace.merge_ms), index)));
            }
        }
        while free_checkers > 0 {
            let Some(index) = to_check.pop_front() else {
                break;
            };
            free_checkers -= 1;
            doing[index] = Doing::Check;
            events.push(Reverse((time.saturating_add(pace.check_ms), index)));
        }
        let mut wake: Option<u64> = None;
        if !planning && busy < workers && !ready.is_empty() {
            let at = now.saturating_add(time);
            let mut batch = limits.batch(at);
            let mut purse = Purse::new(money_left, typical_usd);
            let mut started = Vec::new();
            for entry in &ready {
                let index = entry.1;
                let ticket = &board.tickets[index];
                if board.mode == super::journal::Mode::Draining && ticket.attempt == 0 {
                    continue;
                }
                let most = limits.left(index);
                let clashes = !board.spec.allow_overlap
                    && !holds[index]
                    && !ticket.holds_files()
                    && (in_its_own_way(index, &over) || occupied.clashes_with(board.scope(index)));
                if !purse.has_room(most) || clashes {
                    continue;
                }
                if let Err(wait) = limits.assign(&mut batch, index, at) {
                    if let Some(until) = wait.filter(|&until| until > at) {
                        let retry = until - now;
                        wake = Some(wake.map_or(retry, |earlier| earlier.min(retry)));
                    }
                    continue;
                }
                if !holds[index] && !ticket.holds_files() {
                    holds[index] = true;
                    occupied.add(board.scope(index));
                }
                purse.add(most);
                start[index].get_or_insert(time);
                doing[index] = Doing::Work;
                events.push(Reverse((time.saturating_add(limits.turn_ms), index)));
                started.push(index);
                busy += 1;
                if busy == workers {
                    break;
                }
            }
            for index in started {
                ready.remove(&(priority(board, index), index));
                money_left -= limits.reserve(&batch, index, &purse);
            }
        }

        // A service can become available before the next turn ends, even
        // if no other work is running. Wake once per distinct deadline.
        if let Some(retry) =
            wake.filter(|&when| events.peek().is_none_or(|Reverse((next, _))| when < *next))
        {
            time = retry;
            continue;
        }
        let Some(Reverse((at, index))) = events.pop() else {
            break;
        };
        time = at;
        match doing[index] {
            Doing::Work => {
                busy -= 1;
                money_left += limits.release(index);
                match promised[index] {
                    0 if limits.reviewing(index) => to_merge.push_back(index),
                    0 => to_check.push_back(index),
                    _ => early[index] = true,
                }
            }
            Doing::Check => {
                free_checkers += 1;
                if limits.queue_review(index) {
                    ready.insert((priority(board, index), index));
                } else {
                    to_merge.push_back(index);
                }
            }
            Doing::Merge => {
                merging = false;
                over[index] = true;
                if holds[index] {
                    occupied.remove(board.scope(index));
                }
                plan.push((index, start[index].unwrap_or(0), time));
                let name = &board.ticket_spec(index).id;
                for &next in board.dependents(index) {
                    if !board.ticket_spec(next).depends_on.contains(name) {
                        promised[next] -= 1;
                        if promised[next] == 0 && std::mem::take(&mut early[next]) {
                            if limits.reviewing(next) {
                                ready.insert((priority(board, next), next));
                            } else {
                                to_check.push_back(next);
                            }
                        }
                        continue;
                    }
                    waiting_for[next] -= 1;
                    if waiting_for[next] == 0 {
                        ready.insert((priority(board, next), next));
                    }
                }
            }
        }
    }
    Forecast {
        at: now,
        pace,
        finish: time,
        unaffordable: possible.saturating_sub(plan.len()),
        plan,
    }
}

/// `[agents, milliseconds]` for more and more agents, up to `most`. Where the
/// numbers stop falling, more agents only cost more.
pub fn with_more_agents(board: &Board, most: usize, now: u64) -> Vec<(usize, u64)> {
    const COUNTS: &[usize] = &[
        1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 25, 32, 40, 50, 64, 80, 100,
    ];
    COUNTS
        .iter()
        .filter(|&&count| count <= most)
        .map(|&count| (count, forecast(board, count, now).finish))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, claimed, end, finish, integrate, put, start};
    use crate::goals::journal::{Event, Record};
    use crate::goals::scheduler::plan as next_starts;
    use crate::goals::spec::Edit;

    fn steps(board: &Board, workers: usize) -> u64 {
        forecast(board, workers, board.updated_at).finish / STEP_MS
    }

    fn slots(board: &Board, workers: usize) -> Vec<(usize, u64, u64)> {
        let mut plan = forecast(board, workers, board.updated_at).plan;
        plan.sort();
        plan.iter()
            .map(|(ticket, start, end)| (*ticket, start / STEP_MS, end / STEP_MS))
            .collect()
    }

    #[test]
    fn follows_dependencies_files_and_free_agents() {
        let goal = board(&[
            ("root", &[], "r"),
            ("left", &["root"], "l"),
            ("right", &["root"], "x"),
            ("same", &[], "r/file"),
        ]);
        // `same` would change what `root` changes, so it cannot run beside it.
        assert_eq!(
            slots(&goal, 9),
            [(0, 0, 1), (1, 1, 2), (2, 1, 2), (3, 1, 2)]
        );
        assert_eq!(steps(&goal, 1), 4);
        assert_eq!(steps(&goal, 2), 3);
        assert_eq!(steps(&goal, 50), 2, "the longest line has two tickets");
    }

    #[test]
    fn fewer_agents_than_are_at_work_now_take_longer() {
        let names: Vec<String> = (0..8).map(|n| format!("t{n}")).collect();
        let rows: Vec<(&str, &[&str], &str)> = names
            .iter()
            .map(|n| (n.as_str(), &[][..], n.as_str()))
            .collect();
        let mut goal = board(&rows);
        for name in &names[..4] {
            start(&mut goal, name);
        }
        assert_eq!(steps(&goal, 4), 2);
        // The four at work go on, and then one does the rest alone.
        assert_eq!(steps(&goal, 1), 5);
    }

    #[test]
    fn a_promise_saves_the_wait_for_the_work_but_not_for_the_result() {
        // A line of three, and the same with promises.
        let rows: &[(&str, &[&str], &str)] =
            &[("a", &[], "a"), ("b", &["a"], "b"), ("c", &["b"], "c")];
        let line = board(rows);
        let mut early = line.clone();
        let change = (0..3).map(|index| {
            let mut spec = line.ticket_spec(index).clone();
            spec.promise = Some("x".into());
            spec.relies_on = std::mem::take(&mut spec.depends_on);
            spec
        });
        let edit = Edit {
            change: change.collect(),
            ..Edit::default()
        };
        let edited = |edit| Event::Edited {
            command: "x".into(),
            edit: Box::new(edit),
        };
        put(&mut early, edited(edit)).unwrap();
        let of = |goal: &Board| forecast(goal, 9, goal.updated_at);
        let (slow, fast) = (of(&line), of(&early));
        assert_eq!((slow.plan.len(), fast.plan.len()), (3, 3));
        let pace = fast.pace;
        let judging = 3 * (pace.check_ms + pace.merge_ms);
        assert_eq!(slow.finish, 3 * pace.work_ms + judging);
        assert_eq!(fast.finish, pace.work_ms + judging, "one after the other");
        assert!(fast.plan.iter().all(|(_, start, _)| *start == 0));
        // Both know that whoever would hold the files it waits for begins later.
        let mut same = early.ticket_spec(2).clone();
        same.mandate.write = vec!["a".into()];
        let edit = Edit {
            change: vec![same],
            ..Edit::default()
        };
        put(&mut early, edited(edit)).unwrap();
        assert_eq!(next_starts(&early, 9).starts.len(), 2);
        let plan = of(&early).plan;
        assert_eq!(plan.iter().filter(|(_, start, _)| *start == 0).count(), 2);
        assert_eq!(plan.len(), 3);
    }

    #[test]
    fn begins_with_exactly_what_the_scheduler_would_start() {
        let rows: Vec<(String, Vec<String>, String)> = (0..60)
            .map(|n: usize| {
                let depends_on = if n % 4 == 3 {
                    vec![format!("t{}", n - 2)]
                } else {
                    vec![]
                };
                (format!("t{n}"), depends_on, format!("d{}/{}", n % 7, n % 3))
            })
            .collect();
        let depends_on: Vec<Vec<&str>> = rows
            .iter()
            .map(|(_, list, _)| list.iter().map(String::as_str).collect())
            .collect();
        let rows: Vec<(&str, &[&str], &str)> = rows
            .iter()
            .zip(&depends_on)
            .map(|((id, _, write), list)| (id.as_str(), list.as_slice(), write.as_str()))
            .collect();
        let mut goal = board(&rows);
        for budget in [None, Some(9.0)] {
            goal.budget_usd = budget;
            for workers in [1, 5, 40] {
                let mut expected: Vec<usize> = next_starts(&goal, workers)
                    .starts
                    .iter()
                    .map(|start| start.ticket)
                    .collect();
                let mut planned: Vec<usize> = slots(&goal, workers)
                    .iter()
                    .filter(|(_, start, _)| *start == 0)
                    .map(|(ticket, ..)| *ticket)
                    .collect();
                expected.sort();
                planned.sort();
                assert_eq!(planned, expected, "{workers} agents, {budget:?}");
            }
        }
    }

    #[test]
    fn learns_durations_from_what_is_integrated() {
        let mut goal = board(&[("a", &[], "a"), ("b", &[], "b"), ("c", &["b"], "c")]);
        assert_eq!(pace(&goal, goal.updated_at).basis, 0);
        // The test helpers let every event take one second.
        integrate(&mut goal, "a").unwrap();
        let learned = pace(&goal, goal.updated_at);
        assert_eq!(
            (learned.work_ms, learned.merge_ms, learned.basis),
            (1_000, 1_000, 1)
        );
        assert_eq!(learned.usd, 0.25);
        let ahead = forecast(&goal, 1, goal.updated_at);
        assert_eq!(ahead.finish, 2 * (1_000 + 1_000));
        // Half of the work on `b` is over.
        start(&mut goal, "b");
        let ahead = forecast(&goal, 1, goal.updated_at + 500);
        assert_eq!(ahead.finish, 2 * 2_000 - 500);
        let step = goal.current_step(1);
        end(&mut goal, &step, claimed()).unwrap();
        assert_eq!(forecast(&goal, 1, goal.updated_at).finish, 1_000 + 2_000);
    }

    #[test]
    fn whoever_takes_long_is_not_done_in_a_second_and_makes_the_rest_look_longer() {
        let mut goal = board(&[("a", &[], "a"), ("b", &[], "b"), ("c", &["b"], "c")]);
        integrate(&mut goal, "a").unwrap();
        start(&mut goal, "b");
        let now = goal.updated_at + 99_000;
        assert_eq!(pace(&goal, now).work_ms, (1_000 + 99_000) / 2);
        let ahead = forecast(&goal, 1, now);
        let (b, c) = (99_000 / 4 + 1_000, 50_000 + 1_000);
        assert_eq!(ahead.finish, b + c);
    }

    #[test]
    fn a_weekend_without_a_process_does_not_make_agents_slow() {
        let (mut goal, mut calm) = (board(&[("a", &[], "a")]), board(&[("a", &[], "a")]));
        integrate(&mut calm, "a").unwrap();
        let step = start(&mut goal, "a");
        let monday = Record {
            seq: 0,
            at: goal.updated_at + 200_000_000,
            event: Event::Opened,
        };
        goal.apply(&monday).unwrap();
        finish(&mut goal, &step).unwrap();
        assert_eq!(pace(&goal, goal.updated_at), pace(&calm, calm.updated_at));
    }

    #[test]
    fn says_how_far_the_money_goes() {
        let mut goal = board(&[("a", &[], "a"), ("b", &[], "b"), ("c", &[], "c")]);
        // A ticket costs 0.25, so an agent begins with 0.50 at least.
        integrate(&mut goal, "a").unwrap();
        for (budget, at_once, unaffordable) in [(0.99, 1, 1), (1.0, 1, 0), (1.25, 2, 0)] {
            goal.budget_usd = Some(budget);
            let ahead = forecast(&goal, 9, goal.updated_at);
            let first = ahead.plan.iter().filter(|(_, start, _)| *start == 0);
            assert_eq!(first.count(), at_once, "with {budget}");
            assert_eq!(ahead.unaffordable, unaffordable, "with {budget}");
        }
    }

    #[test]
    fn leaves_out_what_is_on_hold_and_what_waits_for_it() {
        let rows: [(&str, &[&str], &str); 4] = [
            ("a", &[], "a"),
            ("b", &["a"], "b"),
            ("c", &[], "c"),
            ("d", &[], "d"),
        ];
        let mut goal = board(&rows);
        let hold = |tickets: &[&str], on| Event::Held {
            command: "x".into(),
            tickets: tickets.iter().map(|name| name.to_string()).collect(),
            on,
        };
        put(&mut goal, hold(&["a"], true)).unwrap();
        let ahead = forecast(&goal, 9, goal.updated_at);
        assert_eq!((ahead.plan.len(), ahead.unaffordable), (2, 0));
        put(&mut goal, hold(&["a"], false)).unwrap();
        assert_eq!(forecast(&goal, 9, goal.updated_at).plan.len(), 4);

        let edit = Edit {
            remove: vec!["d".into()],
            ..Edit::default()
        };
        let ahead = forecast(&goal.with(&edit).unwrap(), 9, goal.updated_at);
        assert_eq!((ahead.plan.len(), ahead.unaffordable), (3, 0));
    }

    #[test]
    fn more_agents_stop_helping_at_some_point() {
        let goal = board(&[
            ("a", &[], "a"),
            ("b", &["a"], "b"),
            ("c", &["b"], "c"),
            ("d", &[], "d"),
        ]);
        let steps: Vec<(usize, u64)> = with_more_agents(&goal, 4, goal.updated_at)
            .into_iter()
            .map(|(count, time)| (count, time / STEP_MS))
            .collect();
        assert_eq!(steps, [(1, 4), (2, 3), (3, 3), (4, 3)]);
    }
}
