//! How many agents may work at once right now.
//!
//! The user says how many at most. Below that a goal feels its way, as TCP does
//! with a network it knows nothing about: begin with a few, let more in as long as
//! results hold up, and cut the number in half when they do not. Nobody can know
//! beforehand how many agents a project takes. Too many show as failed checks, as
//! conflicts, or as a service that refuses, and each of these costs money.
//!
//! This is a function of the journal like everything else about a goal, so a goal
//! that was interrupted goes on with what it had learned.

use std::collections::VecDeque;

use serde::Serialize;

use super::board::{Board, Phase};
use super::spec::MAX_WORKERS;

/// Agents to begin with.
const FIRST: f64 = 4.0;
/// Results that are looked at together. Of fewer, one bad ticket would be half.
const SAMPLE: usize = 6;
/// Open questions and tickets out of tries that a person can still keep up with.
const EXCEPTIONS: usize = 5;

/// What the results so far say about the number of agents.
#[derive(Clone, Debug, PartialEq)]
pub struct Throttle {
    agents: f64,
    /// Why it was cut last. Before the first time the number doubles with every
    /// round of results; afterwards it grows by one, because the limit is near.
    cut: Option<Brake>,
    /// Whether the latest results held up, oldest first.
    recent: VecDeque<bool>,
}

/// What keeps the number of agents below the one the user wants.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Brake {
    /// More follow when the first results hold up.
    Starting,
    /// Half of the latest results were not good enough.
    Failures,
    /// The agents' service asked us to slow down.
    Service,
    /// Finished work waits to be checked and integrated. More of it would only
    /// get older there, and what is old no longer fits.
    Queue,
    /// More tickets wait for the user than one person can look after.
    You,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Room {
    /// Agents that may work at the same time now.
    pub agents: usize,
    /// `None`: as many as the user wants.
    pub brake: Option<Brake>,
}

impl Default for Throttle {
    fn default() -> Self {
        Self {
            agents: FIRST,
            cut: None,
            recent: VecDeque::new(),
        }
    }
}

impl Throttle {
    pub fn initial(spec: &super::spec::GoalSpec, workers: usize) -> Self {
        let mut throttle = Self::default();
        if !spec.limits.quotas.is_empty() {
            // Goal mode starts wide, but failures and service limits still slow it down.
            throttle.agents = workers as f64;
        }
        throttle
    }

    /// A result passed its checks while `busy` agents were at work. If that is
    /// fewer than allowed, it says nothing about more of them.
    pub fn good(&mut self, busy: usize) {
        self.note(true);
        if busy as f64 + 1.0 >= self.agents.floor() {
            self.agents += match self.cut {
                None => 1.0,
                Some(_) => 1.0 / self.agents,
            };
            self.agents = self.agents.min(MAX_WORKERS as f64);
        }
    }

    pub fn bad(&mut self) {
        self.note(false);
        let bad = self.recent.iter().filter(|good| !**good).count();
        if self.recent.len() == SAMPLE && bad * 2 >= SAMPLE {
            self.halve(Brake::Failures);
        }
    }

    pub fn refused(&mut self) {
        self.halve(Brake::Service);
    }

    fn note(&mut self, good: bool) {
        self.recent.push_back(good);
        if self.recent.len() > SAMPLE {
            self.recent.pop_front();
        }
    }

    /// From what was seen before the cut, nothing follows about the time after.
    fn halve(&mut self, why: Brake) {
        self.agents = (self.agents / 2.0).max(1.0);
        self.cut = Some(why);
        self.recent.clear();
    }
}

/// How many agents may work now, of the `most` that the user and their kind allow.
pub fn room(board: &Board, most: usize) -> Room {
    let free = Room {
        agents: most,
        brake: None,
    };
    if board.spec.limits.exactly {
        return free;
    }
    let throttle = &board.throttle;
    let mut room = free;
    let mut at_most = |agents: usize, brake: Brake| {
        if agents < room.agents {
            room = Room {
                agents,
                brake: Some(brake),
            };
        }
    };
    let learned = throttle.agents.floor() as usize;
    at_most(learned.max(1), throttle.cut.unwrap_or(Brake::Starting));

    let (mut working, mut handed_in, mut exceptions) = (0, 0, 0usize);
    for ticket in board.tickets.iter().filter(|ticket| !ticket.held) {
        match ticket.phase {
            Phase::Working | Phase::Review { running: true, .. } => working += 1,
            _ if ticket.can_be_judged() => handed_in += 1,
            Phase::Asking(_) | Phase::Parked(_) => exceptions += 1,
            _ => {}
        }
    }
    // It never comes to a stop because of that: who is away for the night should
    // find as much done as possible.
    let too_many = exceptions.saturating_sub(EXCEPTIONS);
    at_most(most.saturating_sub(too_many).max(1), Brake::You);
    if handed_in > board.spec.limits.checkers * 2 + 2 {
        at_most(working, Brake::Queue);
    }
    room
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, claimed, end, put, start};
    use crate::goals::journal::{Ask, Event, TurnOutcome};

    #[test]
    fn grows_with_good_results_and_halves_with_bad_ones() {
        let mut throttle = Throttle::default();
        // A round of results from everybody at work doubles the number.
        for round in [8.0, 16.0, 32.0] {
            let busy = throttle.agents as usize;
            for left in (0..busy).rev() {
                throttle.good(left.max(throttle.agents as usize - 1));
            }
            assert_eq!(throttle.agents, round);
        }
        throttle.good(3);
        assert_eq!(throttle.agents, 32.0, "three say nothing about more");

        throttle.bad();
        throttle.bad();
        assert_eq!(throttle.agents, 32.0, "that happens");
        throttle.bad();
        assert_eq!(
            (throttle.agents, throttle.cut),
            (16.0, Some(Brake::Failures))
        );
        for _ in 0..16 {
            throttle.good(16);
        }
        assert!(
            throttle.agents > 16.9 && throttle.agents < 17.1,
            "now slowly"
        );

        for _ in 0..9 {
            throttle.refused();
        }
        assert_eq!((throttle.agents, throttle.cut), (1.0, Some(Brake::Service)));
    }

    #[test]
    fn a_full_queue_and_an_absent_user_hold_agents_back() {
        let names: Vec<String> = (0..20).map(|n| format!("t{n}")).collect();
        let rows: Vec<(&str, &[&str], &str)> = names
            .iter()
            .map(|n| (n.as_str(), &[][..], n.as_str()))
            .collect();
        let mut goal = board(&rows);
        let of = |agents, brake| Room { agents, brake };
        assert_eq!(room(&goal, 3), of(3, None), "as many as the user wants");
        assert_eq!(room(&goal, 20), of(4, Some(Brake::Starting)));
        goal.throttle.agents = 50.0;
        assert_eq!(room(&goal, 20), of(20, None));

        for name in &names[..7] {
            let step = start(&mut goal, name);
            let ask = Ask {
                call: name.clone(),
                tool: "Bash".into(),
                action: "x".into(),
                cause: "x".into(),
            };
            end(&mut goal, &step, TurnOutcome::Asked { ask }).unwrap();
        }
        assert_eq!(room(&goal, 20), of(18, Some(Brake::You)));
        assert_eq!(room(&goal, 2), of(1, Some(Brake::You)), "never none");

        // Two checks at once: up to six results may wait.
        start(&mut goal, "t19");
        for name in &names[7..14] {
            assert_ne!(room(&goal, 20).brake, Some(Brake::Queue));
            let step = start(&mut goal, name);
            end(&mut goal, &step, claimed()).unwrap();
        }
        assert_eq!(room(&goal, 20), of(1, Some(Brake::Queue)), "nobody new");

        goal.spec.limits.exactly = true;
        assert_eq!(room(&goal, 20), of(20, None));
    }

    #[test]
    fn one_limit_of_the_service_counts_once() {
        let mut goal = board(&[("a", &[], "a")]);
        goal.throttle.agents = 16.0;
        let limit = |until| Event::UsageLimit {
            executor: None,
            until,
            reason: "slow down".into(),
        };
        // Everybody at work runs into it.
        for _ in 0..5 {
            put(&mut goal, limit(60_000)).unwrap();
        }
        assert_eq!(goal.throttle.agents, 8.0);
        goal.updated_at = 60_000;
        put(&mut goal, limit(90_000)).unwrap();
        assert_eq!(goal.throttle.agents, 4.0, "it came back");
    }
}
