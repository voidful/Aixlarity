//! A person's assessment of one instruction against one integrated change.
//! As with recap positions, keep it outside both the workspace and the agent
//! inbox. Checking a result must never wake a worker or grant a permission.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};

use serde::{Deserialize, Serialize};

use super::{checked_change, deliveries, status, Board, Deliveries, Phase};
use crate::goals::journal::now_ms;
use crate::goals::spec::{valid_ticket_id, TicketSpec, MAX_TICKETS};
use crate::goals::store::Store;

const INVALID: &str = "Cannot read the saved instruction checks.";
const STALE: &str =
    "The instruction or integrated change is no longer available. Refresh delivery status.";
const CONFLICT: &str = "This instruction check changed in another window. Refresh delivery status.";
const WRONG_FIX: &str =
    "Check the integrated follow-up and its commit before confirming the correction.";
// Even with the longest ticket IDs and 64-character Git object names this
// leaves room for every ticket. Never read arbitrary amounts of local data.
const LIMIT: u64 = 512 * MAX_TICKETS as u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Matches,
    NeedsChanges,
    Resolved,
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
    pub follow_up: Option<CorrectionProof>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionProof {
    pub id: String,
    pub commit: String,
}

/// The exact assessment the owner was reading when opening a new ticket.
/// No patch, previous command or text from an agent becomes an instruction.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowUp {
    pub note: u64,
    pub ticket: String,
    pub commit: String,
    pub previous: u64,
}

// Ticket positions are append-only, including after removal. Never adopt
// another ticket's history because it happens to use the suggested ID.
// Two 64-bit counters, a position and a suffix up to 5,001 fit 60 bytes.
fn follow_up_id(board: &Board, note: u64, position: usize, revision: u64) -> String {
    let base = format!("follow-{note}-{}-{revision}", position + 1);
    let mut id = base.clone();
    let mut suffix = 1;
    while let Some(i) = board.position(&id) {
        if board.tickets[i].follow_up_of == Some(position) {
            break;
        }
        suffix += 1;
        id = format!("{base}-{suffix}");
    }
    id
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    Available,
    Held,
    Active,
    Integrated,
}

/// Resolve the correction from the checked edit, never from a commit
/// provided by a browser. A manually created ticket can have the same ID.
#[derive(Serialize, Debug)]
pub struct Correction<'a> {
    pub id: String,
    pub state: Progress,
    pub commit: Option<&'a str>,
    pub original: Assessment,
    pub checks: usize,
    pub passed: usize,
    pub reused: usize,
}

fn correction(board: &Board, note: u64, position: usize, original: Assessment) -> Correction<'_> {
    let id = follow_up_id(board, note, position, original.revision);
    let row = board
        .position(&id)
        .map(|i| &board.tickets[i])
        .filter(|t| t.is_wanted());
    let (state, commit) = match row {
        None => (Progress::Available, None),
        Some(t) => match &t.phase {
            Phase::Integrated { commit } => (Progress::Integrated, Some(commit.as_str())),
            _ if t.held => (Progress::Held, None),
            _ => (Progress::Active, None),
        },
    };
    let (checks, passed, reused) = row
        .filter(|_| commit.is_some())
        .map(super::test_counts)
        .unwrap_or_default();
    Correction {
        id,
        state,
        commit,
        original,
        checks,
        passed,
        reused,
    }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resolved: Option<Resolution>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Resolution {
    original: Assessment,
    commit: String,
}

impl Entry {
    fn valid_resolution(&self, board: &Board, note: u64, index: usize) -> bool {
        match (&self.resolved, self.assessment.verdict) {
            (Some(r), Verdict::Resolved) => {
                r.original.verdict == Verdict::NeedsChanges
                    && r.original.revision > 0
                    && r.original.revision.checked_add(1) == Some(self.assessment.revision)
                    && correction(board, note, index, r.original).commit == Some(r.commit.as_str())
            }
            (None, Verdict::Resolved) => false,
            (None, _) => true,
            (Some(_), _) => false,
        }
    }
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
                    if !entry.valid_resolution(board, note, i) {
                        return None;
                    }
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

/// One count per instruction and original ticket. Two different instructions
/// for the same change can have different answers. "Pending" includes a
/// blocked correction, so it says nothing about an agent working right now.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Corrections {
    pub no_ticket: usize,
    pub held: usize,
    pub pending: usize,
    pub ready: usize,
}

impl Corrections {
    pub fn total(self) -> usize {
        self.no_ticket + self.held + self.pending + self.ready
    }
}

impl<'a> std::iter::Sum<&'a Self> for Corrections {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |mut all, row| {
            all.no_ticket += row.no_ticket;
            all.held += row.held;
            all.pending += row.pending;
            all.ready += row.ready;
            all
        })
    }
}

impl Store {
    pub fn instruction_issues(&self, board: &Board) -> io::Result<BTreeMap<u64, usize>> {
        Ok(self
            .instruction_corrections(board)?
            .into_iter()
            .map(|(note, counts)| (note, counts.total()))
            .collect())
    }

    /// Walk the owner's sparse files, never the messages × tickets matrix.
    /// Use the journal to verify every link before counting a correction.
    /// A withdrawn instruction cannot reappear as an open concern.
    pub fn instruction_corrections(&self, board: &Board) -> io::Result<BTreeMap<u64, Corrections>> {
        if board.goal != self.id() {
            return Err(io::Error::other(STALE));
        }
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
            let mut group = Corrections::default();
            for (ticket, entry) in saved.tickets {
                if entry.assessment.verdict != Verdict::NeedsChanges {
                    continue;
                }
                let index = board
                    .position(&ticket)
                    .ok_or_else(|| io::Error::other(INVALID))?;
                match correction(board, note, index, entry.assessment).state {
                    Progress::Available => group.no_ticket += 1,
                    Progress::Held => group.held += 1,
                    Progress::Active => group.pending += 1,
                    Progress::Integrated => group.ready += 1,
                }
            }
            if group.total() != 0 {
                counts.insert(note, group);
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
                        let (Some(work), Some(entry)) =
                            (&mut recipient.work, saved.tickets.get(recipient.ticket))
                        else {
                            continue;
                        };
                        work.assessment = Some(entry.assessment);
                        let original = entry
                            .resolved
                            .as_ref()
                            .map_or(entry.assessment, |r| r.original);
                        if original.verdict == Verdict::NeedsChanges {
                            work.follow_up = board
                                .position(recipient.ticket)
                                .map(|index| correction(board, id, index, original));
                        }
                    }
                }
                Err(_) => report.checks_unavailable = true,
            }
        }
        report
    }

    /// Validate both when the owner submits and when the inbox is drained.
    /// Hold the same lock as check_instruction until the edit is journaled,
    /// so a second window cannot clear the assessment halfway through.
    pub(crate) fn guard_follow_up(
        &self,
        board: &Board,
        from: &FollowUp,
        ticket: &TicketSpec,
    ) -> io::Result<File> {
        let guard = crate::locking::update_lock(&self.dir.join("instruction-checks.lock"))?;
        let stale = || io::Error::other(STALE);
        if board.goal != self.id() {
            return Err(stale());
        }
        let index = board.position(&from.ticket).ok_or_else(stale)?;
        let broadcast = board.guidance.iter().any(|n| n.id == from.note);
        let recipient = &board.tickets[index];
        let delivery = status(recipient, from.note, broadcast).ok_or_else(stale)?;
        if checked_change(recipient, &delivery) != Some(from.commit.as_str()) {
            return Err(stale());
        }
        let saved = Saved::load(self, board, from.note, broadcast)?;
        if !saved.tickets.get(&from.ticket).is_some_and(|e| {
            e.assessment.verdict == Verdict::NeedsChanges && e.assessment.revision == from.previous
        }) {
            return Err(io::Error::other(CONFLICT));
        }
        if ticket.id != follow_up_id(board, from.note, index, from.previous)
            || !ticket.depends_on.contains(&from.ticket)
        {
            return Err(io::Error::other(
                "Keep the follow-up ID and the original ticket as a dependency.",
            ));
        }
        if board
            .position(&ticket.id)
            .is_some_and(|i| board.tickets[i].is_wanted())
        {
            return Err(io::Error::other(
                "That follow-up ID is already in use. Check the ticket list.",
            ));
        }
        Ok(guard)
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
        let index = board.position(&check.ticket).ok_or_else(stale)?;
        let ticket = &board.tickets[index];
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
        if previous.map_or(Verdict::Clear, |a| a.verdict) == check.verdict
            && check.follow_up.is_none()
        {
            return Err(io::Error::other("This check already has that result."));
        }
        let resolved = match (check.verdict, &check.follow_up, previous) {
            (Verdict::Resolved | Verdict::NeedsChanges, Some(proof), Some(original))
                if original.verdict == Verdict::NeedsChanges =>
            {
                let linked = correction(&board, check.note, index, original);
                if linked.id != proof.id || linked.commit != Some(proof.commit.as_str()) {
                    return Err(io::Error::other(WRONG_FIX));
                }
                // A second request for changes advances the revision without
                // ever clearing the warning. Its new ticket has a fresh ID.
                (check.verdict == Verdict::Resolved).then(|| Resolution {
                    original,
                    commit: proof.commit.clone(),
                })
            }
            (Verdict::Resolved, _, _) | (_, Some(_), _) => return Err(io::Error::other(WRONG_FIX)),
            _ => None,
        };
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
                resolved,
            },
        );
        self.save_local(&name(check.note), &saved)?;
        Ok(assessment)
    }
}
