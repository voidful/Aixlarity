//! The rulebook for an agent's tool calls, consulted before each one runs.
//!
//! Vendors offer a hook that is asked before every call. Ours is a short-lived
//! process that reads the ticket's policy from a file the agent cannot write,
//! and answers: go ahead, no, or wait for the user. The vendor's own sandbox
//! stays on underneath. The gate adds what a sandbox cannot know: which files
//! belong to the ticket, and which commands deserve a person's attention.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::executor::{Input, Turn};
use super::sandbox::credential_paths;
use super::scope::{Scope, Verdict};
use super::spec::HighRisk;
use crate::agent::{assess_tool_call, ImpactLevel, ToolCall};

/// Everything the gate needs to know about one turn.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Policy {
    pub dir: PathBuf,
    pub write: Vec<String>,
    pub unlock: Vec<String>,
    pub protected: Vec<String>,
    pub network: Vec<String>,
    pub high_risk: HighRisk,
    pub answer: Option<Answer>,
    pub started: u64,
    pub deadline: u64,
    /// Every decision is written here.
    pub log: PathBuf,
    /// Where messages from the user arrive.
    pub records: PathBuf,
    pub turn: u32,
}

/// What the user said about the one call that was waiting. It covers no other
/// call: every command that gets this far has high impact, and those ask each time
/// (see AGENTS.md). With many agents the screen puts equal questions on one card,
/// so that one look answers them all, but nobody agrees to what they have not seen.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Answer {
    pub call: String,
    pub allowed: bool,
    pub note: Option<String>,
}

/// What an agent wants to do, in terms every vendor's tools map to.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Read(PathBuf),
    Write(PathBuf),
    Run {
        command: String,
        /// The agent asked to skip its vendor's sandbox.
        unsandboxed: bool,
    },
    /// Its final words, in the shape it was asked for. Touches nothing.
    Answer,
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ruling {
    Allow,
    /// The reason goes to the agent, so it says what to do instead.
    Deny(String),
    /// Wait for the user. Requests with the same cause are shown together.
    Ask(String),
}

/// Commands that change something others see. Never part of a ticket, whatever
/// it says: the user publishes, after accepting the result.
const OUTWARD: &[(&str, &str)] = &[
    ("git", "push"),
    ("docker", "push"),
    ("gem", "push"),
    ("gh", "release"),
    ("twine", "upload"),
    ("terraform", "apply"),
    ("terraform", "destroy"),
    ("kubectl", "apply"),
    ("kubectl", "delete"),
    ("kubectl", "scale"),
    ("kubectl", "rollout"),
    ("npm", "publish"),
    ("pnpm", "publish"),
    ("yarn", "publish"),
    ("cargo", "publish"),
];

impl Policy {
    pub fn new(turn: &Turn, now: u64, log: PathBuf) -> Self {
        Self {
            dir: turn.dir.clone(),
            write: turn.mandate.write.clone(),
            unlock: turn.mandate.unlock.clone(),
            protected: turn.protected.clone(),
            network: turn.mandate.network.clone(),
            high_risk: turn.mandate.high_risk,
            answer: match &turn.input {
                Input::Decide {
                    call,
                    allowed,
                    note,
                } => Some(Answer {
                    call: call.clone(),
                    allowed: *allowed,
                    note: note.clone(),
                }),
                Input::Start(_) | Input::Continue(_) => None,
            },
            started: now,
            deadline: turn.deadline,
            log,
            records: turn.records.clone(),
            turn: turn.step.turn,
        }
    }

    pub fn load(file: &Path) -> io::Result<Self> {
        Ok(serde_json::from_slice(&fs::read(file)?)?)
    }

    /// `call` is the vendor's id for this call; it stays the same when a call
    /// that waited for the user comes back.
    pub fn rule(&self, call: &str, action: &Action) -> Ruling {
        match action {
            Action::Read(path) => match hidden_by(path, &credential_paths()) {
                true => Ruling::Deny("This file holds credentials. No ticket needs them.".into()),
                false => Ruling::Allow,
            },
            Action::Write(path) => self.rule_write(path),
            Action::Run {
                command,
                unsandboxed,
            } => self.rule_run(call, command, *unsandboxed),
            Action::Answer => Ruling::Allow,
            Action::Other(tool) => {
                Ruling::Deny(format!("The tool '{tool}' is not available here."))
            }
        }
    }

    fn rule_write(&self, path: &Path) -> Ruling {
        let scope = match Scope::new(&self.write, &self.unlock, &self.protected) {
            Ok(scope) => scope,
            Err(error) => return Ruling::Deny(error),
        };
        let Some(path) = inside(&self.dir, path) else {
            return Ruling::Deny(format!(
                "You can only write inside {}. For temporary files use a shell command and $TMPDIR.",
                self.dir.display()
            ));
        };
        match scope.judge(&path) {
            Verdict::Allowed => Ruling::Allow,
            Verdict::Protected => Ruling::Deny(format!(
                "{path} is protected in this project, and this ticket was not given it. \
                 Changes to it would be undone."
            )),
            Verdict::OutOfScope => Ruling::Deny(format!(
                "{path} is outside this ticket. You may change: {}. Other agents work on the \
                 rest. If the ticket cannot be done without it, stop and say so.",
                scope.describe()
            )),
        }
    }

    fn rule_run(&self, call: &str, command: &str, unsandboxed: bool) -> Ruling {
        if unsandboxed {
            return Ruling::Deny("Commands always run in the sandbox here.".into());
        }
        if is_outward(command) {
            return Ruling::Deny(
                "Pushing, publishing and deploying are not part of any ticket. The user does \
                 that after accepting the result."
                    .into(),
            );
        }
        let mut causes = high_impact(command);
        if causes.iter().any(|cause| cause.starts_with("network")) {
            if self.network.is_empty() {
                return Ruling::Deny(
                    "This ticket has no network access, so nothing can be downloaded or \
                     installed. Use what is there. If something is missing, stop and say what."
                        .into(),
                );
            }
            // The user named the hosts in the goal file, and the sandbox holds
            // commands to them. That is the answer to this question.
            causes.retain(|cause| !cause.starts_with("network"));
        }
        if let Some(answer) = self.answer.as_ref().filter(|answer| answer.call == call) {
            return match (answer.allowed, &answer.note) {
                (true, _) => Ruling::Allow,
                (false, Some(note)) => Ruling::Deny(format!("The user said no: {note}")),
                (false, None) => Ruling::Deny("The user said no. Find another way.".into()),
            };
        }
        if causes.is_empty() {
            return Ruling::Allow;
        }
        let cause = causes.join(", ");
        match self.high_risk {
            HighRisk::Ask => Ruling::Ask(cause),
            HighRisk::Deny => Ruling::Deny(format!(
                "This ticket does not allow high-impact commands ({cause}). Find another way, \
                 or stop and say why it is needed."
            )),
        }
    }

    /// Agents do not feel time pass. Cursor and Anthropic both report better
    /// endings when the harness says how much is left.
    pub fn time_left(&self, now: u64) -> Option<String> {
        let all = self.deadline.saturating_sub(self.started);
        let left = self.deadline.saturating_sub(now);
        (left < all / 5).then(|| {
            format!(
                "About {} minutes are left for this ticket. Leave the files in a working state.",
                left.div_ceil(60_000)
            )
        })
    }

    pub fn log(&self, now: u64, action: &Action, ruling: &Ruling) -> io::Result<()> {
        let (kind, what) = match action {
            Action::Read(path) => ("read", path.to_string_lossy().into_owned()),
            Action::Write(path) => ("write", path.to_string_lossy().into_owned()),
            Action::Run { command, .. } => ("run", super::repo::shorten(command, 2_000)),
            Action::Answer => ("answer", String::new()),
            Action::Other(tool) => ("other", tool.clone()),
        };
        let (ruling, why) = match ruling {
            Ruling::Allow => ("allow", ""),
            Ruling::Deny(why) => ("deny", why.as_str()),
            Ruling::Ask(why) => ("ask", why.as_str()),
        };
        let line = serde_json::json!({
            "at": now, "action": kind, "what": what, "ruling": ruling, "why": why,
        });
        fs::File::options()
            .create(true)
            .append(true)
            .open(&self.log)?
            .write_all(format!("{line}\n").as_bytes())
    }
}

/// Why a command deserves a person's attention; empty if it does not. The
/// judgement is the one every other mode of Aixlarity uses.
pub fn high_impact(command: &str) -> Vec<&'static str> {
    let assessment = assess_tool_call(&ToolCall {
        id: String::new(),
        name: "shell".to_string(),
        arguments: serde_json::json!({ "command": command }),
    });
    if assessment.level < ImpactLevel::High {
        return Vec::new();
    }
    let mut reasons = assessment.reasons;
    reasons.retain(|reason| *reason != "local command execution");
    reasons
}

/// The shared classifier also reacts to the word "deploy" in a file name. That
/// is worth a question, but only these are refused outright.
fn is_outward(command: &str) -> bool {
    command.split([';', '|', '&', '\n']).any(|part| {
        let words: Vec<&str> = part
            .split_whitespace()
            .map(|word| word.trim_matches(['(', ')', '"', '\'', '`', '$']))
            .collect();
        words.windows(2).any(|pair| {
            let program = pair[0].rsplit('/').next().unwrap_or(pair[0]);
            OUTWARD.contains(&(program, pair[1]))
        })
    })
}

/// Path relative to `dir`, or `None` if it leads elsewhere, also through links.
fn inside(dir: &Path, path: &Path) -> Option<String> {
    let relative = real(path).strip_prefix(real(dir)).ok()?.to_path_buf();
    let mut parts = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?.to_string()),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Resolve links in the part of a path that exists already.
fn real(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut current = path;
    loop {
        if let Ok(real) = fs::canonicalize(current) {
            return rest.iter().rev().fold(real, |path, part| path.join(part));
        }
        match (current.parent(), current.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                current = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn hidden_by(path: &Path, hidden: &[PathBuf]) -> bool {
    // Case does not matter on most Macs, so it must not matter here.
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let path = lower(&real(path));
    hidden
        .iter()
        .any(|hidden| path.starts_with(lower(hidden)) || path.starts_with(lower(&real(hidden))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(dir: &Path) -> Policy {
        Policy {
            dir: dir.to_path_buf(),
            write: vec!["src".into(), "docs/*.md".into()],
            unlock: vec!["AGENTS.md".into()],
            protected: vec!["src/generated".into()],
            network: Vec::new(),
            high_risk: HighRisk::Ask,
            answer: None,
            started: 0,
            deadline: 1_000_000,
            log: dir.join("log"),
            records: dir.join("records"),
            turn: 1,
        }
    }

    fn temporary() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aixlarity-gate-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("work/src")).unwrap();
        fs::create_dir_all(dir.join("elsewhere")).unwrap();
        dir
    }

    fn run(policy: &Policy, command: &str) -> Ruling {
        let action = Action::Run {
            command: command.into(),
            unsandboxed: false,
        };
        policy.rule("call-1", &action)
    }

    fn denies(ruling: &Ruling, reason: &str) -> bool {
        matches!(ruling, Ruling::Deny(why) if why.contains(reason))
    }

    #[test]
    fn writes_stay_in_scope_and_in_the_directory() {
        let root = temporary();
        let work = root.join("work");
        let policy = policy(&work);
        let write = |path: &str| policy.rule("c", &Action::Write(work.join(path)));
        assert_eq!(write("src/deep/new.rs"), Ruling::Allow);
        assert_eq!(write("docs/a.md"), Ruling::Allow);
        assert_eq!(
            write("AGENTS.md"),
            Ruling::Allow,
            "unlocked for this ticket"
        );
        assert!(denies(&write("README.md"), "outside this ticket"));
        assert!(denies(&write("src/generated/x"), "protected"));
        assert!(denies(&write("CLAUDE.md"), "protected"));
        for path in [
            "../elsewhere/x",
            "src/../../elsewhere/x",
            "src/missing/../../../x",
        ] {
            assert!(denies(&write(path), "only write inside"), "{path}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("elsewhere"), work.join("src/link")).unwrap();
            assert!(denies(&write("src/link/x"), "only write inside"));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn credentials_cannot_be_read() {
        let root = temporary();
        let policy = policy(&root.join("work"));
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let read = |path: PathBuf| policy.rule("c", &Action::Read(path));
        assert!(denies(&read(home.join(".ssh/id_ed25519")), "credentials"));
        assert!(denies(&read(home.join(".SSH/config")), "credentials"));
        assert_eq!(read(root.join("work/src/a.rs")), Ruling::Allow);
        assert_eq!(read(home.join(".cargo/registry/x.rs")), Ruling::Allow);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn commands_are_allowed_refused_or_put_to_the_user() {
        let root = temporary();
        let mut policy = policy(&root.join("work"));
        for command in ["cargo test", "ls -la && grep -rn push src", "git diff"] {
            assert_eq!(run(&policy, command), Ruling::Allow, "{command}");
        }
        for command in [
            "git push origin main",
            "ls; /usr/bin/git push",
            "cargo publish",
        ] {
            assert!(denies(&run(&policy, command), "Pushing"), "{command}");
        }
        for command in ["npm install left-pad", "curl https://example.com"] {
            assert!(denies(&run(&policy, command), "no network"), "{command}");
        }
        let destructive = Ruling::Ask("destructive operation".into());
        assert_eq!(run(&policy, "rm -rf build"), destructive);
        // Only a word in a path, so it asks instead of refusing.
        assert!(matches!(run(&policy, "cat src/deploy.rs"), Ruling::Ask(_)));

        policy.network = vec!["registry.npmjs.org".into()];
        assert_eq!(run(&policy, "npm install left-pad"), Ruling::Allow);

        policy.high_risk = HighRisk::Deny;
        assert!(denies(&run(&policy, "rm -rf build"), "does not allow"));
        let action = Action::Run {
            command: "ls".into(),
            unsandboxed: true,
        };
        assert!(denies(&policy.rule("c", &action), "sandbox"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_answer_covers_one_call_and_no_other() {
        let root = temporary();
        let mut policy = policy(&root.join("work"));
        policy.answer = Some(Answer {
            call: "call-1".into(),
            allowed: true,
            note: None,
        });
        assert_eq!(run(&policy, "rm -rf build"), Ruling::Allow);
        let again = Action::Run {
            command: "rm -rf build".into(),
            unsandboxed: false,
        };
        assert!(matches!(policy.rule("call-2", &again), Ruling::Ask(_)));
        // A yes does not reach what no ticket may do.
        assert!(denies(&run(&policy, "git push"), "Pushing"));

        policy.answer = Some(Answer {
            call: "call-1".into(),
            allowed: false,
            note: Some("keep the cache".into()),
        });
        assert!(denies(&run(&policy, "rm -rf build"), "keep the cache"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mentions_the_time_only_near_the_end() {
        let policy = policy(Path::new("/nowhere"));
        assert_eq!(policy.time_left(500_000), None);
        assert!(policy.time_left(900_000).unwrap().contains("2 minutes"));
    }
}
