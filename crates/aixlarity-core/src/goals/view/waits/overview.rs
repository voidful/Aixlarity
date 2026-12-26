//! Reverse the live waits once. The same ticket can be behind several requests
//! or reachable through several branches of just one request. Neither a sum of
//! downstream counts nor the planned dependency graph can tell these apart.
use std::cmp::Reverse;

#[cfg(test)]
mod tests;

use serde::Serialize;

use super::{links, priority, state, Board, Dispatch, Reason};
use crate::goals::journal::Mode;
use crate::goals::{scheduler, throttle, view};

/// Whole-goal counts. Only the per-source counts can overlap.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct WaitCounts {
    pub waiting: usize,
    pub shared: usize,
    /// A missing edge or a cycle affects these tickets. Known sources still count.
    pub unresolved: usize,
    /// The scheduler only shows one witness for each file conflict.
    pub overlaps: usize,
}

/// Compact enough to send with a screen update. Titles, stages and agents
/// are already on the corresponding rows, so do not repeat them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WaitSource {
    pub ticket: String,
    pub waiting: usize,
    pub direct: usize,
    pub shared: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct WaitSummary {
    #[serde(flatten)]
    pub counts: WaitCounts,
    pub sources: Vec<WaitSource>,
    /// Indices into this same UI update. The CLI uses stable IDs instead.
    pub shared_rows: Vec<usize>,
}

/// A terminal snapshot also names the source and can explain a specific one.
/// One predecessor per affected ticket keeps even a long chain linear in size.
#[derive(Debug, Serialize)]
pub struct WaitReport {
    pub goal: String,
    pub sequence: u64,
    pub mode: Mode,
    pub state: view::State,
    pub running: bool,
    /// All sources, even when only one was selected for details.
    pub source_count: usize,
    #[serde(flatten)]
    pub counts: WaitCounts,
    pub sources: Vec<ReportedSource>,
}

#[derive(Debug, Serialize)]
pub struct ReportedSource {
    #[serde(flatten)]
    pub source: WaitSource,
    pub title: String,
    pub executor: String,
    pub state: &'static str,
    pub reason: Option<Reason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affected: Option<Vec<WaitingTicket>>,
}

#[derive(Debug, Serialize)]
pub struct WaitingTicket {
    pub ticket: String,
    pub title: String,
    /// One step nearer the source on a shortest path.
    pub via: String,
    pub reason: Reason,
    pub shared: bool,
}

struct Waits {
    next: Vec<Vec<usize>>,
    roots: Vec<usize>,
    order: Vec<usize>,
    counts: WaitCounts,
}

impl Waits {
    fn new(board: &Board, decisions: &[Option<Dispatch>]) -> Self {
        let n = board.tickets.len();
        let mut next = vec![Vec::new(); n];
        let mut degree = vec![0usize; n];
        let mut counts = WaitCounts::default();
        for (i, decision) in decisions.iter().enumerate() {
            let Some(d) = decision else { continue };
            let complete = links(board, i, Some(d), |parent| {
                // A plan can repeat a prerequisite. We visit each child once.
                if next[parent].last() != Some(&i) {
                    next[parent].push(i);
                    degree[i] += 1;
                }
            });
            if let Some(complete) = complete {
                counts.waiting += 1;
                counts.overlaps += usize::from(d.reason == Reason::Overlap);
                // A missing edge cannot be peeled. Its dependents inherit the
                // uncertainty even when their other sources are known.
                degree[i] += usize::from(!complete);
            }
        }
        let roots: Vec<_> = (0..n)
            .filter(|&i| degree[i] == 0 && !next[i].is_empty())
            .collect();
        let mut order = Vec::with_capacity(n);
        let mut ready = roots.clone();
        while let Some(i) = ready.pop() {
            order.push(i);
            for &child in &next[i] {
                degree[child] -= 1;
                if degree[child] == 0 {
                    ready.push(child);
                }
            }
        }
        counts.unresolved = degree.iter().filter(|&&d| d != 0).count();
        Self {
            next,
            roots,
            order,
            counts,
        }
    }

    // One breadth-first search per source, never per waiting ticket. Reuse the
    // marks across sources so many independent pairs still cost linear time.
    fn visit(
        &self,
        root: usize,
        seen: &mut [usize],
        queue: &mut Vec<usize>,
        mut add: impl FnMut(usize, usize),
    ) {
        queue.clear();
        queue.push(root);
        seen[root] = root;
        let mut pos = 0;
        while pos < queue.len() {
            let from = queue[pos];
            pos += 1;
            for &to in &self.next[from] {
                if seen[to] != root {
                    seen[to] = root;
                    add(to, from);
                    queue.push(to);
                }
            }
        }
    }

    // Exactly one bit per reachable ticket. With 5,000 tickets, even storing
    // every set uses at most 5,000 × 79 words. The UI needs the affected rows
    // for ONE source only, so never send the matrix over the wire.
    fn reach(&self, words: usize) -> Vec<Vec<u64>> {
        let mut bits = vec![Vec::new(); self.next.len()];
        // Small numbers of roots are cheaper to walk independently. The
        // same traversal stays exact when there is no topological order.
        if self.counts.unresolved > 0 || self.roots.len() <= words {
            let mut seen = vec![usize::MAX; self.next.len()];
            let mut queue = Vec::new();
            for &root in &self.roots {
                let mut set = vec![0; words];
                self.visit(root, &mut seen, &mut queue, |child, _| {
                    set[child / 64] |= 1 << (child % 64);
                });
                bits[root] = set;
            }
        } else {
            // A large number of sources can all feed the same dense chain.
            // Reuse its result once instead of visiting its edges per source.
            for &i in self.order.iter().rev() {
                if self.next[i].is_empty() {
                    continue;
                }
                let mut set = vec![0; words];
                for &child in &self.next[i] {
                    set[child / 64] |= 1 << (child % 64);
                    for (word, &more) in set.iter_mut().zip(&bits[child]) {
                        *word |= more;
                    }
                }
                bits[i] = set;
            }
        }
        bits
    }

    fn count(&self, board: &Board, decisions: &[Option<Dispatch>]) -> WaitSummary {
        let n = self.next.len();
        let words = n.div_ceil(64);
        let bits = self.reach(words);
        let mut once = vec![0u64; words];
        let mut twice = vec![0u64; words];
        for &root in &self.roots {
            for (i, &word) in bits[root].iter().enumerate() {
                twice[i] |= once[i] & word;
                once[i] |= word;
            }
        }
        let shared_rows: Vec<_> = (0..n)
            .filter(|i| twice[i / 64] & (1 << (i % 64)) != 0)
            .collect();
        let mut counts = self.counts.clone();
        counts.shared = shared_rows.len();
        let mut sources: Vec<_> = self
            .roots
            .iter()
            .map(|&i| {
                let mut source = WaitSource {
                    ticket: board.ticket_spec(i).id.clone(),
                    waiting: 0,
                    direct: self.next[i].len(),
                    shared: 0,
                };
                for (&set, &shared) in bits[i].iter().zip(&twice) {
                    source.waiting += set.count_ones() as usize;
                    source.shared += (set & shared).count_ones() as usize;
                }
                source
            })
            .collect();
        sources.sort_by_cached_key(|s| {
            let i = board.position(&s.ticket).expect("source is on the board");
            let rank = priority(board, i, decisions[i].as_ref().map(|d| d.reason));
            (rank, Reverse(s.waiting))
        });
        WaitSummary {
            counts,
            sources,
            shared_rows,
        }
    }
}

pub(crate) fn summary(board: &Board, decisions: &[Option<Dispatch>]) -> WaitSummary {
    Waits::new(board, decisions).count(board, decisions)
}

/// Reuse the same dispatch and the same clock reading for every count and path.
/// No agent, command, or project checkout is needed to inspect the queue.
pub fn report(board: &Board, running: bool, now: u64, source: Option<&str>) -> Option<WaitReport> {
    let workers = throttle::room(board, view::agents(board)).agents;
    let decisions = scheduler::explain(board, workers, now);
    let waits = Waits::new(board, &decisions);
    let summary = waits.count(board, &decisions);
    let source_count = summary.sources.len();
    let mut sources = Vec::new();
    for item in summary.sources {
        if source.is_some_and(|name| name != item.ticket) {
            continue;
        }
        let i = board.position(&item.ticket)?;
        let decision = decisions[i].as_ref();
        let affected = source.map(|_| {
            let mut rows = Vec::new();
            let mut seen = vec![usize::MAX; board.tickets.len()];
            waits.visit(i, &mut seen, &mut Vec::new(), |child, from| {
                let spec = board.ticket_spec(child);
                rows.push(WaitingTicket {
                    ticket: spec.id.clone(),
                    title: spec.title.clone(),
                    via: board.ticket_spec(from).id.clone(),
                    reason: decisions[child]
                        .as_ref()
                        .expect("links require a decision")
                        .reason,
                    shared: summary.shared_rows.binary_search(&child).is_ok(),
                });
            });
            rows
        });
        sources.push(ReportedSource {
            source: item,
            title: board.ticket_spec(i).title.clone(),
            executor: decision
                .and_then(|d| d.executor.clone())
                .unwrap_or_else(|| board.next_executor(i).to_owned()),
            state: state(&board.tickets[i]),
            reason: decision.map(|d| d.reason),
            affected,
        });
    }
    if source.is_some() && sources.is_empty() {
        return None;
    }
    Some(WaitReport {
        goal: board.goal.clone(),
        sequence: board.sequence,
        mode: board.mode,
        state: view::goal_state(board, &view::ticket_counts(board), running),
        running,
        counts: summary.counts,
        source_count,
        sources,
    })
}
