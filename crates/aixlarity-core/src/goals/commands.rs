//! What the user can tell a goal while it runs.
//!
//! Commands travel as files ([`super::store`]), so the goal may look different by
//! the time one arrives. What still fits is decided here, by the same rules for
//! the process that sends a command, which can tell the user at once, and for the
//! engine that obeys it.

use serde::{Deserialize, Serialize};

use super::board::{Board, Phase, Planning, Request, Ticket};
use super::journal::{Event, Mode};
use super::spec::{Edit, TicketSpec, MAX_WORKERS};
use super::store::Store;
use super::view::FollowUp;

/// Agents at work get this next to a tool result, where Claude Code cuts off
/// more than 10,000 characters. Longer texts belong into a file of the project.
const LONGEST_TEXT: usize = 8_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Command {
    /// Yes or no to the one call a ticket waits for.
    Answer {
        ticket: String,
        call: String,
        allowed: bool,
        #[serde(default)]
        note: Option<String>,
    },
    /// Accept one inspected change. There is no wildcard or group approval.
    ConfirmReview {
        ticket: String,
        commit: String,
        review: u64,
    },
    /// Send tickets back to work.
    Retry {
        tickets: Vec<String>,
        /// With a new agent that knows nothing of the last one's work. If not
        /// set, tickets that ran out of tries go on where they stopped.
        #[serde(default)]
        fresh: bool,
        #[serde(default)]
        note: Option<String>,
    },
    /// Repeat checks on the same files, including peer review if enabled.
    Recheck {
        tickets: Vec<String>,
    },
    /// Tell the agents of these tickets something. No names: everyone, also
    /// those who start later.
    Say {
        #[serde(default)]
        tickets: Vec<String>,
        text: String,
    },
    /// Take back what was said, by the number of its record.
    Unsay {
        note: u64,
    },
    /// Nobody should go by this finding of an agent any more.
    Forget {
        finding: usize,
    },
    /// Add, change or remove tickets.
    Edit {
        edit: Box<Edit>,
    },
    /// Add exactly one ticket on hold, tied to an owner-reviewed change.
    FollowUp {
        from: FollowUp,
        ticket: Box<TicketSpec>,
    },
    /// Leave tickets alone, or let them go on.
    Hold {
        tickets: Vec<String>,
        on: bool,
    },
    /// Do tickets before others, or no longer.
    First {
        tickets: Vec<String>,
        on: bool,
    },
    /// Have an agent turn these words into tickets. If tickets are suggested
    /// already, the words say what should be different about them.
    Request {
        text: String,
        /// Tickets the words refer to.
        #[serde(default)]
        about: Vec<String>,
    },
    /// Take the tickets that came of a request.
    Adopt,
    /// Put a request away, whatever came of it. If it was about a suggestion,
    /// that one is there again.
    Dismiss,
    Mode {
        mode: Mode,
    },
    /// Stop taking work in this run only. A command can outlive its sender
    /// in the inbox, so the engine checks it again while holding the lock.
    /// This variant can never start work, approve a tool or name a ticket.
    PauseRun {
        created_at: u64,
        control_sequence: u64,
        expires_at: u64,
        drain: bool,
    },
    Quotas {
        quotas: super::spec::Quotas,
    },
    /// What the editor saw before the first keystroke. Compare the limits,
    /// not the journal cursor: ordinary agent progress need not block an edit.
    AdjustQuotas {
        previous: super::spec::Quotas,
        quotas: super::spec::Quotas,
    },
    Budget {
        usd: f64,
    },
    /// The most agents that may work at the same time.
    Workers {
        count: usize,
        /// Always this many, however it goes.
        #[serde(default)]
        exactly: bool,
    },
}

impl Command {
    /// A follow-up is the only command that also depends on a private
    /// assessment outside the journal. Resolve it to an ordinary edit so
    /// that the assessment itself is never copied into the event stream.
    pub(super) fn prepare(
        self,
        store: &Store,
        board: &Board,
    ) -> Result<(Self, Option<std::fs::File>), String> {
        if let Self::FollowUp { from, ticket } = self {
            let guard = store
                .guard_follow_up(board, &from, &ticket)
                .map_err(|e| e.to_string())?;
            let edit = Edit {
                add: vec![*ticket],
                follow_up_of: Some(from.ticket),
                ..Edit::default()
            };
            let command = Self::Edit {
                edit: Box::new(edit),
            }
            .fit(board)?;
            Ok((command, Some(guard)))
        } else if matches!(&self, Self::Edit { edit } if edit.follow_up_of.is_some()) {
            // A client-supplied edit must not manufacture a link to a
            // private check, even if it guessed an existing follow-up ID.
            Err("Use the follow-up command to link a correction.".into())
        } else {
            Ok((self.fit(board)?, None))
        }
    }

    /// The command as far as it still makes sense. Of many tickets some may be
    /// finished by now, and that is no reason to leave the others alone. The
    /// error says why nothing is left of it.
    pub fn fit(mut self, board: &Board) -> Result<Self, String> {
        let is_work = !matches!(
            self,
            Self::Dismiss
                | Self::Mode { .. }
                | Self::Budget { .. }
                | Self::Quotas { .. }
                | Self::AdjustQuotas { .. }
                | Self::Workers { .. }
        );
        if is_work && board.accepted.is_some() {
            return Err(
                "the result is in your project already. Take it out again first, or make a new \
                 goal"
                    .to_string(),
            );
        }
        match &mut self {
            Self::Answer { ticket, call, .. } => {
                let index = board.unfinished(ticket)?;
                match &board.tickets[index].phase {
                    Phase::Asking(ask) if ask.call == *call => {}
                    _ => return Err(format!("'{ticket}' does not wait for this answer any more")),
                }
            }
            Self::ConfirmReview {
                ticket,
                commit,
                review,
            } => {
                board.confirmable(ticket, commit, *review)?;
            }
            Self::Retry { tickets, fresh, .. } => {
                let fresh = *fresh;
                keep(board, tickets, |name, ticket| match ticket.phase {
                    _ if fresh && ticket.attempt > 0 => Ok(()),
                    _ if fresh => Err(format!("nobody has started on '{name}' yet")),
                    Phase::Parked(_) => Ok(()),
                    _ => Err(format!("'{name}' does not wait for another try")),
                })?;
            }
            Self::Recheck { tickets } => {
                keep(board, tickets, |name, ticket| {
                    match ticket.can_be_judged_again() {
                        true => Ok(()),
                        false => Err(format!("'{name}' has nothing that could be checked again")),
                    }
                })?;
            }
            Self::Say { tickets, text } => {
                *text = checked(text)?;
                if !tickets.is_empty() {
                    keep(board, tickets, |_, _| Ok(()))?;
                }
            }
            Self::Unsay { note } => {
                if board.said(*note).is_none() {
                    return Err("that was taken back already".to_string());
                }
            }
            Self::Forget { finding } => {
                let known = board.findings.iter().find(|known| known.id == *finding);
                if known.is_none_or(|known| known.forgotten) {
                    return Err("there is no such finding".to_string());
                }
            }
            Self::Hold { tickets, .. } | Self::First { tickets, .. } => {
                keep(board, tickets, |_, _| Ok(()))?;
            }
            Self::Edit { edit } => {
                if !edit.remove.is_empty() {
                    let mut left = std::mem::take(&mut edit.remove);
                    let result = keep(board, &mut left, |_, _| Ok(()));
                    if edit.as_ref() == &Edit::default() {
                        result?;
                    }
                    edit.remove = left;
                }
                if edit.as_ref() == &Edit::default() {
                    return Err("nothing is different".to_string());
                }
                board.with(edit)?;
            }
            Self::FollowUp { .. } => {
                return Err("Refresh delivery status before adding a follow-up.".into())
            }
            Self::Request { text, about } => {
                *text = checked(text)?;
                let last = board.request.as_ref();
                if last.is_some_and(Request::is_busy) {
                    return Err("an agent is still working on your last request".to_string());
                }
                let suggested = last.and_then(Request::suggestion);
                about.retain(|name| {
                    let is_new = |edit: &Edit| edit.add.iter().any(|ticket| ticket.id == *name);
                    board.position(name).is_some() || suggested.is_some_and(is_new)
                });
            }
            Self::Adopt => match suggestion(board) {
                Some(edit) => drop(board.with(edit)?),
                None => return Err("there are no suggested tickets".to_string()),
            },
            Self::Dismiss => {
                if board.request.is_none() {
                    return Err("there is no request to put away".to_string());
                }
            }
            Self::PauseRun {
                created_at,
                control_sequence,
                expires_at,
                drain,
            } => {
                if *created_at != board.created_at
                    || *control_sequence != board.control_sequence
                    || *expires_at <= super::journal::now_ms() / 1000
                    || board.is_done()
                    || !(board.mode == Mode::Running || !*drain && board.mode == Mode::Draining)
                {
                    return Err("the pause request has expired or this run has changed".into());
                }
                // Apply ordinary mode checks as well, including unfinished
                // work for a drain. A later engine will see a new Opened.
                return Self::Mode {
                    mode: if *drain { Mode::Draining } else { Mode::Paused },
                }
                .fit(board);
            }
            Self::Mode { mode } => {
                match (board.mode, *mode) {
                    (_, Mode::Draft) => {
                        return Err("what has started cannot become a draft again".to_string());
                    }
                    (_, Mode::Running) => {}
                    (Mode::Draft, _) => return Err("the goal has not started yet".to_string()),
                    _ => {}
                }
                let starts = matches!(mode, Mode::Running | Mode::Draining);
                if starts && board.tickets.iter().all(|ticket| !ticket.is_unfinished()) {
                    return Err("there is no ticket left to work on".to_string());
                }
            }
            Self::AdjustQuotas { previous, quotas } => {
                if *previous != board.spec.limits.quotas {
                    return Err(
                        "The provider limits changed. Compare them again before applying.".into(),
                    );
                }
                // This check runs again under the engine lock. Keep the
                // original journal event format and all ordinary validation.
                return Self::Quotas {
                    quotas: std::mem::take(quotas),
                }
                .fit(board);
            }
            Self::Quotas { quotas } => {
                if board.spec.limits.quotas.is_empty() {
                    return Err("This goal does not use provider limits.".into());
                }
                board.spec.validate_quotas(quotas)?;
            }
            Self::Budget { usd } => {
                if !usd.is_finite() || *usd <= 0.0 {
                    return Err("the limit must be more than 0 dollars".to_string());
                }
            }
            Self::Workers { count, .. } => {
                if !(1..=MAX_WORKERS).contains(count) {
                    return Err(format!(
                        "1 to {MAX_WORKERS} agents can work at the same time"
                    ));
                }
            }
        }
        Ok(self)
    }

    /// Tickets that nobody may work on when this is obeyed: an agent would go on
    /// with what is no longer wanted.
    pub fn needs_at_rest(&self, board: &Board) -> Vec<usize> {
        match self {
            Self::Retry { tickets, .. } | Self::Hold { tickets, on: true } => tickets
                .iter()
                .filter_map(|name| board.position(name))
                .collect(),
            Self::Edit { edit } => board.touched_by(edit),
            Self::Adopt => suggestion(board).map_or(Vec::new(), |edit| board.touched_by(edit)),
            _ => Vec::new(),
        }
    }

    /// Whether it means the same however long earlier commands take. Everything
    /// that names tickets stays in line: an earlier command may add or remove
    /// them.
    pub fn may_overtake(&self) -> bool {
        matches!(
            self,
            Self::Answer { .. }
                | Self::Mode { .. }
                | Self::Budget { .. }
                | Self::Quotas { .. }
                | Self::Workers { .. }
        )
    }

    /// What goes into the journal once it is obeyed.
    pub fn event(self, command: String) -> Event {
        match self {
            Self::Answer {
                ticket,
                call,
                allowed,
                note,
            } => Event::Answered {
                command,
                ticket,
                call,
                allowed,
                note,
            },
            Self::Retry {
                tickets,
                fresh,
                note,
            } => Event::Retried {
                command,
                tickets,
                fresh,
                note,
            },
            Self::ConfirmReview {
                ticket,
                commit,
                review,
            } => Event::ReviewConfirmed {
                command,
                ticket,
                commit,
                review,
            },
            Self::Recheck { tickets } => Event::Rechecked { command, tickets },
            Self::Say { tickets, text } => Event::Said {
                command,
                tickets,
                text,
            },
            Self::Unsay { note } => Event::Unsaid { command, note },
            Self::Forget { finding } => Event::Forgotten { command, finding },
            Self::Edit { edit } => Event::Edited { command, edit },
            Self::FollowUp { .. } => {
                unreachable!("prepare validates the assessment before editing")
            }
            Self::Hold { tickets, on } => Event::Held {
                command,
                tickets,
                on,
            },
            Self::First { tickets, on } => Event::First {
                command,
                tickets,
                on,
            },
            Self::Request { text, about } => Event::Requested {
                command,
                text,
                about,
            },
            Self::Adopt => Event::Decided {
                command,
                accepted: true,
            },
            Self::Dismiss => Event::Decided {
                command,
                accepted: false,
            },
            Self::PauseRun { .. } => unreachable!("fit resolves a guarded pause to a mode"),
            Self::Mode { mode } => Event::Mode {
                mode,
                reason: None,
                command: Some(command),
            },
            Self::Quotas { quotas } => Event::Quotas { command, quotas },
            Self::AdjustQuotas { .. } => unreachable!("fit replaces the checked command"),
            Self::Budget { usd } => Event::Budget { command, usd },
            Self::Workers { count, exactly } => Event::Workers {
                command,
                count,
                exactly,
            },
        }
    }
}

fn suggestion(board: &Board) -> Option<&Edit> {
    match &board.request.as_ref()?.state {
        Planning::Ready { edit, .. } => Some(edit),
        _ => None,
    }
}

/// Leave out tickets that are finished or for which it makes no sense. A name
/// that nobody knows is a mistake, not a ticket that was quicker.
fn keep(
    board: &Board,
    names: &mut Vec<String>,
    fits: impl Fn(&str, &Ticket) -> Result<(), String>,
) -> Result<(), String> {
    let mut why = "no ticket was named".to_string();
    if let Some(unknown) = names.iter().find(|name| board.position(name).is_none()) {
        return Err(format!("there is no ticket '{unknown}'"));
    }
    names.retain(|name| {
        let result = board
            .unfinished(name)
            .and_then(|index| fits(name, &board.tickets[index]));
        match result {
            Ok(()) => true,
            Err(reason) => {
                why = reason;
                false
            }
        }
    });
    match names.is_empty() {
        true => Err(why),
        false => Ok(()),
    }
}

pub(super) fn checked(text: &str) -> Result<String, String> {
    let text = text.trim();
    match text.chars().count() {
        0 => Err("there is nothing to say".to_string()),
        1..=LONGEST_TEXT => Ok(text.to_string()),
        long => Err(format!(
            "{long} characters are too many; at most {LONGEST_TEXT}. Put long texts into a file \
             of the project and name it"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::board::tests::{board, integrate, start};

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn what_is_finished_drops_out_and_the_rest_counts() {
        let mut goal = board(&[("a", &[], "a"), ("b", &[], "b"), ("c", &[], "c")]);
        integrate(&mut goal, "a").unwrap();
        start(&mut goal, "b");
        let hold = |list: &[&str]| Command::Hold {
            tickets: names(list),
            on: true,
        };
        assert_eq!(hold(&["a", "b", "c"]).fit(&goal), Ok(hold(&["b", "c"])));
        assert_eq!(hold(&["b", "c"]).needs_at_rest(&goal), [1, 2]);
        let why = hold(&["a"]).fit(&goal).unwrap_err();
        assert!(why.contains("integrated"), "{why}");
        let why = hold(&["b", "typo"]).fit(&goal).unwrap_err();
        assert!(why.contains("no ticket 'typo'"), "{why}");

        let again = |list: &[&str]| Command::Retry {
            tickets: names(list),
            fresh: true,
            note: None,
        };
        assert_eq!(again(&["b", "c"]).fit(&goal), Ok(again(&["b"])));
        assert!(
            again(&["c"]).fit(&goal).is_err(),
            "nobody has started on it"
        );

        let remove = |list: &[&str]| Command::Edit {
            edit: Box::new(Edit {
                remove: names(list),
                ..Edit::default()
            }),
        };
        assert_eq!(remove(&["a", "c"]).fit(&goal), Ok(remove(&["c"])));
        assert!(remove(&["a"]).fit(&goal).is_err());
        assert!(remove(&[]).fit(&goal).is_err());
    }

    #[test]
    fn words_have_to_be_there_and_to_fit() {
        let goal = board(&[("a", &[], "a")]);
        let say = |text: &str| Command::Say {
            tickets: vec![],
            text: text.to_string(),
        };
        assert_eq!(say(" use tabs\n").fit(&goal), Ok(say("use tabs")));
        assert!(say(" \n").fit(&goal).is_err());
        assert!(say(&"x".repeat(LONGEST_TEXT + 1)).fit(&goal).is_err());
    }
}
