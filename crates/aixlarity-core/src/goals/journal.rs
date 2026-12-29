//! The goal's memory: one JSON object per line, only ever appended.
//!
//! State is never saved, only the events it follows from. That makes a crash
//! boring: whatever reached the file happened, whatever did not is done again.
//! It also gives an audit trail for free.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::remarks::Remarks;
use super::spec::{Edit, GoalSpec, Reviewer, TicketSpec};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub seq: u64,
    /// Milliseconds since 1970.
    pub at: u64,
    pub event: Event,
}

/// One turn of one try of one ticket. Results carry it, and results whose step
/// is no longer current are thrown away: a worker that lost its lease cannot
/// overwrite the work of the one that replaced it.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub ticket: String,
    /// Counts fresh starts, each with its own directory and session.
    pub attempt: u32,
    /// Counts messages to the same session within one attempt.
    pub turn: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Created {
        goal: String,
        workspace: String,
        spec: Box<GoalSpec>,
        /// Commit that holds the project as it was, uncommitted work included.
        base: String,
        /// Untracked files that went into `base`.
        untracked: Vec<String>,
        /// Files kept out of `base`, with the reason.
        left_out: Vec<String>,
        /// Submodules whose files agents get, to read and to build.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        submodules: Vec<String>,
        /// Every `AGENTS.md` in `base`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rules: Vec<String>,
    },
    /// A process took the goal over. Nobody worked on it since the event before,
    /// be it for a second or a weekend.
    Opened,
    Mode {
        mode: Mode,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
    TurnStarted {
        step: Step,
        /// Integrated state this attempt started from.
        base: String,
        session: String,
        deadline: u64,
        /// The most this turn may cost.
        reserved_usd: f64,
    },
    TurnEnded {
        step: Step,
        #[serde(default, skip_serializing_if = "super::models::Readings::empty")]
        models: super::models::Readings,
        outcome: TurnOutcome,
        /// Cost of the whole session so far, not of this turn alone.
        session_usd: f64,
        /// The program was cut off before it could report a cost, so the
        /// ceiling was counted instead.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        estimated: bool,
    },
    /// The agent has read what the user told it: numbers of those records.
    Heard {
        step: Step,
        notes: Vec<u64>,
    },
    /// The system ran the ticket's checks on the proposal alone.
    Checked {
        step: Step,
        outcome: CheckOutcome,
        evidence: Evidence,
    },
    /// A fresh session examines one checked commit. Never resume the author's
    /// session or use its cumulative bill for an independent review.
    ReviewStarted {
        step: Step,
        commit: String,
        reviewer: Reviewer,
        reserved_usd: f64,
        deadline: u64,
    },
    ReviewEnded {
        step: Step,
        #[serde(default, skip_serializing_if = "super::models::Readings::empty")]
        models: super::models::Readings,
        commit: String,
        outcome: ReviewOutcome,
        usd: f64,
        estimated: bool,
    },
    /// A person's decision is bound to the exact immutable change and to
    /// one review, including after a restart or a repeated check.
    ReviewConfirmed {
        command: String,
        ticket: String,
        commit: String,
        review: u64,
    },
    /// The system tried the proposal on top of everything integrated so far.
    Merged {
        step: Step,
        outcome: MergeOutcome,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        checks: Vec<CheckResult>,
    },
    /// The user answered a request.
    Answered {
        command: String,
        ticket: String,
        call: String,
        allowed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// The user sent tickets back to work.
    Retried {
        command: String,
        tickets: Vec<String>,
        /// A new agent on the newest code, whatever the last one was doing. If
        /// not set, tickets that ran out of tries go on where they stopped.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fresh: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// The user wants the same files judged once more, for example because a
    /// program was missing. No agent has to work for that.
    Rechecked {
        command: String,
        tickets: Vec<String>,
    },
    /// The user changed the list of tickets.
    Edited {
        command: String,
        edit: Box<Edit>,
    },
    /// A planner cannot trigger this with an ordinary Edit.
    RevisedAndRestarted {
        command: String,
        ticket: Box<TicketSpec>,
    },
    /// The user told the agents of some tickets something. No names: everyone,
    /// also those who start later.
    Said {
        command: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tickets: Vec<String>,
        text: String,
    },
    /// The user took back what they said with this record.
    Unsaid {
        command: String,
        note: u64,
    },
    /// The agent had handed in its work before it knew what the user said, so it
    /// goes on.
    Reopened {
        step: Step,
        message: String,
    },
    /// The user wants tickets left alone, or lets them go on.
    Held {
        command: String,
        tickets: Vec<String>,
        on: bool,
    },
    /// The user wants tickets done before others, or no longer.
    First {
        command: String,
        tickets: Vec<String>,
        on: bool,
    },
    /// The user asked for work in their own words.
    Requested {
        command: String,
        text: String,
        /// Tickets the words refer to.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        about: Vec<String>,
    },
    /// An agent reads the project to cut the request into tickets.
    PlanStarted {
        session: String,
        deadline: u64,
        reserved_usd: f64,
    },
    PlanEnded {
        outcome: PlanOutcome,
        session_usd: f64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        estimated: bool,
    },
    /// The user took the suggested tickets, or put the request away.
    Decided {
        command: String,
        accepted: bool,
    },
    /// Something had changed by the time this command could be obeyed.
    Refused {
        command: String,
        why: String,
    },
    Quotas {
        command: String,
        quotas: super::spec::Quotas,
    },
    Routed {
        ticket: String,
        executor: String,
    },
    Availability {
        executor: String,
        window: super::allocation::Window,
    },
    Budget {
        command: String,
        usd: f64,
    },
    /// How many agents may work at the same time from now on.
    Workers {
        command: String,
        count: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exactly: bool,
    },
    /// Nobody goes by this finding any more.
    Forgotten {
        command: String,
        finding: usize,
    },
    /// The agent's service asked us to wait, for example at a usage limit.
    UsageLimit {
        until: u64,
        reason: String,
        /// Whose service, if not that of the goal's own agents.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        executor: Option<String>,
    },
    /// The result was written to the user's project.
    Accepted {
        /// The project right before writing.
        before: String,
        /// The project right after writing.
        after: String,
        files: usize,
    },
    /// The user took the result back out of the project.
    Undone {
        files: usize,
    },
    /// The result was sent to the project's `origin`.
    Published {
        published: Published,
    },
}

/// The result as a branch on the other side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Published {
    pub branch: String,
    pub commit: String,
    /// Where the other side offers to open a pull request.
    pub page: Option<String>,
    /// What was integrated then.
    pub head: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Created, not confirmed by the user yet.
    Draft,
    Running,
    /// Finish what was started, start no new tickets.
    Draining,
    /// Working agents were interrupted; their sessions and files are kept.
    Paused,
    /// Everything was killed at once.
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum TurnOutcome {
    /// The agent says it is done. Nothing has been checked yet.
    Claimed {
        summary: String,
        /// The part of the summary that concerns other agents.
        #[serde(default, skip_serializing_if = "Remarks::is_empty")]
        remarks: Remarks,
    },
    Asked {
        ask: Ask,
    },
    /// Cut off for a reason that is not the ticket's fault.
    Interrupted {
        next: Next,
        /// For the user. Empty if it was their own wish, or the program ended.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        why: String,
    },
    Failed {
        failure: Failure,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum ReviewOutcome {
    Approved { reason: String },
    Flagged { reason: String },
    Failed { failure: Failure },
    Interrupted,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum CheckOutcome {
    Passed {
        commit: String,
        /// The integrated work it was judged on, if its agent began without
        /// something that the ticket relies on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        onto: Option<String>,
    },
    Failed {
        failure: Failure,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum MergeOutcome {
    Integrated { commit: String },
    Failed { failure: Failure },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum PlanOutcome {
    Ready {
        edit: Edit,
        /// What the user should know: assumptions, open questions.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    Failed {
        why: String,
    },
}

/// What went wrong, and what the system decided to do about it. The decision is
/// recorded with the fact so that replaying never decides anew.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    pub cause: Cause,
    pub detail: String,
    pub next: Next,
    /// Out of tries: `next` happens only if the user wants it to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gave_up: bool,
}

/// For people: what happened, then the details.
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = self.cause.describe();
        match self.detail.trim() {
            "" => write!(f, "{what}"),
            detail => write!(f, "{what}\n{detail}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// The agent program ended without a usable result.
    Crashed,
    TimedOut,
    OverBudget,
    /// It said it was done but changed nothing.
    NoChanges,
    OutOfScope,
    ChecksFailed,
    ReviewRejected,
    ReviewIncomplete,
    ModelMismatch,
    ContextBlocked,
    Integrity,
    /// Clashes with something integrated in the meantime.
    Conflict,
    /// Fine alone, broken together with the newer work.
    BrokenTogether,
    /// A program that its checks need is not here, so nobody began.
    NoProgram,
}

impl Cause {
    /// Fits one ticket and several.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Crashed => "the agent stopped without a result",
            Self::TimedOut => "ran out of time",
            Self::OverBudget => "reached the cost limit",
            Self::NoChanges => "said it was done, but nothing changed",
            Self::OutOfScope => "changed files outside the scope",
            Self::ChecksFailed => "the checks failed",
            Self::ContextBlocked => "the handoff was blocked and needs your attention",
            Self::ModelMismatch => "the agent reported an unexpected model",
            Self::Integrity => "the integrity check found a risk that needs your confirmation",
            Self::ReviewRejected => "the reviewer requested changes",
            Self::ReviewIncomplete => "peer review needs your attention",
            Self::Conflict => "ran into a conflict with newer work",
            Self::BrokenTogether => "passed alone but failed together with newer work",
            Self::NoProgram => {
                "cannot be judged, because its checks need a program that is not here"
            }
        }
    }

    /// The agent had come to an end and had its say.
    pub fn follows_a_claim(self) -> bool {
        !matches!(
            self,
            Self::Crashed
                | Self::TimedOut
                | Self::OverBudget
                | Self::NoProgram
                | Self::ContextBlocked
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Next {
    /// New directory from the latest integrated state, new session. `hint` is
    /// what the earlier try taught us.
    Fresh {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hint: Option<String>,
    },
    /// Same session, same files.
    Continue {
        message: String,
        /// Set when the files were moved onto newer integrated work.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<String>,
        /// They are moved there right before the turn begins, and this is what
        /// they will be then.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tree: Option<String>,
    },
    /// Resume the one call that was waiting for the user.
    Decide {
        call: String,
        allowed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
}

/// A high-impact action an agent wants to take.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// The agent's own id for the call, so the answer reaches exactly that one.
    pub call: String,
    pub tool: String,
    /// The full command, because approving a shortened one is not approval.
    pub action: String,
    /// Requests with the same cause are shown together.
    pub cause: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit: Option<crate::oversight::Audit>,
    pub files: Vec<String>,
    /// Protected files the agent changed; the originals were used instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restored: Vec<String>,
    /// Git-ignored output that is not part of the proposal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckResult>,
    /// The files, as a git tree, if the checks failed on them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    pub name: String,
    pub passed: bool,
    /// It had passed on exactly these files before and was not run again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub known: bool,
    pub seconds: f64,
    /// The end of the output, where test runners put the summary.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
    /// If it failed: how it went without the agent's change, if that says anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without: Option<Without>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Without {
    Passed,
    /// It failed with the same words, so it does not see the change.
    Same,
}

impl Event {
    /// Events the user must never lose, even if the machine loses power.
    fn must_survive_power_loss(&self) -> bool {
        matches!(
            self,
            Self::Created { .. }
                | Self::Merged { .. }
                | Self::Answered { .. }
                | Self::Edited { .. }
                | Self::RevisedAndRestarted { .. }
                | Self::Said { .. }
                | Self::Unsaid { .. }
                | Self::Requested { .. }
                | Self::PlanEnded { .. }
                | Self::Decided { .. }
                | Self::Accepted { .. }
                | Self::Undone { .. }
                | Self::Published { .. }
        )
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

/// The only writer. Whoever holds the goal's lock owns it.
#[derive(Debug)]
pub struct Journal {
    file: File,
    next_seq: u64,
    /// Off in tests that write thousands of records.
    sync: bool,
}

impl Journal {
    /// Open for writing and return what is already there. A half-written last
    /// line is what a crash leaves behind, so it is cut off.
    pub fn open(path: &Path) -> io::Result<(Self, Vec<Record>)> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let (records, valid_bytes) = parse(&mut file, 0, 1)?;
        file.set_len(valid_bytes)?;
        file.seek(SeekFrom::End(0))?;
        let next_seq = records.last().map_or(1, |record| record.seq + 1);
        Ok((
            Self {
                file,
                next_seq,
                sync: true,
            },
            records,
        ))
    }

    /// Read without writing; for other processes while an engine is running.
    pub fn read(path: &Path) -> io::Result<Vec<Record>> {
        Ok(parse(&mut File::open(path)?, 0, 1)?.0)
    }

    pub fn without_sync(mut self) -> Self {
        self.sync = false;
        self
    }

    /// Number and date an event without storing it, so the caller can check
    /// that it makes sense first. A stored event that does not would make the
    /// goal unreadable for good.
    pub fn draft(&self, event: Event) -> Record {
        Record {
            seq: self.next_seq,
            at: now_ms(),
            event,
        }
    }

    pub fn write(&mut self, record: &Record) -> io::Result<()> {
        assert_eq!(
            record.seq, self.next_seq,
            "records must be written in order"
        );
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        // One write call, so a reader sees either no line or all of it.
        self.file.write_all(&line)?;
        if self.sync && record.event.must_survive_power_loss() {
            self.file.sync_data()?;
        }
        self.next_seq += 1;
        Ok(())
    }

    #[cfg(test)]
    pub fn append(&mut self, event: Event) -> io::Result<Record> {
        let record = self.draft(event);
        self.write(&record)?;
        Ok(record)
    }
}

/// Reads a journal as it grows, whoever writes it.
#[derive(Debug)]
pub struct Tail {
    file: File,
    read_bytes: u64,
    next_seq: u64,
}

impl Tail {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            file: File::open(path)?,
            read_bytes: 0,
            next_seq: 1,
        })
    }

    /// Everything written since the last call.
    pub fn read(&mut self) -> io::Result<Vec<Record>> {
        let (records, end) = parse(&mut self.file, self.read_bytes, self.next_seq)?;
        self.read_bytes = end;
        self.next_seq += records.len() as u64;
        Ok(records)
    }
}

/// Read complete lines from position `start`, where record `first` is expected.
/// Returns the records and the position after the last of them.
fn parse(file: &mut File, start: u64, first: u64) -> io::Result<(Vec<Record>, u64)> {
    file.seek(SeekFrom::Start(start))?;
    let mut reader = BufReader::new(file);
    let mut records: Vec<Record> = Vec::new();
    let mut valid_bytes = start;
    let mut line = Vec::new();
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line)?;
        // Without a newline the line is still being written, or never will be.
        if length == 0 || line.last() != Some(&b'\n') {
            return Ok((records, valid_bytes));
        }
        let expected = first + records.len() as u64;
        match serde_json::from_slice::<Record>(&line) {
            Ok(record) if record.seq == expected => records.push(record),
            // Damage in the middle is not something a crash of ours causes.
            // Guessing here could integrate a ticket twice.
            Ok(record) => {
                return Err(damaged(format!(
                    "expected record {expected}, found {}",
                    record.seq
                )))
            }
            // Whole, and yet not for us: a later version has something to say that we
            // do not know. What one version writes, all later ones have to read.
            Err(error) if serde_json::from_slice::<Value>(&line).is_ok_and(|it| it.is_object()) => {
                return Err(io::Error::other(format!(
                    "a newer version of Aixlarity made this goal. To open it, update this one (record {expected}: {error})"
                )))
            }
            Err(error) => return Err(damaged(format!("record {expected}: {error}"))),
        }
        valid_bytes += length as u64;
    }
}

fn damaged(detail: String) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the goal's journal is damaged: {detail}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_file(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("aixlarity-{label}-{}", uuid::Uuid::new_v4()))
    }

    fn mode(mode: Mode) -> Event {
        Event::Mode {
            mode,
            reason: None,
            command: None,
        }
    }

    #[test]
    fn survives_being_cut_off_in_the_middle_of_a_line() {
        let path = temp_file("journal");
        {
            let (mut journal, _) = Journal::open(&path).unwrap();
            journal.append(mode(Mode::Running)).unwrap();
            journal.append(mode(Mode::Paused)).unwrap();
        }
        let whole = std::fs::read(&path).unwrap();
        // Every possible cut keeps a clean prefix and stays writable.
        let first_line = whole.iter().position(|&byte| byte == b'\n').unwrap() + 1;
        for cut in 0..whole.len() {
            std::fs::write(&path, &whole[..cut]).unwrap();
            let kept = usize::from(cut >= first_line);
            assert_eq!(Journal::read(&path).unwrap().len(), kept, "cut at {cut}");
            let (mut journal, records) = Journal::open(&path).unwrap();
            assert_eq!(records.len(), kept);
            let record = journal.append(mode(Mode::Stopped)).unwrap();
            assert_eq!(record.seq, kept as u64 + 1);
            assert_eq!(Journal::read(&path).unwrap().len(), kept + 1);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn refuses_to_guess_when_the_middle_is_damaged() {
        let path = temp_file("journal");
        {
            let (mut journal, _) = Journal::open(&path).unwrap();
            for _ in 0..3 {
                journal.append(mode(Mode::Running)).unwrap();
            }
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        std::fs::write(&path, format!("{}\n{}\n", lines[0], lines[2])).unwrap();
        assert!(Journal::open(&path).is_err(), "a record is missing");
        std::fs::write(&path, format!("{}\nnot json\n{}\n", lines[0], lines[2])).unwrap();
        assert!(Journal::open(&path).is_err(), "a record is unreadable");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn says_when_only_a_newer_version_can_read_it() {
        let path = temp_file("journal");
        Journal::open(&path)
            .unwrap()
            .0
            .append(mode(Mode::Running))
            .unwrap();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text += "{\"seq\":2,\"at\":1,\"event\":\"dreamed\"}\n";
        std::fs::write(&path, &text).unwrap();
        let error = Journal::read(&path).unwrap_err().to_string();
        assert!(error.contains("a newer version of Aixlarity"), "{error}");
        // And leaves it as it is, for that version.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        std::fs::remove_file(&path).unwrap();
    }
}
