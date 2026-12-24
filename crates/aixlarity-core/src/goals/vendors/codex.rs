//! Codex as a worker, through its app server.
//!
//! That is the interface OpenAI documents for programs that put a screen of their own
//! in front of Codex (https://developers.openai.com/codex/app-server). It asks before
//! it runs a command or changes a file, and takes words of the user while it works.
//!
//! Codex has a sandbox, but an approved command may leave it, and from outside one
//! cannot tell such a request from others. So its sandbox is off, the cage around the
//! whole program is ours, and it asks about everything it does not know to be harmless.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::time::Instant;

use super::rpc::{Fault, Heard};
use super::{home, keep_session, known_session, last_words, opening, rules, start};
use super::{Outfit, Referee, Verdict};
use crate::goals::activity::Act;
use crate::goals::executor::{told_to_stop, End, Executor, Input, Obstacle, Report, Turn};
use crate::goals::gate::Action;
use crate::goals::journal::Cause;
use crate::goals::repo::shorten;

const MAX_WORKERS: usize = 8;
const WIND_UP: Duration = Duration::from_secs(10);
const SUMMARY: usize = 4_000;
/// Nobody answers later than this unless something is wrong.
const GREETING: Duration = Duration::from_secs(60);
const INSTALL: &str = "npm install -g @openai/codex";
const PAGE: &str = "https://developers.openai.com/codex/cli";
const HOSTS: &[&str] = &["api.openai.com", "chatgpt.com", "auth.openai.com"];
/// Things it can do besides reading, writing and running. They reach outside of the
/// ticket, or cost money that nobody sees here.
const OFF: &[&str] = &[
    "apps",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "goals",
    "in_app_browser",
    "memories",
    "multi_agent",
];

#[derive(Clone, Debug)]
pub struct CodexExecutor {
    pub program: String,
    /// Where the user's own Codex keeps its login.
    pub user_home: Option<PathBuf>,
}

impl CodexExecutor {
    pub fn new() -> Self {
        let set = std::env::var_os("CODEX_HOME").map(PathBuf::from);
        Self {
            program: "codex".to_string(),
            user_home: set.or_else(|| Some(crate::config::home_dir()?.join(".codex"))),
        }
    }

    fn login(&self) -> Option<PathBuf> {
        let file = self.user_home.as_ref()?.join("auth.json");
        fs::canonicalize(file).ok()
    }

    async fn ask(&self, args: &[&str]) -> io::Result<std::process::Output> {
        let mut command = tokio::process::Command::from(crate::programs::command(&self.program));
        command.args(args).kill_on_drop(true);
        tokio::time::timeout(GREETING, command.output())
            .await
            .map_err(|_| io::Error::other("no answer within a minute"))?
    }

    /// A folder of its own for every attempt, without the user's settings: those may
    /// start other programs, or allow what a ticket may not. Only the login is shared,
    /// through a link, because Codex renews it, and a copy would lose that.
    fn outfit(&self, turn: &Turn) -> io::Result<Outfit<'_>> {
        let login = self
            .login()
            .ok_or_else(|| io::Error::other("Codex is not signed in"))?;
        let home = home(turn);
        fs::create_dir_all(&home)?;
        let link = home.join("auth.json");
        let _ = fs::remove_file(&link);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&login, &link)?;
        // Codex makes this file itself. In a cage it can only use what is there.
        let mut lock = login.clone().into_os_string();
        lock.push(".lock");
        let lock = PathBuf::from(lock);
        fs::File::options().create(true).append(true).open(&lock)?;
        Ok(Outfit {
            program: &self.program,
            arguments: vec!["app-server".to_string()],
            hosts: HOSTS,
            variables: vec![("CODEX_HOME", home.to_string_lossy().into_owned())],
            login: vec![login, lock],
        })
    }
}

/// How a session is to be, new or continued.
fn terms(turn: &Turn) -> Value {
    let mut config = json!({"web_search": "disabled"});
    for feature in OFF {
        config[format!("features.{feature}")] = json!(false);
    }
    json!({
        "cwd": turn.dir,
        "model": turn.model,
        "approvalPolicy": "untrusted",
        // Not ours to relax: the cage around it stays.
        "sandbox": "danger-full-access",
        "config": config,
    })
}

#[async_trait::async_trait]
impl Executor for CodexExecutor {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn max_workers(&self) -> usize {
        MAX_WORKERS
    }

    fn survives_restart(&self) -> bool {
        true
    }

    async fn ready(&self) -> Result<String, Obstacle> {
        let version = self
            .ask(&["--version"])
            .await
            .map_err(|error| match error.kind() {
                io::ErrorKind::NotFound => Obstacle {
                    says: "Codex is not installed on this computer.".to_string(),
                    command: Some(INSTALL),
                    page: Some(PAGE),
                    help: None,
                },
                _ => format!("Codex does not start: {error}").into(),
            })?;
        if !version.status.success() {
            let output = String::from_utf8_lossy(&version.stderr);
            return Err(format!("Codex does not start: {}", output.trim()).into());
        }
        let signed_in = self.ask(&["login", "status"]).await;
        if !signed_in.is_ok_and(|output| output.status.success()) {
            return Err(Obstacle {
                says: "Codex is not signed in.".to_string(),
                command: Some("codex login"),
                page: Some(PAGE),
                help: None,
            });
        }
        if self.login().is_none() {
            return Err(Obstacle {
                says:
                    "Codex keeps its login in the keychain, which its sandbox here cannot reach. \
                       Set cli_auth_credentials_store = \"file\" in ~/.codex/config.toml and sign \
                       in again."
                        .to_string(),
                command: Some("codex login"),
                page: Some(PAGE),
                help: None,
            });
        }
        Ok(String::from_utf8_lossy(&version.stdout).trim().to_string())
    }

    fn restrictions(&self) -> Option<String> {
        Some(rules(
            "codex",
            &[HOSTS.join(" "), OFF.join(" "), "untrusted".to_string()],
        ))
    }

    fn destination(&self) -> Option<&'static str> {
        Some(
            "What agents read is sent to OpenAI. The settings of your ChatGPT account decide \
             whether it may be used for training. Codex does not say what a ticket costs, so \
             costs are estimates here, and only the time limit stops an agent.",
        )
    }

    async fn run_turn(&self, turn: Turn, mut stop: watch::Receiver<bool>) -> Report {
        let caged = match self.outfit(&turn) {
            Ok(outfit) => start(&turn, outfit).await,
            Err(error) => Err(error),
        };
        let mut caged = match caged {
            Ok(caged) => caged,
            Err(error) => {
                let detail = format!("Codex could not be started: {error}");
                return Report::new(End::NotReady { detail }, Some(0.0));
            }
        };
        let _note = turn.running.note(caged.line.group.id());
        let greeting = tokio::time::timeout(GREETING, greet(&mut caged.line, &turn)).await;
        let thread = match greeting {
            Ok(Ok(thread)) => thread,
            Ok(Err(end)) => {
                caged.line.close().await;
                let end = match end {
                    End::NotReady { detail } if detail.is_empty() => End::NotReady {
                        detail: last_words(&turn, "Codex"),
                    },
                    end => end,
                };
                return Report::new(end, Some(0.0));
            }
            Err(_) => {
                let detail = "Codex did not answer within a minute".to_string();
                return Report::new(End::NotReady { detail }, Some(0.0));
            }
        };
        let end = converse(&mut caged.line, &turn, thread, &mut stop).await;
        caged.line.close().await;
        Report::new(end, None)
    }
}

/// The name of the session, once Codex has agreed to our terms.
async fn greet(line: &mut super::Line, turn: &Turn) -> Result<String, End> {
    let not_ready = |fault: Fault| End::NotReady { detail: fault.text };
    let us =
        json!({"name": "aixlarity", "title": "Aixlarity", "version": env!("CARGO_PKG_VERSION")});
    line.settle("initialize", json!({"clientInfo": us}))
        .await
        .map_err(not_ready)?;
    line.tell("initialized", json!({})).await;
    let session = match &turn.input {
        Input::Start(_) => line
            .settle("thread/start", terms(turn))
            .await
            .map_err(not_ready)?,
        Input::Continue(_) | Input::Decide { .. } => {
            let known = known_session(turn).ok_or(End::SessionLost)?;
            let mut terms = terms(turn);
            terms["threadId"] = known.into();
            line.settle("thread/resume", terms)
                .await
                .map_err(|_| End::SessionLost)?
        }
    };
    // If it does not ask, nobody is asked, and that is the user's right.
    if session["approvalPolicy"] != "untrusted" {
        return Err(End::NotReady {
            detail: format!(
                "Codex does not want to ask before it runs commands (it answered {}), probably \
                 because of rules of your organization",
                session["approvalPolicy"]
            ),
        });
    }
    let thread = session["thread"]["id"].as_str().unwrap_or_default();
    keep_session(turn, thread).map_err(|error| End::NotReady {
        detail: format!("the name of the session cannot be kept: {error}"),
    })?;
    Ok(thread.to_string())
}

/// What the loop has to remember.
struct Talk<'a> {
    referee: Referee<'a>,
    turn: &'a Turn,
    thread: String,
    /// Codex' name for what it is working on now.
    now: Option<String>,
    /// Its calls, by their names: a request refers to them.
    calls: HashMap<String, Value>,
    /// The last thing it said.
    said: String,
    /// Words that were sent while it worked, until it confirms them.
    on_the_way: HashMap<u64, String>,
    resets_at: Option<u64>,
}

async fn converse(
    line: &mut super::Line,
    turn: &Turn,
    thread: String,
    stop: &mut watch::Receiver<bool>,
) -> End {
    let mut talk = Talk {
        referee: Referee::new(turn),
        turn,
        thread,
        now: None,
        calls: HashMap::new(),
        said: String::new(),
        on_the_way: HashMap::new(),
        resets_at: None,
    };
    let mut begun = talk.begin(line, &opening(&turn.input)).await;
    let mut stopped = false;
    let mut give_up: Option<Instant> = None;
    loop {
        let patience = async {
            match give_up {
                Some(time) => tokio::time::sleep_until(time).await,
                None => std::future::pending().await,
            }
        };
        let heard = tokio::select! {
            heard = line.hear() => heard,
            _ = told_to_stop(stop), if !stopped => {
                stopped = true;
                talk.interrupt(line).await;
                give_up = Some(Instant::now() + WIND_UP);
                continue;
            }
            _ = patience => return talk.referee.waits().unwrap_or(End::Interrupted),
        };
        match heard {
            Heard::Asked { id, method, params } => {
                let answer = talk.judge(&method, &params);
                line.answer(id, answer).await;
                if talk.referee.question.is_some() && give_up.is_none() {
                    talk.interrupt(line).await;
                    give_up = Some(Instant::now() + WIND_UP);
                } else if !stopped {
                    talk.pass_on_news(line).await;
                }
            }
            Heard::Answered { id, result } if id == begun => {
                if let Err(fault) = result {
                    return talk.failed(&json!({"message": fault.text}));
                }
            }
            Heard::Answered { id, result } => {
                let text = talk.on_the_way.remove(&id);
                if let (Some(text), Err(_)) = (text, result) {
                    // Too late for this one. It is said when Codex has finished.
                    talk.referee.unsaid.push(text);
                }
            }
            Heard::Told { method, params } if method == "turn/completed" => {
                if let Some(end) = talk.referee.waits() {
                    return end;
                }
                let done = &params["turn"];
                match done["status"].as_str() {
                    _ if stopped => return End::Interrupted,
                    Some("completed") => {}
                    Some("interrupted") => {
                        return End::Failed {
                            cause: Cause::Crashed,
                            detail: "Codex stopped in the middle".to_string(),
                        }
                    }
                    _ => return talk.failed(&done["error"]),
                }
                talk.now = None;
                talk.referee
                    .unsaid
                    .extend(talk.on_the_way.drain().map(|(_, text)| text));
                match talk.referee.news(false) {
                    Some(news) => begun = talk.begin(line, &news).await,
                    None => {
                        return End::Claimed {
                            summary: match turn.schema {
                                Some(_) => talk.said,
                                None => shorten(talk.said.trim(), SUMMARY),
                            },
                        }
                    }
                }
            }
            Heard::Told { method, params } => {
                talk.follow(&method, params);
                if method == "item/completed" && !stopped && give_up.is_none() {
                    talk.pass_on_news(line).await;
                }
            }
            Heard::Over => {
                return match talk.referee.waits() {
                    Some(end) => end,
                    None if stopped => End::Interrupted,
                    None => End::Failed {
                        cause: Cause::Crashed,
                        detail: last_words(turn, "Codex"),
                    },
                }
            }
        }
    }
}

impl Talk<'_> {
    async fn begin(&mut self, line: &mut super::Line, text: &str) -> u64 {
        let request = json!({
            "threadId": self.thread,
            "input": [{"type": "text", "text": text}],
            "approvalPolicy": "untrusted",
            // The truth: there is a cage around it that is not Codex' own.
            "sandboxPolicy": {"type": "externalSandbox", "networkAccess": "enabled"},
            "outputSchema": self.turn.schema,
        });
        line.ask("turn/start", request).await
    }

    async fn interrupt(&mut self, line: &mut super::Line) {
        if let Some(now) = &self.now {
            let which = json!({"threadId": self.thread, "turnId": now});
            line.ask("turn/interrupt", which).await;
        }
    }

    /// While it works, so that it does not go on in the wrong direction.
    async fn pass_on_news(&mut self, line: &mut super::Line) {
        let Some(now) = self.now.clone() else {
            return;
        };
        if let Some(news) = self.referee.news(true) {
            let request = json!({
                "threadId": self.thread,
                "expectedTurnId": now,
                "input": [{"type": "text", "text": news}],
            });
            let id = line.ask("turn/steer", request).await;
            self.on_the_way.insert(id, news);
        }
    }

    fn follow(&mut self, method: &str, mut params: Value) {
        match method {
            "turn/started" => {
                self.now = params["turn"]["id"].as_str().map(str::to_string);
            }
            "item/started" | "item/completed" => {
                let item = params["item"].take();
                let text = |name: &str| item[name].as_str().unwrap_or("").to_string();
                match (item["type"].as_str(), method) {
                    (Some("agentMessage"), "item/completed") => {
                        self.said = text("text");
                        if self.turn.schema.is_none() {
                            self.referee.note(Act::Say, &self.said);
                        }
                    }
                    (Some("commandExecution"), "item/started") => {
                        self.referee.note(Act::Run, &bare(&text("command")));
                    }
                    (Some("fileChange"), "item/started") => {
                        for path in changed(&item) {
                            self.referee.note(Act::Edit, &path);
                        }
                    }
                    _ => {}
                }
                if let Some(id) = item["id"].as_str().map(str::to_string) {
                    self.calls.insert(id, item);
                }
            }
            "account/rateLimits/updated" => {
                let limits = &params["rateLimits"];
                let full = ["primary", "secondary"]
                    .into_iter()
                    .filter(|name| limits[name]["usedPercent"].as_i64() >= Some(100));
                self.resets_at = full
                    .filter_map(|name| limits[name]["resetsAt"].as_u64())
                    .max()
                    .map(|seconds| seconds * 1000);
            }
            _ => {}
        }
    }

    fn judge(&mut self, method: &str, params: &Value) -> Result<Value, Fault> {
        let verdict = match method {
            "item/commandExecution/requestApproval" => {
                // Its own words for a call that it wants to repeat differently leave
                // the command out. Then it is the one it asked about before.
                let id = params["itemId"].as_str().unwrap_or("");
                let command = params["command"]
                    .as_str()
                    .or_else(|| self.calls.get(id)?["command"].as_str())
                    .map(bare);
                match command {
                    Some(command) => self.referee.judge(
                        "shell",
                        Action::Run {
                            command,
                            unsandboxed: false,
                        },
                    ),
                    None => Verdict::No,
                }
            }
            "item/fileChange/requestApproval" => {
                let id = params["itemId"].as_str().unwrap_or("");
                let paths = self.calls.get(id).map(changed).unwrap_or_default();
                let writes = paths
                    .into_iter()
                    .map(|path| Action::Write(self.turn.dir.join(path)))
                    .collect();
                self.referee.judge_all("edit", writes)
            }
            // Room for more than the ticket has.
            "item/permissions/requestApproval" => return Ok(json!({"permissions": {}})),
            other => return Err(Fault::no_such_method(other)),
        };
        Ok(json!({"decision": match verdict {
            Verdict::Go => "accept",
            Verdict::No => "decline",
            Verdict::Wait => "cancel",
        }}))
    }

    fn failed(&self, error: &Value) -> End {
        let detail = shorten(error["message"].as_str().unwrap_or("").trim(), SUMMARY);
        // Some are words, others an object with one entry.
        let info = &error["codexErrorInfo"];
        let kind = info
            .as_str()
            .or_else(|| info.as_object()?.keys().next().map(String::as_str))
            .unwrap_or("");
        match kind {
            "usageLimitExceeded" | "rateLimitExceeded" => End::RateLimited {
                until: self.resets_at,
                detail,
            },
            "serverOverloaded"
            | "internalServerError"
            | "httpConnectionFailed"
            | "responseStreamConnectionFailed"
            | "responseStreamDisconnected"
            | "responseTooManyFailedAttempts" => End::RateLimited {
                until: None,
                detail,
            },
            "unauthorized" | "modelNotFound" => End::NotReady { detail },
            kind if kind.ends_with("SpendLimitExceeded") => End::NotReady { detail },
            _ => End::Failed {
                cause: Cause::Crashed,
                detail,
            },
        }
    }
}

fn changed(item: &Value) -> Vec<String> {
    let changes = item["changes"].as_array().into_iter().flatten();
    changes
        .flat_map(|change| {
            // A file that is renamed is changed in two places.
            [&change["path"], &change["kind"]["move_path"]]
        })
        .filter_map(|path| path.as_str().map(str::to_string))
        .collect()
}

/// It names the shell as well: `/bin/zsh -lc 'cargo test'`. The rules and the user
/// want to see what it runs.
fn bare(command: &str) -> String {
    let words = shell_words(command);
    match words.as_deref() {
        Some([shell, option, script])
            if matches!(
                Path::new(shell).file_name().and_then(|name| name.to_str()),
                Some("sh" | "bash" | "zsh")
            ) && matches!(option.as_str(), "-c" | "-lc") =>
        {
            script.clone()
        }
        _ => command.to_string(),
    }
}

/// Splits what was quoted for a shell. `None` if there is anything in it that a shell
/// would do more with, so that nothing is ever shown shorter than it is.
fn shell_words(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        match c {
            ' ' => words.extend(word.take()),
            '\'' => {
                let word = word.get_or_insert_with(String::new);
                loop {
                    match rest.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_with(String::new);
                loop {
                    match rest.next()? {
                        '"' => break,
                        '\\' => match rest.next()? {
                            c @ ('"' | '\\' | '$' | '`') => word.push(c),
                            c => word.extend(['\\', c]),
                        },
                        '$' | '`' => return None,
                        c => word.push(c),
                    }
                }
            }
            '\\' => word.get_or_insert_with(String::new).push(rest.next()?),
            c if c.is_ascii_alphanumeric() || "/._-+=:@%,".contains(c) => {
                word.get_or_insert_with(String::new).push(c)
            }
            _ => return None,
        }
    }
    words.extend(word);
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shell_around_a_command_is_left_out() {
        for (command, is) in [
            ("/bin/zsh -lc 'cargo test && ls'", "cargo test && ls"),
            (
                r#"bash -c "git commit -m \"a b\"""#,
                r#"git commit -m "a b""#,
            ),
            (r"/bin/sh -c 'echo '\''hi'\'''", "echo 'hi'"),
            ("/bin/zsh -lc ls", "ls"),
            // More than one command, or something the shell fills in: shown as it is.
            ("bash -c 'ls'; rm -rf /", "bash -c 'ls'; rm -rf /"),
            (r#"bash -c "rm $HOME""#, r#"bash -c "rm $HOME""#),
            ("bash -c ls rm", "bash -c ls rm"),
            ("cargo test", "cargo test"),
        ] {
            assert_eq!(bare(command), is, "{command}");
        }
    }
}
