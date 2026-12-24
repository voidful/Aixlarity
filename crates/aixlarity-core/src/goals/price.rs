//! What a goal is likely to cost, before it does.
//!
//! The user has to name a limit, and nobody can name one without a number to go by.
//! The best one is what the same agent has cost this user before: it knows the size of
//! their projects and the way they cut their work. A price list would not help, because
//! nobody knows beforehand how many words an agent will need.

use serde::Serialize;

use super::board::Board;

/// Fewer tickets say more about chance than about the project.
const ENOUGH: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Price {
    /// How many tickets this is from.
    pub tickets: usize,
    /// The user's own. Otherwise from our trials.
    pub own: bool,
    /// Of one ticket. Half of all tickets cost something between the two.
    pub low_usd: f64,
    pub high_usd: f64,
}

/// Three trials with Claude in December 2026: small tickets in small projects. They
/// cost from $0.05 to $0.15 each.
const TRIALS: Price = Price {
    tickets: 16,
    own: false,
    low_usd: 0.05,
    high_usd: 0.15,
};

/// What a ticket costs with this agent. None: nothing, or nobody knows.
pub fn price<'a>(executor: &str, goals: impl IntoIterator<Item = &'a Board>) -> Option<Price> {
    // Where several kinds have worked, one cannot tell who cost what.
    let of_agent = |board: &&Board| board.spec.executors() == [executor];
    let mut costs: Vec<f64> = goals
        .into_iter()
        .filter(of_agent)
        .flat_map(|board| &board.tickets)
        .filter(|ticket| ticket.is_integrated())
        .map(|ticket| ticket.spent_usd())
        .filter(|&usd| usd > 0.0)
        .collect();
    if costs.len() < ENOUGH {
        return (executor == "claude").then_some(TRIALS);
    }
    costs.sort_by(f64::total_cmp);
    let at = |share: f64| costs[((costs.len() - 1) as f64 * share).round() as usize];
    Some(Price {
        tickets: costs.len(),
        own: true,
        low_usd: at(0.25),
        high_usd: at(0.75),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, integrate};

    /// A goal with a finished ticket for every number, and one that is not finished.
    fn goal(costs: &[f64]) -> Board {
        let ids: Vec<String> = (0..=costs.len()).map(|n| format!("t{n}")).collect();
        let row = |id: &'_ String| (id.clone(), format!("{id}.txt"));
        let rows: Vec<(String, String)> = ids.iter().map(row).collect();
        let rows: Vec<(&str, &[&str], &str)> = rows
            .iter()
            .map(|(id, file)| (id.as_str(), &[][..], file.as_str()))
            .collect();
        let mut goal = board(&rows);
        goal.spec.executor = "claude".into();
        for (id, &usd) in ids.iter().zip(costs) {
            integrate(&mut goal, id).unwrap();
            let index = goal.position(id).unwrap();
            goal.tickets[index].session_usd = usd;
        }
        goal
    }

    #[test]
    fn the_users_own_tickets_say_more_than_our_trials() {
        let few = goal(&[1.0, 1.0]);
        assert_eq!(price("claude", [&few]), Some(TRIALS));
        assert_eq!(price("fake", [&few]), None);

        // Two goals together are enough, and one ticket that got out of hand does not
        // move the picture.
        let known = price("claude", [&few, &goal(&[0.2, 0.4, 9.0])]).unwrap();
        assert!(known.own && known.tickets == 5);
        assert_eq!((known.low_usd, known.high_usd), (0.4, 1.0));
    }
}
