//! Track one user instruction across many tickets. Like DeskFleet's shared
//! backlog, this separates a queued message from a delivered one. We use
//! only our own journal evidence. Delivery is never a claim of compliance.
mod checks;
use super::super::board::{Board, Note, Phase, Ticket};
use checks::Assessment;
pub use checks::{
    CorrectionProof, Corrections, FollowUp, InstructionCheck, Progress as FollowUpState, Verdict,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Serialize, Debug)]
pub struct Deliveries<'a> {
    pub sequence: u64,
    pub messages: Vec<Message>,
    pub selected: Option<u64>,
    pub text: Option<&'a str>,
    pub recipients: Vec<Recipient<'a>>,
    /// A damaged local file must neither hide delivery history nor make
    /// previous assessments look like uninspected work.
    pub checks_unavailable: bool,
}

#[derive(Serialize, Debug)]
pub struct Message {
    pub id: u64,
    pub everyone: bool,
    pub preview: String,
}

#[derive(Serialize, Debug)]
pub struct Recipient<'a> {
    pub ticket: &'a str,
    pub delivery: Delivery,
    pub blocked: bool,
    pub needs_user: bool,
    pub held: bool,
    pub closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work: Option<Work<'a>>,
}

/// These numbers describe the ticket's checks. They cannot say whether the
/// instruction was followed. Only a person inspecting the patch can say so.
#[derive(Serialize, Debug)]
pub struct Work<'a> {
    pub commit: &'a str,
    pub files: usize,
    pub checks: usize,
    pub passed: usize,
    pub reused: usize,
    pub assessment: Option<Assessment>,
    /// Saving or even integrating a correction never counts as verification.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<checks::Correction<'a>>,
}

impl Work<'_> {
    /// Compare each integration to its own parent. A range from the first
    /// commit to the second would attribute other agents' changes to the fix.
    pub async fn patches(
        &self,
        hub: &super::super::repo::Hub,
        limit: usize,
    ) -> std::io::Result<(String, Option<String>)> {
        let original = hub
            .diff(&format!("{}^", self.commit), self.commit, limit)
            .await?;
        let correction = match self.follow_up.as_ref().and_then(|f| f.commit) {
            Some(commit) => Some(hub.diff(&format!("{commit}^"), commit, limit).await?),
            None => None,
        };
        Ok((original, correction))
    }
}

impl Deliveries<'_> {
    /// Resolve the change through an active instruction, never through a Git
    /// reference supplied by the caller.
    pub fn work(&self, ticket: &str) -> Option<&Work<'_>> {
        self.recipients
            .iter()
            .find(|r| r.ticket == ticket)?
            .work
            .as_ref()
    }
}

#[derive(Serialize, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    Queued,
    Sent,
    Received,
    AtStart,
}

fn standing(ticket: &Ticket, id: u64) -> Option<Delivery> {
    match ticket.first_start {
        Some(start) if start > id => Some(Delivery::AtStart),
        None if ticket.is_unfinished() => Some(Delivery::Queued),
        _ => None,
    }
}

pub(super) fn guidance_ids(board: &Board, ticket: &Ticket) -> Vec<u64> {
    // A single pass over the ticket's notes avoids a quadratic dossier
    // when the user has sent many instructions to everyone.
    let own: HashSet<_> = ticket.words().map(|n| n.id).collect();
    board
        .guidance
        .iter()
        .map(|n| n.id)
        .filter(|&id| own.contains(&id) || standing(ticket, id).is_some())
        .collect()
}

fn status(ticket: &Ticket, id: u64, broadcast: bool) -> Option<Delivery> {
    if let Some(note) = ticket.words().find(|n| n.id == id) {
        return Some(if note.heard {
            Delivery::Received
        } else if note.sent && ticket.phase == Phase::Working {
            Delivery::Sent
        } else {
            Delivery::Queued
        });
    }
    if !broadcast {
        return None;
    }
    // A new author gets the standing guidance with its first prompt. No
    // per-note Heard event exists for those. Tickets finished before the
    // broadcast never get it, even when their title matches a newer ticket.
    standing(ticket, id)
}

fn checked_change<'a>(ticket: &'a Ticket, delivery: &Delivery) -> Option<&'a str> {
    let Phase::Integrated { commit } = &ticket.phase else {
        return None;
    };
    matches!(delivery, Delivery::Received | Delivery::AtStart).then_some(commit)
}

fn integrated<'a>(ticket: &'a Ticket, delivery: &Delivery) -> Option<Work<'a>> {
    let commit = checked_change(ticket, delivery)?;
    let (checks, passed, reused) = test_counts(ticket);
    Some(Work {
        commit,
        files: ticket.evidence.files.len(),
        checks,
        passed,
        reused,
        assessment: None,
        follow_up: None,
    })
}

fn test_counts(ticket: &Ticket) -> (usize, usize, usize) {
    let checks = &ticket.evidence.checks;
    (
        checks.len(),
        checks.iter().filter(|c| c.passed).count(),
        checks.iter().filter(|c| c.known).count(),
    )
}

/// Compute on demand, outside the live goal feed. Return the recipients of
/// one message only, not a messages × tickets matrix. The journal sequence
/// pins each selection. Withdrawing a note must never silently retarget it.
pub fn deliveries(board: &Board, requested: Option<u64>) -> Deliveries<'_> {
    let mut messages = BTreeMap::new();
    let mut add = |note: &Note, everyone: bool| {
        messages.entry(note.id).or_insert_with(|| Message {
            id: note.id,
            everyone,
            preview: note.text.chars().take(96).collect(),
        });
    };
    for note in &board.guidance {
        add(note, true);
    }
    for note in board.tickets.iter().flat_map(Ticket::words) {
        add(note, false);
    }
    let shown = match requested {
        Some(id) => messages.get(&id),
        None => messages.values().next_back(),
    };
    let selected = shown.map(|note| note.id);
    let mut recipients = Vec::new();
    if let Some(message) = shown {
        for (index, ticket) in board.tickets.iter().enumerate() {
            if let Some(delivery) = status(ticket, message.id, message.everyone) {
                recipients.push(Recipient {
                    ticket: &board.ticket_spec(index).id,
                    work: integrated(ticket, &delivery),
                    delivery,
                    blocked: ticket.context_blocked(),
                    needs_user: matches!(ticket.phase, Phase::Asking(_) | Phase::Parked(_)),
                    held: ticket.held,
                    closed: !ticket.is_unfinished(),
                });
            }
        }
    }
    Deliveries {
        sequence: board.sequence,
        checks_unavailable: false,
        messages: messages.into_values().rev().collect(),
        selected,
        text: selected.and_then(|id| board.said(id)),
        recipients,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::{
        board::tests::{board, end, integrate, put, start},
        journal::{Cause, Event, Failure, Next, TurnOutcome},
    };

    fn tell(board: &mut Board, targets: &[&str], text: &str) -> u64 {
        put(
            board,
            Event::Said {
                command: text.into(),
                tickets: targets.iter().map(|id| id.to_string()).collect(),
                text: text.into(),
            },
        )
        .unwrap();
        board.sequence
    }

    #[test]
    fn one_copy_of_each_instruction_and_no_imagined_receipts() {
        let rows = ["finished", "working", "next", "later"].map(|name| (name, &[][..], name));
        let mut board = board(&rows);
        integrate(&mut board, "finished").unwrap();
        let running = start(&mut board, "working");
        let all = tell(&mut board, &[], "Use UTF-8");
        let pair = tell(&mut board, &["working", "next"], "Check each row");
        let waiting = deliveries(&board, None);
        assert_eq!(waiting.messages.len(), 2);
        assert_eq!(waiting.selected, Some(pair));
        assert!(!waiting.messages[0].everyone && waiting.messages[1].everyone);
        assert_eq!(waiting.recipients.len(), 2);
        assert!(waiting
            .recipients
            .iter()
            .all(|r| r.delivery == Delivery::Queued));
        put(
            &mut board,
            Event::Heard {
                step: running,
                notes: vec![all],
            },
        )
        .unwrap();
        start(&mut board, "next");
        let report = deliveries(&board, Some(all));
        assert_eq!(report.text, Some("Use UTF-8"));
        let got: Vec<_> = report
            .recipients
            .iter()
            .map(|r| (r.ticket, &r.delivery))
            .collect();
        assert_eq!(
            got,
            [
                ("working", &Delivery::Received),
                ("next", &Delivery::AtStart),
                ("later", &Delivery::Queued)
            ]
        );
        assert_eq!(
            deliveries(&board, Some(pair)).recipients[1].delivery,
            Delivery::Sent
        );
        put(
            &mut board,
            Event::Unsaid {
                command: "retract".into(),
                note: pair,
            },
        )
        .unwrap();
        let stale = deliveries(&board, Some(pair));
        assert_eq!(stale.messages.len(), 1);
        assert!(stale.selected.is_none() && stale.recipients.is_empty() && stale.text.is_none());
        assert_eq!(deliveries(&board, None).selected, Some(all));
        assert!(!serde_json::to_string(&stale)
            .unwrap()
            .contains("Check each row"));
    }

    #[test]
    fn sending_or_retracting_an_instruction_cannot_release_a_guard_stop() {
        let mut board = board(&[("stop", &[], "a")]);
        let running = start(&mut board, "stop");
        let failure = Failure {
            cause: Cause::ContextBlocked,
            detail: "DO_NOT_REPEAT".into(),
            next: Next::Fresh { hint: None },
            gave_up: true,
        };
        end(&mut board, &running, TurnOutcome::Failed { failure }).unwrap();
        let id = tell(&mut board, &["stop"], "Check the output");
        let report = deliveries(&board, Some(id));
        assert!(report.recipients[0].blocked && report.recipients[0].needs_user);
        assert!(!serde_json::to_string(&report)
            .unwrap()
            .contains("DO_NOT_REPEAT"));
        assert_eq!(report.recipients[0].delivery, Delivery::Queued);
        put(
            &mut board,
            Event::Unsaid {
                command: "retract".into(),
                note: id,
            },
        )
        .unwrap();
        assert!(board.tickets[0].context_blocked());
    }
}
