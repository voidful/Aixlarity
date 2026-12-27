//! What the engine needs from an agent, whoever makes it.
//!
//! One method, one turn: give it work, wait for the end. The engine never
//! learns how an agent is started or what its messages look like, and an agent
//! never learns that others exist.

use std::ffi::OsString;
use std::path::PathBuf;

use serde::Serialize;
use tokio::sync::watch;

use super::activity::{self, Act};
use super::help::Help;
use super::journal::{Ask, Cause, Step};
use super::spec::Mandate;
use super::store::Running;

#[async_trait::async_trait]
pub trait Executor: Send + Sync {
    /// Name used in goal files.
    fn id(&self) -> &'static str;

    /// Most agents of this kind that may work at once.
    fn max_workers(&self) -> usize;

    /// Whether a session can go on after our own process was killed.
    fn survives_restart(&self) -> bool;

    /// Whether it is installed and signed in: its version, or what is missing.
    async fn ready(&self) -> Result<String, Obstacle>;

    /// The restrictions it is started with, as text. `None` if it cannot do
    /// harm. The sandbox test is repeated whenever this or the version changes.
    fn restrictions(&self) -> Option<String>;

    /// Names for models that the user may choose from. Others work as well.
    fn models(&self) -> &'static [&'static str] {
        &[]
    }

    /// Who gets what agents read. The user has to know before they allow it.
    /// `None` if nothing leaves this computer.
    fn destination(&self) -> Option<&'static str> {
        None
    }

    /// Whose API key it can use in place of a login, if it can.
    fn key_from(&self) -> Option<&'static str> {
        None
    }

    /// A cheap model, good enough to follow the steps of the sandbox test.
    fn cheap_model(&self) -> Option<String> {
        None
    }

    /// Work until the agent stops by itself. When `stop` becomes true, finish
    /// quickly but cleanly. Dropping the future must end everything at once.
    async fn run_turn(&self, turn: Turn, stop: watch::Receiver<bool>) -> Report;
}

/// Why no agent of a kind can work here, and what the user can do about it. "It is
/// not installed" alone ends the first visit of everybody who came to try this.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Obstacle {
    pub says: String,
    /// To be typed into a terminal.
    pub command: Option<&'static str>,
    /// Where the maker of the agent explains it.
    pub page: Option<&'static str>,
    /// The command can run without a terminal, too, and this is what it does.
    pub help: Option<Help>,
}

impl From<String> for Obstacle {
    fn from(says: String) -> Self {
        Self {
            says,
            ..Self::default()
        }
    }
}

impl std::fmt::Display for Obstacle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.says)?;
        if let Some(command) = self.command {
            write!(f, "\nIn a terminal: {command}")?;
        }
        if let Some(page) = self.page {
            write!(f, "\nMore about it: {page}")?;
        }
        Ok(())
    }
}

/// Everything one turn needs.
#[derive(Clone, Debug)]
pub struct Turn {
    pub step: Step,
    /// 1 for the first try, one more after every failure.
    pub round: u32,
    pub dir: PathBuf,
    pub session: String,
    pub input: Input,
    /// The ticket's own text; `Input::Start` already contains it.
    pub instructions: String,
    pub model: Option<String>,
    pub mandate: Mandate,
    /// The goal's additions to the protected files.
    pub protected: Vec<String>,
    /// Its commands may use ports on this computer, for services that it starts.
    pub local_ports: bool,
    /// The same for a server that the checks of its ticket start. Only for a cage that
    /// keeps the ports of the user's other programs closed, which Claude Code's does not.
    pub own_ports: bool,
    /// The most this turn may cost.
    pub cap_usd: f64,
    /// Milliseconds since 1970. The engine enforces it; the agent is told, so
    /// that it can plan.
    pub deadline: u64,
    /// Where files about this attempt go; add an ending with `beside`.
    pub records: PathBuf,
    pub running: Running,
    /// Variables that must differ from ours: the user's environment may lead into
    /// their own project.
    pub environment: Vec<(OsString, String)>,
    /// Read the project and answer with JSON of this shape as the `summary`,
    /// instead of changing files.
    pub schema: Option<serde_json::Value>,
}

impl Turn {
    /// Planners can repair loose JSON. For a verdict, keep the exact answer
    /// so prose, duplicate keys or extra fields cannot turn into an approval.
    pub(super) fn expects_verdict(&self) -> bool {
        self.schema
            .as_ref()
            .is_some_and(|schema| schema["properties"].get("verdict").is_some())
    }

    /// Tell people what the agent is doing.
    pub fn note(&self, act: Act, text: &str) {
        // Vendor activity may arrive before the final report. A rejected
        // statement must not reappear in a live ticket or guest feed.
        if act == Act::Say && crate::oversight::context::scan(text).is_err() {
            return;
        }
        activity::note(&self.records, self.step.turn, act, text);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Start(String),
    Continue(String),
    Decide {
        call: String,
        allowed: bool,
        note: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub models: super::models::Readings,
    pub window: Option<super::allocation::Window>,
    pub end: End,
    /// Cost of the whole session so far. `None` if the agent was cut off
    /// before it could say; the engine then counts the ceiling.
    pub session_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// It says it is done.
    Claimed {
        summary: String,
    },
    /// It wants to do something the user has to allow. The process has ended;
    /// the session waits.
    Asked(Ask),
    Failed {
        cause: Cause,
        detail: String,
    },
    /// It stopped because we asked.
    Interrupted,
    /// Its session is gone, so nothing can be continued.
    SessionLost,
    /// The service wants us to wait. Not the ticket's fault.
    RateLimited {
        until: Option<u64>,
        detail: String,
    },
    /// Not installed, not logged in, or not allowed to run here. No ticket can
    /// work until the user fixes it.
    NotReady {
        detail: String,
    },
}

impl End {
    pub(super) fn withheld(reason: crate::oversight::context::Reason) -> Self {
        End::Failed {
            cause: Cause::ContextBlocked,
            detail: reason.description(false).into(),
        }
    }
}

/// Resolves once `stop` is true, or once nobody is left who could set it.
pub async fn told_to_stop(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

impl Report {
    pub fn new(end: End, session_usd: Option<f64>) -> Self {
        Self {
            end,
            session_usd,
            window: None,
            models: Default::default(),
        }
    }
}
