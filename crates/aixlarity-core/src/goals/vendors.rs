//! Agents of other makers: Codex, Gemini CLI, Antigravity, GitHub Copilot.
//!
//! As with Claude Code, this starts the program that the user installed, unchanged,
//! and talks to it in the way its maker documents for other programs: Codex through
//! its app server, the others through the Agent Client Protocol.
//!
//! What differs is who builds the cage. Claude Code can be told for every ticket
//! which hosts a command may reach, and has to obey. These can not, or let a command
//! leave their sandbox once somebody has said yes to it. So the whole program goes
//! into a cage of ours, the same for all of them: it writes to its directory and to a
//! folder for its session, and reaches its maker's service and the hosts of the
//! ticket. Whatever it decides about its own sandbox, it stays inside.
//!
//! The price: the program has to be signed in, so the commands it runs can see its
//! login as well. They have nowhere to take it, except to the hosts that the user
//! gave the ticket.

pub(super) mod acp;
mod agy;
mod bill;
pub(super) mod chat;
pub(super) mod codex;
mod gateway;
mod rpc;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde_json::{json, Value};

use self::gateway::{Gateway, PORT_INSIDE};
use self::rpc::Line;
use super::activity::{self, Act};
use super::executor::{End, Input, Turn};
use super::gate::{Action, Policy, Ruling};
use super::journal::{now_ms, Ask};
use super::mail;
use super::prompts;
use super::repo::beside;
use super::sandbox::{credential_paths, is_secret_variable, Cage, Sandbox};
use crate::programs::quoted;

/// Characters for messages from the user at once.
const MESSAGES: usize = 9_000;

/// Finding out takes a moment, and the answer stays the same once there is one.
fn cage_here() -> Option<Sandbox> {
    static FOUND: OnceLock<Sandbox> = OnceLock::new();
    if let Some(found) = FOUND.get() {
        return Some(*found);
    }
    let found = Sandbox::detect()?;
    Some(*FOUND.get_or_init(|| found))
}

/// A program and what it needs around it for one turn.
struct Outfit<'a> {
    /// As the user would type it.
    program: &'a str,
    arguments: Vec<String>,
    /// Hosts of its maker.
    hosts: &'a [&'a str],
    /// Variables with its own folder and its key.
    variables: Vec<(&'static str, String)>,
    /// Its login, if that is a file: what of it has to be open.
    login: Vec<PathBuf>,
}

/// An agent in its cage, and the way out of it.
struct Caged {
    line: Line,
    _gateway: Gateway,
}

/// Where an agent keeps the session of one attempt. A folder for each, so that nothing
/// that one of them leaves behind steers another.
fn home(turn: &Turn) -> PathBuf {
    beside(&turn.records, "home")
}

async fn start(turn: &Turn, outfit: Outfit<'_>) -> io::Result<Caged> {
    let sandbox = cage_here()
        .ok_or_else(|| io::Error::other(format!("no sandbox works here. {}", Sandbox::cure())))?;
    let scratch = beside(&turn.records, "tmp");
    let home = home(turn);
    for folder in [&scratch, &home] {
        fs::create_dir_all(folder)?;
    }
    // Rules see through no links.
    let [dir, scratch, home] = [&turn.dir, &scratch, &home].map(fs::canonicalize);
    let (dir, scratch, home) = (dir?, scratch?, home?);

    let mut hosts: Vec<String> = outfit.hosts.iter().map(|host| host.to_string()).collect();
    hosts.extend(turn.mandate.network.iter().cloned());
    let gateway = match sandbox {
        #[cfg(unix)]
        Sandbox::Bubblewrap => {
            // The name of a socket may have about a hundred characters.
            let name = format!("aixlarity-{}.sock", uuid::Uuid::new_v4().simple());
            Gateway::at_a_socket(hosts, &std::env::temp_dir().join(name)).await?
        }
        _ => Gateway::at_a_port(hosts).await?,
    };

    let mut open = vec![home];
    open.extend(outfit.login.iter().cloned());
    open.extend(gateway.socket.clone());
    let hidden = credential_paths();
    let ports: Vec<u16> = gateway.port.into_iter().collect();
    let taken = match turn.local_ports || turn.own_ports {
        true => Some(sandbox.taken_ports().await?),
        false => None,
    };
    let cage = Cage {
        dir: &dir,
        scratch: &scratch,
        hidden: &hidden,
        localhost: taken.as_deref(),
        ports: &ports,
        open: &open,
    };

    let program = crate::programs::command(outfit.program);
    let mut words = vec![program.get_program().to_string_lossy().into_owned()];
    words.extend(
        program
            .get_args()
            .map(|it| it.to_string_lossy().into_owned()),
    );
    words.extend(outfit.arguments);
    let words: Vec<String> = words.iter().map(|word| quoted(word)).collect();
    let mut script = format!("exec {}", words.join(" "));
    if let Some(socket) = &gateway.socket {
        script = format!(
            "socat TCP-LISTEN:{PORT_INSIDE},bind=127.0.0.1,fork,reuseaddr UNIX-CONNECT:{} &\n{script}",
            quoted(&socket.to_string_lossy())
        );
    }

    let mut command = sandbox.command(&cage, &script);
    for (name, _) in std::env::vars_os() {
        if is_secret_variable(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    environment(&mut command, &scratch, gateway.port.unwrap_or(PORT_INSIDE));
    command
        .env("PATH", program_path(&program))
        .envs(turn.environment.iter().cloned())
        .envs(outfit.variables)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(turn_file(turn, "err"))?);
    let line = Line::open(command, &turn_file(turn, "jsonl"))?;
    Ok(Caged {
        line,
        _gateway: gateway,
    })
}

/// Where our programs for cages come first, and the program itself has added its own.
fn program_path(program: &Command) -> std::ffi::OsString {
    let set = program.get_envs().find(|(name, _)| *name == "PATH");
    set.and_then(|(_, value)| value.map(std::ffi::OsStr::to_os_string))
        .unwrap_or_else(|| crate::programs::enriched_path().into())
}

/// How to get out, in all the spellings that programs look for.
fn environment(command: &mut Command, scratch: &Path, port: u16) {
    let way_out = format!("http://127.0.0.1:{port}");
    for name in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"] {
        command.env(name, &way_out);
    }
    for name in ["NO_PROXY", "no_proxy"] {
        command.env(name, "localhost,127.0.0.1,::1");
    }
    command
        // Node looks at them only when told to.
        .env("NODE_USE_ENV_PROXY", "1")
        .envs(["TMPDIR", "TMP", "TEMP"].map(|name| (name, scratch)));
}

fn turn_file(turn: &Turn, ending: &str) -> PathBuf {
    beside(&turn.records, &format!("{}.{ending}", turn.step.turn))
}

/// What it wrote where people would look for errors, or a word for none.
fn last_words(turn: &Turn, name: &str) -> String {
    let words = fs::read_to_string(turn_file(turn, "err")).unwrap_or_default();
    match words.trim() {
        "" => format!("{name} ended without saying why"),
        words => {
            let from = words
                .char_indices()
                .rev()
                .nth(1_500)
                .map_or(0, |(at, _)| at);
            words[from..].to_string()
        }
    }
}

/// These agents choose the name of a session themselves, and the engine knows it by
/// ours.
fn keep_session(turn: &Turn, theirs: &str) -> io::Result<()> {
    let names = json!({"ours": turn.session, "theirs": theirs});
    fs::write(beside(&turn.records, "session.json"), names.to_string())
}

fn known_session(turn: &Turn) -> Option<String> {
    let bytes = fs::read(beside(&turn.records, "session.json")).ok()?;
    let names: Value = serde_json::from_slice(&bytes).ok()?;
    (names["ours"] == turn.session.as_str())
        .then(|| names["theirs"].as_str().map(str::to_string))?
}

/// What the agent is told at the beginning of a turn.
fn opening(input: &Input) -> String {
    match input {
        Input::Start(text) | Input::Continue(text) => text.clone(),
        Input::Decide {
            call,
            allowed,
            note,
        } => prompts::decided(command_of(call), *allowed, note.as_deref()),
    }
}

/// The name of a question carries the command it is about. These agents forget a call
/// that was not answered, so it comes again under another number, and the command is
/// how we know it.
fn name_question(command: &str) -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    format!("{}:{command}", &id[..8])
}

fn command_of(call: &str) -> &str {
    call.split_once(':').map_or(call, |(_, command)| command)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Go,
    No,
    /// The user has to decide, so this turn ends.
    Wait,
}

/// Judges what an agent asks for, by the same rules as our gate for Claude Code.
struct Referee<'a> {
    turn: &'a Turn,
    policy: Policy,
    /// The command that the user has decided about. That covers it once.
    decided: Option<String>,
    question: Option<Ask>,
    blocked: Option<crate::oversight::context::Reason>,
    /// The protocols have no room for the reason of a refusal, so it is said later.
    refusals: Vec<String>,
    /// Words that did not reach the agent in time.
    unsaid: Vec<String>,
    warned: bool,
}

impl<'a> Referee<'a> {
    fn new(turn: &'a Turn) -> Self {
        Self {
            turn,
            policy: Policy::new(turn, now_ms(), beside(&turn.records, "calls.jsonl")),
            decided: match &turn.input {
                Input::Decide { call, .. } => Some(command_of(call).to_string()),
                _ => None,
            },
            question: None,
            blocked: None,
            refusals: Vec::new(),
            unsaid: Vec::new(),
            warned: false,
        }
    }

    fn judge(&mut self, tool: &str, action: Action) -> Verdict {
        if self.question.is_some() {
            return Verdict::Wait;
        }
        let what = match &action {
            Action::Run { command, .. } => command.clone(),
            Action::Read(path) | Action::Write(path) => path.to_string_lossy().into_owned(),
            Action::Answer => String::new(),
            Action::Other(tool) => tool.clone(),
        };
        let is_decided = matches!(&action, Action::Run { .. })
            && self
                .decided
                .as_ref()
                .is_some_and(|it| it.trim() == what.trim());
        let call = match &self.policy.answer {
            Some(answer) if is_decided => answer.call.clone(),
            _ => String::new(),
        };
        if is_decided {
            self.decided = None;
        }
        let ruling = self.policy.rule(&call, &action);
        // No record, no permission.
        if self.policy.log(now_ms(), &action, &ruling).is_err() {
            return Verdict::No;
        }
        match ruling {
            Ruling::Allow => Verdict::Go,
            Ruling::Deny(why) => {
                // Quoting a refused command could relay a prompt from an
                // untrusted tool. The policy's own reason is sufficient.
                let notice = format!("`{what}`: {why}");
                self.refusals
                    .push(if crate::oversight::context::scan(&notice).is_ok() {
                        notice
                    } else {
                        "The permission gate declined a tool call.".into()
                    });
                Verdict::No
            }
            Ruling::Ask(cause) => {
                self.question = Some(Ask {
                    call: name_question(&what),
                    tool: tool.to_string(),
                    action: what,
                    cause,
                });
                Verdict::Wait
            }
        }
    }

    /// Several things in one call go together or not at all.
    fn judge_all(&mut self, tool: &str, actions: Vec<Action>) -> Verdict {
        let verdicts = actions.into_iter().map(|action| self.judge(tool, action));
        verdicts
            .fold(None, |all, one| match (all, one) {
                (Some(Verdict::Wait), _) | (_, Verdict::Wait) => Some(Verdict::Wait),
                (Some(Verdict::No), _) | (_, Verdict::No) => Some(Verdict::No),
                _ => Some(Verdict::Go),
            })
            // A call that says nothing about itself cannot be judged.
            .unwrap_or(Verdict::No)
    }

    /// What the agent has to hear by now: why something was refused, words of the
    /// user, and how much time is left.
    fn news(&mut self, at_work: bool) -> Option<String> {
        let mut parts = std::mem::take(&mut self.unsaid);
        if !self.refusals.is_empty() {
            parts.push(prompts::refused(&std::mem::take(&mut self.refusals)));
        }
        let letters = mail::take(&self.policy.records, MESSAGES);
        if !letters.is_empty() {
            let texts: Vec<&str> = letters.iter().map(|one| one.text.as_str()).collect();
            activity::note(
                &self.policy.records,
                self.policy.turn,
                Act::Hear,
                &texts.join("\n"),
            );
            parts.push(prompts::aside(&letters));
        }
        // Alone it is no reason to start again: an agent that is done is done.
        if !self.warned && (at_work || !parts.is_empty()) {
            if let Some(warning) = self.policy.time_left(now_ms()) {
                self.warned = true;
                parts.push(warning);
            }
        }
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// The turn is over because of a question, if there is one.
    fn waits(&mut self) -> Option<End> {
        self.blocked
            .take()
            .map(End::withheld)
            .or_else(|| self.question.take().map(End::Asked))
    }

    /// Tell people what the agent does, with paths as the project has them.
    fn note(&self, act: Act, text: &str) {
        let path = Path::new(text);
        let real = self.turn.dir.canonicalize().ok();
        let homes = [real.as_deref(), Some(&*self.turn.dir)];
        let inside = homes
            .into_iter()
            .flatten()
            .find_map(|home| path.strip_prefix(home).ok());
        if !text.trim().is_empty() {
            self.turn
                .note(act, &inside.unwrap_or(path).to_string_lossy());
        }
    }
}

/// A made-up turn, so that only a change of the rules changes their text.
fn rules(name: &str, words: &[String]) -> String {
    let nowhere = Path::new("");
    let open = [PathBuf::new()];
    let cage = Cage {
        dir: nowhere,
        scratch: nowhere,
        hidden: &[],
        localhost: None,
        ports: &[],
        open: &open,
    };
    let cage = cage_here().map(|sandbox| sandbox.command(&cage, ""));
    format!("{name} {words:?} {cage:?}")
}

#[cfg(test)]
mod tests;
