//! What an agent is doing, in words that are the same for every vendor.
//!
//! One line per action, next to the agent's own output. The last one is shown on
//! the ticket while it is being worked on; all of them answer how a result came
//! about. Nothing is ever decided from them.
//!
//! A file, not a message to the engine: a second window, or one that watches a
//! goal running in another process, sees the same.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::board::{Board, Phase, Ticket};
use super::journal::{now_ms, Mode};
use super::repo::{beside, shorten};
use super::store::Store;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Read,
    Edit,
    Run,
    Say,
    /// What the user told it while it was at work.
    Hear,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub at: u64,
    pub turn: u32,
    pub act: Act,
    /// A path, a command, or the agent's own words.
    pub text: String,
}

/// Leading underscores are not valid ticket IDs. Use the same address at
/// both ends so that a reviewer never inherits the author's activity.
pub(super) fn review_name(id: &str) -> String {
    format!("_review_{id}")
}

/// Private pointers to the logs of just the occupied slots. Between journal
/// events a cached project only needs to look at the tails of these files.
/// No activity text, paths or ticket identifiers go into the overview.
#[derive(Clone)]
pub struct Watch {
    records: PathBuf,
    since: u64,
    turn: u32,
    review: bool,
}

impl Watch {
    pub(super) fn for_ticket(store: &Store, id: &str, ticket: &Ticket) -> Option<Self> {
        if ticket.held {
            return None;
        }
        let review = match ticket.phase {
            Phase::Working => false,
            Phase::Review { running: true, .. } => true,
            _ => return None,
        };
        let records = if review {
            let name = review_name(id);
            store.records(&name, ticket.attempt)
        } else {
            store.records(id, ticket.attempt)
        };
        Some(Self {
            records,
            since: ticket.since,
            turn: ticket.turn,
            review,
        })
    }

    fn active<'a>(
        store: &'a Store,
        board: &'a Board,
        running: bool,
    ) -> impl Iterator<Item = (usize, Self)> + 'a {
        let live = running && matches!(board.mode, Mode::Running | Mode::Draining);
        let tickets = if live { &board.tickets[..] } else { &[] };
        tickets.iter().enumerate().filter_map(|(i, ticket)| {
            Self::for_ticket(store, &board.ticket_spec(i).id, ticket).map(|watch| (i, watch))
        })
    }

    pub fn occupied(store: &Store, board: &Board, running: bool) -> Vec<Self> {
        Self::active(store, board, running)
            .map(|(_, watch)| watch)
            .collect()
    }

    fn gap(&self, now: u64) -> (Option<u64>, u64) {
        let last = self.latest(now).map(|entry| entry.at);
        let at = last.unwrap_or(self.since);
        (last, if at == 0 { 0 } else { now.saturating_sub(at) })
    }

    pub(super) fn latest(&self, now: u64) -> Option<Activity> {
        // Resumed reviews can reuse a turn number. Bound the observation to
        // this start as well, and reject clocks that would hide a future gap.
        last(&self.records).filter(|a| a.turn == self.turn && (self.since..=now).contains(&a.at))
    }
}

/// Same threshold as quiet() in ui/words.js. An activity gap is not a
/// failure or an approval request. It never informs a scheduling decision.
const QUIET_MS: u64 = 180_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Quiet {
    pub working: usize,
    pub reviewing: usize,
    pub longest_ms: u64,
}

pub fn quiet(active: &[Watch], now: u64) -> Option<Quiet> {
    let mut result = Quiet::default();
    for watch in active {
        let (_, gap) = watch.gap(now);
        if gap <= QUIET_MS {
            continue;
        }
        if watch.review {
            result.reviewing += 1;
        } else {
            result.working += 1;
        }
        result.longest_ms = result.longest_ms.max(gap);
    }
    (result.longest_ms > 0).then_some(result)
}

/// An explicit request for one goal can show who is working on each ticket.
/// Still keep the contents of the activity logs out of the response.
#[derive(Debug, Serialize)]
pub struct Slot<'a> {
    pub ticket: &'a str,
    pub title: &'a str,
    pub executor: &'a str,
    pub reviewing: bool,
    pub started_at: u64,
    pub last_update_at: Option<u64>,
    pub gap_ms: u64,
    pub quiet: bool,
    pub deadline: Option<u64>,
}

pub fn slots<'a>(store: &Store, board: &'a Board, running: bool, now: u64) -> Vec<Slot<'a>> {
    let mut slots: Vec<_> = Watch::active(store, board, running)
        .map(|(i, watch)| {
            let spec = board.ticket_spec(i);
            let deadline = board.tickets[i].deadline;
            let (last_update_at, gap_ms) = watch.gap(now);
            Slot {
                ticket: &spec.id,
                title: &spec.title,
                executor: board.next_executor(i),
                reviewing: watch.review,
                started_at: watch.since,
                last_update_at,
                gap_ms,
                quiet: gap_ms > QUIET_MS,
                deadline: (deadline > 0).then_some(deadline),
            }
        })
        .collect();
    slots.sort_by_key(|slot| std::cmp::Reverse(slot.gap_ms));
    slots
}

const LONGEST: usize = 2_000;

fn file(records: &Path) -> PathBuf {
    beside(records, "activity.jsonl")
}

/// Best effort: a full disk stops the work soon enough, not this.
pub fn note(records: &Path, turn: u32, act: Act, text: &str) {
    let activity = Activity {
        at: now_ms(),
        turn,
        act,
        text: shorten(text.trim(), LONGEST),
    };
    let write = || -> io::Result<()> {
        let mut line = serde_json::to_vec(&activity)?;
        line.push(b'\n');
        if let Some(folder) = records.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = File::options()
            .create(true)
            .append(true)
            .open(file(records))?;
        file.write_all(&line)
    };
    let _ = write();
}

/// Everything one attempt did, oldest first.
pub fn all(records: &Path) -> Vec<Activity> {
    let text = fs::read_to_string(file(records)).unwrap_or_default();
    let parse = |line: &str| serde_json::from_str(line).ok();
    text.lines().filter_map(parse).collect()
}

/// The newest one, without reading the rest: this runs several times a second
/// for every agent at work.
pub fn last(records: &Path) -> Option<Activity> {
    // Room for the longest line even if every character had to be escaped.
    const ENOUGH: u64 = 6 * LONGEST as u64 + 1_000;
    let mut file = File::open(file(records)).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(ENOUGH)))
        .ok()?;
    let mut end = Vec::new();
    file.read_to_end(&mut end).ok()?;
    let lines = end.split(|byte| *byte == b'\n');
    lines
        .rev()
        .find_map(|line| serde_json::from_slice(line).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_use_the_current_turn_of_each_role_and_recheck_live_tails() {
        let root = std::env::temp_dir().join(format!("clock-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let author = Watch {
            records: root.join("a-1"),
            since: 10,
            turn: 2,
            review: false,
        };
        let reviewer = Watch {
            records: root.join("_review_b-1"),
            since: 50,
            turn: 3,
            review: true,
        };
        let write = |watch: &Watch, turn, at| {
            let a = Activity {
                turn,
                at,
                act: Act::Read,
                text: "private".into(),
            };
            fs::write(file(&watch.records), serde_json::to_string(&a).unwrap()).unwrap();
        };
        let slots = [author, reviewer];
        assert!(quiet(&slots, 180_010).is_none());
        assert_eq!(
            quiet(&slots, 180_011),
            Some(Quiet {
                working: 1,
                reviewing: 0,
                longest_ms: 180_001
            })
        );
        // Old activity on the current turn can precede a retry of a review.
        write(&slots[0], 1, 180_040);
        write(&slots[1], 3, 47);
        assert!(slots[1].latest(180_051).is_none());
        assert_eq!(
            quiet(&slots, 180_051),
            Some(Quiet {
                working: 1,
                reviewing: 1,
                longest_ms: 180_041
            })
        );
        write(&slots[0], 2, 179_000);
        write(&slots[1], 3, u64::MAX);
        assert_eq!(
            quiet(&slots, 180_051),
            Some(Quiet {
                working: 0,
                reviewing: 1,
                longest_ms: 180_001
            })
        );
        write(&slots[1], 3, 180_051);
        assert!(quiet(&slots, 180_051).is_none());
        assert!(quiet(&slots, 7).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_newest_line_is_found_behind_a_long_one() {
        let folder = std::env::temp_dir().join(format!("activity-{}", uuid::Uuid::new_v4()));
        let records = folder.join("a.b-1");
        assert_eq!(last(&records), None);
        note(&records, 1, Act::Say, &"\u{1}".repeat(50_000));
        note(&records, 2, Act::Run, " cargo test\n");
        let newest = last(&records).unwrap();
        assert_eq!(
            (newest.turn, newest.act, newest.text.as_str()),
            (2, Act::Run, "cargo test")
        );
        assert_eq!(all(&records).len(), 2);
        fs::remove_dir_all(folder).unwrap();
    }
}
