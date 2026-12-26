//! A single request can be holding up hundreds of routes through a goal.
//! Keep just the first (shortest) route to each cause, using the scheduler's
//! decisions from one snapshot. Displaying a route must not schedule anything.
use serde::Serialize;

use super::{state, Board, Phase};
use crate::goals::scheduler::{waiting_on, Dispatch, Reason};

mod overview;
pub(crate) use overview::summary;
pub use overview::{report, WaitReport, WaitSummary};

// A live wait is narrower than a dependency in the plan. A promised result
// can let the next author work already. Only follow it once checks really
// have to stop. Both directions of the wait graph use these exact edges.
// None means a source. Some(false) means a wait we cannot fully explain.
fn links(
    board: &Board,
    index: usize,
    decision: Option<&Dispatch>,
    mut visit: impl FnMut(usize),
) -> Option<bool> {
    let decision = decision?;
    let mut complete = true;
    let mut linked = false;
    let mut add = |next: Option<usize>| {
        let Some(next) = next.filter(|&next| next != index && next < board.tickets.len()) else {
            complete = false;
            return;
        };
        if board.tickets[next].is_unfinished() {
            linked = true;
            visit(next);
        }
    };
    match decision.reason {
        Reason::Prerequisite | Reason::CheckDependency => {
            if let Some((_, names)) = waiting_on(board, index) {
                for name in names {
                    add(board.position(name));
                }
            }
        }
        // One witness, not an exhaustive list of all possible write conflicts.
        Reason::Overlap => add(decision.other),
        _ => return None,
    }
    Some(complete && linked)
}

fn priority(board: &Board, index: usize, reason: Option<Reason>) -> usize {
    let row = &board.tickets[index];
    if row.held || matches!(row.phase, Phase::Asking(_) | Phase::Parked(_)) {
        0
    } else if matches!(reason, Some(Reason::Quota | Reason::Budget)) {
        1
    } else {
        2
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct WaitTrace {
    /// The requested ticket is step zero. Parents always precede children.
    pub steps: Vec<WaitStep>,
    /// Indices into steps. Put decisions a person can make first.
    pub roots: Vec<usize>,
    /// A stale link or a cycle prevents a complete explanation.
    pub incomplete: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct WaitStep {
    pub ticket: String,
    pub parent: Option<usize>,
    pub state: &'static str,
    /// Why this ticket waits for the next one, or its own dispatch status.
    pub reason: Option<Reason>,
}

pub(super) fn trace(
    board: &Board,
    decisions: &[Option<Dispatch>],
    start: usize,
) -> Option<WaitTrace> {
    if !matches!(
        decisions.get(start)?.as_ref()?.reason,
        Reason::Prerequisite | Reason::CheckDependency | Reason::Overlap
    ) {
        return None;
    }

    let mut result = WaitTrace {
        steps: Vec::new(),
        roots: Vec::new(),
        incomplete: false,
    };
    let mut seen = vec![false; board.tickets.len()];
    seen[start] = true;
    let mut queue = vec![(start, None)];
    let mut ranked = vec![];
    // A scope conflict can point back into a dependency chain. One unrelated
    // root must not hide such a loop. Peel off resolved nodes from the leaves.
    let mut parents = vec![Vec::new(); board.tickets.len()];
    let mut degree = vec![0usize; board.tickets.len()];
    while result.steps.len() < queue.len() {
        let slot = result.steps.len();
        let (index, parent) = queue[slot];
        let row = &board.tickets[index];
        let decision = decisions[index].as_ref();
        let reason = decision.map(|d| d.reason);
        result.steps.push(WaitStep {
            ticket: board.ticket_spec(index).id.clone(),
            parent,
            state: state(row),
            reason,
        });
        let complete = links(board, index, decision, |next| {
            degree[index] += 1;
            parents[next].push(index);
            if !std::mem::replace(&mut seen[next], true) {
                queue.push((next, Some(slot)));
            }
        });
        if let Some(complete) = complete {
            result.incomplete |= !complete;
        } else {
            ranked.push((priority(board, index, reason), slot));
        }
    }
    ranked.sort_unstable();
    result.roots = ranked.into_iter().map(|(_, slot)| slot).collect();
    let mut resolved: Vec<_> = queue
        .iter()
        .filter_map(|&(i, _)| (degree[i] == 0).then_some(i))
        .collect();
    let mut count = 0;
    while let Some(index) = resolved.pop() {
        count += 1;
        for &previous in &parents[index] {
            degree[previous] -= 1;
            if degree[previous] == 0 {
                resolved.push(previous);
            }
        }
    }
    result.incomplete |= count < queue.len();
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, start};
    use crate::goals::scheduler::explain;

    #[test]
    fn shortest_shared_path_and_one_conflict_witness() {
        let mut b = board(&[
            ("base", &[], "a"),
            ("left", &["base"], "b"),
            ("right", &["base"], "c"),
            ("end", &["left", "right", "base"], "d"),
            ("overlap", &[], "a"),
        ]);
        start(&mut b, "base");
        let decisions = explain(&b, 8, 0);
        let chain = trace(&b, &decisions, 3).unwrap();
        assert_eq!(chain.steps.len(), 4);
        assert_eq!(chain.roots, [3]);
        assert_eq!(chain.steps[3].parent, Some(0));
        assert_eq!(chain.steps[3].ticket, "base");
        assert!(!chain.incomplete);
        let conflict = trace(&b, &decisions, 4).unwrap();
        assert_eq!(conflict.steps[0].reason, Some(Reason::Overlap));
        assert_eq!(conflict.steps[1].ticket, "base");
        assert!(trace(&b, &decisions, 0).is_none());
    }

    #[test]
    fn a_valid_root_does_not_hide_a_loop_on_another_path() {
        let b = board(&[
            ("free", &[], "a"),
            ("other", &[], "b"),
            ("end", &["free", "other"], "c"),
        ]);
        let mut decisions = explain(&b, 3, 0);
        decisions[1] = Some(Dispatch {
            reason: Reason::Overlap,
            other: Some(2),
            executor: None,
            until: None,
        });
        let mixed = trace(&b, &decisions, 2).unwrap();
        assert!(mixed.incomplete);
        assert_eq!(mixed.roots, [1]);
        assert_eq!(mixed.steps[1].ticket, "free");
    }
}
