//! Acknowledging a recap is not a goal command. Readers share one small
//! cursor per local goal, never the engine's lock, inbox or permissions.
//! Count events instead of subtracting two board snapshots: a failure and
//! its repair can both happen while nobody is looking.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};

use serde::{Deserialize, Serialize};

use super::journal::{
    Cause, CheckOutcome, Event, MergeOutcome, Record, ReviewOutcome, TurnOutcome,
};
use super::spec::{valid_ticket_id, MAX_TICKETS};
use super::store::Store;

/// The interval (after, through]. Timestamps are labels, never ordering keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Recap {
    pub after: u64,
    pub after_at: Option<u64>,
    pub through: u64,
    pub through_at: u64,
    pub tickets: Vec<TicketRecap>,
}

/// No user messages, tool calls, reviewer text or filenames leave the journal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TicketRecap {
    pub id: String,
    pub integrated: bool,
    /// Author turns, including continuations.
    pub started: u32,
    pub reassigned: u32,
    /// Author submissions. A claim alone does not mean a check passed.
    pub claimed: u32,
    /// Successful checks of the ticket, not individual check commands.
    pub checked: u32,
    pub asked: u32,
    pub review_started: u32,
    /// Review verdicts only. A permission answer is never a peer approval.
    pub approved: u32,
    pub flagged: u32,
    pub confirmed: u32,
    pub rejected: u32,
    pub incomplete: u32,
    /// Failed turns, checks, reviews (including rejections) and merges.
    pub failures: u32,
    pub interrupted: u32,
    /// Subset of interrupted that happened during peer review.
    pub review_interrupted: u32,
}

fn row(tickets: &mut BTreeMap<String, TicketRecap>, id: String) -> io::Result<&mut TicketRecap> {
    if !valid_ticket_id(&id) || (tickets.len() >= MAX_TICKETS && !tickets.contains_key(&id)) {
        return Err(io::Error::other("Invalid ticket list in recap."));
    }
    Ok(tickets.entry(id.clone()).or_insert_with(|| TicketRecap {
        id,
        ..TicketRecap::default()
    }))
}

fn count(tickets: &mut BTreeMap<String, TicketRecap>, event: Event) -> io::Result<()> {
    match event {
        Event::Routed { ticket, .. } => row(tickets, ticket)?.reassigned += 1,
        Event::TurnStarted { step, .. } => row(tickets, step.ticket)?.started += 1,
        Event::TurnEnded { step, outcome, .. } => match outcome {
            TurnOutcome::Asked { .. } => row(tickets, step.ticket)?.asked += 1,
            TurnOutcome::Failed { .. } => row(tickets, step.ticket)?.failures += 1,
            TurnOutcome::Interrupted { .. } => row(tickets, step.ticket)?.interrupted += 1,
            TurnOutcome::Claimed { .. } => row(tickets, step.ticket)?.claimed += 1,
        },
        Event::Checked { step, outcome, .. } => match outcome {
            CheckOutcome::Passed { .. } => row(tickets, step.ticket)?.checked += 1,
            CheckOutcome::Failed { .. } => row(tickets, step.ticket)?.failures += 1,
        },
        Event::ReviewStarted { step, .. } => row(tickets, step.ticket)?.review_started += 1,
        Event::ReviewEnded { step, outcome, .. } => {
            let item = row(tickets, step.ticket)?;
            match outcome {
                ReviewOutcome::Approved { .. } => item.approved += 1,
                ReviewOutcome::Flagged { .. } => item.flagged += 1,
                ReviewOutcome::Interrupted => {
                    item.interrupted += 1;
                    item.review_interrupted += 1;
                }
                ReviewOutcome::Failed { failure } => {
                    item.failures += 1;
                    if failure.cause == Cause::ReviewRejected {
                        item.rejected += 1;
                    } else {
                        item.incomplete += 1;
                    }
                }
            }
        }
        Event::ReviewConfirmed { ticket, .. } => row(tickets, ticket)?.confirmed += 1,
        Event::Merged { step, outcome, .. } => match outcome {
            MergeOutcome::Integrated { .. } => row(tickets, step.ticket)?.integrated = true,
            MergeOutcome::Failed { .. } => row(tickets, step.ticket)?.failures += 1,
        },
        _ => {}
    }
    Ok(())
}

/// Point to the beginning of the last acknowledged line. Read that line
/// again to verify the offset and obtain its timestamp, then stream only the
/// new records. Sequence zero means that there is no cursor file yet.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    seq: u64,
    offset: u64,
}

const INVALID: &str = "Cannot read the saved position for this goal.";
const BOUND: &str = "The recap must end at an existing, complete goal record.";

impl Cursor {
    fn load(store: &Store) -> io::Result<Self> {
        let file = match File::open(store.dir.join("seen.json")) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        if file.metadata()?.len() > 128 {
            return Err(io::Error::other(INVALID));
        }
        let cursor: Self = serde_json::from_reader(file).map_err(|_| io::Error::other(INVALID))?;
        if cursor.seq == 0 {
            return Err(io::Error::other(INVALID));
        }
        Ok(cursor)
    }

    fn save(self, store: &Store) -> io::Result<()> {
        let temp = store.dir.join(format!("seen-{}.tmp", uuid::Uuid::new_v4()));
        let mut file = File::create_new(&temp)?;
        let replace = || -> io::Result<()> {
            writeln!(file, "{}", serde_json::to_string(&self)?)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, store.dir.join("seen.json"))?;
            #[cfg(unix)]
            File::open(&store.dir)?.sync_all()?;
            Ok(())
        };
        let result = replace();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    /// A reader can request an old view even after another window moved the
    /// cursor past it. Return an empty interval at that view, never newer data.
    fn scan(self, file: &mut File, through: u64, summarize: bool) -> io::Result<(Recap, Self)> {
        if through == 0 {
            return Err(io::Error::other(BOUND));
        }
        // Even a stale view must not mistake a corrupt, future cursor for a
        // legitimate acknowledgment from another window.
        if self.seq > through {
            self.scan(file, self.seq, false)?;
        }
        let after = self.seq.min(through);
        let start = if self.seq > through {
            Self::default()
        } else {
            self
        };
        let mut offset = start.offset;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(offset))?;
        let mut reader = BufReader::new(file.take(len.saturating_sub(offset)));
        let mut line = Vec::new();
        let mut tickets = BTreeMap::new();
        let mut after_at = None;
        let mut through_at = 0;
        for seq in start.seq.max(1)..=through {
            line.clear();
            let size = reader.read_until(b'\n', &mut line)?;
            if line.last() != Some(&b'\n') {
                return Err(io::Error::other(BOUND));
            }
            let record: Record =
                serde_json::from_slice(&line).map_err(|_| io::Error::other(BOUND))?;
            if record.seq != seq || (seq == 1) != matches!(record.event, Event::Created { .. }) {
                return Err(io::Error::other(BOUND));
            }
            if seq == after {
                after_at = Some(record.at);
            }
            if seq == through {
                through_at = record.at;
            } else {
                offset += size as u64;
            }
            if summarize && seq > after {
                count(&mut tickets, record.event)?;
            }
        }
        Ok((
            Recap {
                after,
                after_at,
                through,
                through_at,
                tickets: tickets.into_values().collect(),
            },
            Self {
                seq: through,
                offset,
            },
        ))
    }
}

impl Store {
    /// A hint for returning owners. The recap still verifies the journal
    /// before showing or moving the position, even if this hint is absent.
    pub fn last_seen(&self) -> Option<u64> {
        Cursor::load(self).ok().map(|cursor| cursor.seq)
    }

    /// Read through the sequence on screen without changing what is seen.
    pub fn recap(&self, through: u64) -> Result<Recap, String> {
        let window = || -> io::Result<Recap> {
            let cursor = Cursor::load(self)?;
            let (recap, _) = cursor.scan(&mut File::open(self.journal())?, through, true)?;
            Ok(recap)
        };
        window().map_err(|e| e.to_string())
    }

    /// Acknowledge precisely the displayed sequence, never the current end
    /// of the file. An older window cannot roll back another window's cursor.
    pub fn mark_seen(&self, through: u64) -> Result<u64, String> {
        let mark = || -> io::Result<u64> {
            // Lock the stable sibling, not the file replaced by rename.
            let lock = File::options()
                .write(true)
                .create(true)
                .truncate(false)
                .open(self.dir.join("seen.lock"))?;
            lock.lock()?;
            let cursor = Cursor::load(self)?;
            let mut file = File::options()
                .read(true)
                .write(true)
                .open(self.journal())?;
            let (_, next) = cursor.scan(&mut file, through, false)?;
            if next.seq > cursor.seq {
                // A durable cursor must not outlive an unsynced journal tail.
                file.sync_data()?;
                next.save(self)?;
            }
            Ok(cursor.seq.max(through))
        };
        mark().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests;
