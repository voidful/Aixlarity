//! A person's assessment of one instruction against one integrated change.
//! As with recap positions, keep it outside both the workspace and the agent
//! inbox. Checking a result must never wake a worker or grant a permission.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};

use serde::{Deserialize, Serialize};

use super::{checked_change, deliveries, status, Board, Deliveries};
use crate::goals::journal::now_ms;
use crate::goals::spec::{valid_ticket_id, MAX_TICKETS};
use crate::goals::store::Store;

const INVALID: &str = "Cannot read the saved instruction checks.";
const STALE: &str =
    "The instruction or integrated change is no longer available. Refresh delivery status.";
const CONFLICT: &str = "This instruction check changed in another window. Refresh delivery status.";
// Even with the longest ticket IDs and 64-character Git object names this
// leaves room for every ticket. Never read arbitrary amounts of local data.
const LIMIT: u64 = 512 * MAX_TICKETS as u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Matches,
    NeedsChanges,
    Clear,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstructionCheck {
    pub note: u64,
    pub ticket: String,
    pub commit: String,
    pub previous: u64,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    pub verdict: Verdict,
    pub revision: u64,
    pub at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    commit: String,
    assessment: Assessment,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    goal: String,
    created: u64,
    note: u64,
    tickets: BTreeMap<String, Entry>,
}

fn name(note: u64) -> String {
    format!("instruction-{note}.json")
}

impl Saved {
    fn load(store: &Store, board: &Board, note: u64, broadcast: bool) -> io::Result<Self> {
        let file = match File::open(store.dir.join(name(note))) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    goal: board.goal.clone(),
                    created: board.created_at,
                    note,
                    tickets: BTreeMap::new(),
                })
            }
            Err(e) => return Err(e),
        };
        let mut data = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut data)?;
        if data.len() as u64 > LIMIT {
            return Err(io::Error::other(INVALID));
        }
        let saved: Self = serde_json::from_slice(&data).map_err(|_| io::Error::other(INVALID))?;
        if saved.goal != board.goal
            || saved.created != board.created_at
            || saved.note != note
            || saved.tickets.len() > MAX_TICKETS
            || saved.tickets.iter().any(|(ticket, entry)| {
                // A copied check can name a valid commit from the same goal
                // even though its author never received this instruction.
                let change = board.position(ticket).and_then(|i| {
                    let recipient = &board.tickets[i];
                    checked_change(recipient, &status(recipient, note, broadcast)?)
                });
                !valid_ticket_id(ticket)
                    || entry.assessment.revision == 0
                    || change != Some(entry.commit.as_str())
            })
        {
            return Err(io::Error::other(INVALID));
        }
        Ok(saved)
    }
}

impl Store {
    /// Summarize explicit concerns when the owner inspects the result. Walk
    /// files that actually exist, never the messages × tickets matrix. A
    /// missing or withdrawn instruction cannot reappear as an open concern.
    pub fn instruction_issues(&self, board: &Board) -> io::Result<BTreeMap<u64, usize>> {
        let broadcast: HashSet<_> = board.guidance.iter().map(|note| note.id).collect();
        let direct: HashSet<_> = board
            .tickets
            .iter()
            .flat_map(|ticket| ticket.words())
            .map(|note| note.id)
            .collect();
        let mut counts = BTreeMap::new();
        for file in fs::read_dir(&self.dir)? {
            let file = file?.file_name();
            let Some(note) = file
                .to_str()
                .and_then(|s| s.strip_prefix("instruction-")?.strip_suffix(".json"))
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|id| broadcast.contains(id) || direct.contains(id))
            else {
                continue;
            };
            let saved = Saved::load(self, board, note, broadcast.contains(&note))?;
            let count = saved
                .tickets
                .values()
                .filter(|e| e.assessment.verdict == Verdict::NeedsChanges)
                .count();
            if count != 0 {
                counts.insert(note, count);
            }
        }
        Ok(counts)
    }

    /// Load only the selected instruction. Withdrawing it immediately hides
    /// all its checks, even if an old window was saving one at that instant.
    pub fn deliveries<'a>(&self, board: &'a Board, note: Option<u64>) -> Deliveries<'a> {
        let mut report = deliveries(board, note);
        if let Some(id) = report.selected {
            let all = board.guidance.iter().any(|n| n.id == id);
            match Saved::load(self, board, id, all) {
                Ok(saved) => {
                    for recipient in &mut report.recipients {
                        if let Some(work) = &mut recipient.work {
                            work.assessment =
                                saved.tickets.get(recipient.ticket).map(|e| e.assessment);
                        }
                    }
                }
                Err(_) => report.checks_unavailable = true,
            }
        }
        report
    }

    /// Compare and replace exactly what was on screen, under a lock shared
    /// by the CLI and all owner windows. A clear keeps its revision, so even
    /// a match followed by a clear cannot revive a stale first click.
    pub fn check_instruction(&self, check: &InstructionCheck) -> io::Result<Assessment> {
        let _lock = crate::locking::update_lock(&self.dir.join("instruction-checks.lock"))?;
        let board = Board::replay(&self.read()?).map_err(io::Error::other)?;
        let stale = || io::Error::other(STALE);
        if board.goal != self.id() {
            return Err(stale());
        }
        let ticket = &board.tickets[board.position(&check.ticket).ok_or_else(stale)?];
        let all = board.guidance.iter().any(|n| n.id == check.note);
        let delivery = status(ticket, check.note, all).ok_or_else(stale)?;
        if checked_change(ticket, &delivery) != Some(check.commit.as_str()) {
            return Err(stale());
        }
        let mut saved = Saved::load(self, &board, check.note, all)?;
        let previous = saved.tickets.get(&check.ticket).map(|e| e.assessment);
        if previous.map_or(0, |a| a.revision) != check.previous {
            return Err(io::Error::other(CONFLICT));
        }
        if previous.map_or(Verdict::Clear, |a| a.verdict) == check.verdict {
            return Err(io::Error::other("This check already has that result."));
        }
        let assessment = Assessment {
            verdict: check.verdict,
            revision: check
                .previous
                .checked_add(1)
                .ok_or_else(|| io::Error::other(INVALID))?,
            at: now_ms(),
        };
        saved.tickets.insert(
            check.ticket.clone(),
            Entry {
                commit: check.commit.clone(),
                assessment,
            },
        );
        self.save_local(&name(check.note), &saved)?;
        Ok(assessment)
    }
}
