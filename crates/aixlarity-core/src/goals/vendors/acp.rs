//! Agents that speak the Agent Client Protocol: Gemini CLI, Antigravity, Copilot CLI.
//!
//! The protocol (https://agentclientprotocol.com) comes from the makers of the Zed
//! editor. It lets a program that is not the agent's own screen give it work, and be
//! asked before it changes something. What the three do differently is a table here:
//! how they are started, which hosts they need, and where their key goes.
//!
//! Compared with Codex, one thing is missing: nothing can be said to an agent in the
//! middle of its work. Words of the user reach it as soon as it stops by itself.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::time::Instant;

use super::rpc::{Fault, Heard, Line};
use super::{agy, home, keep_session, known_session, last_words, opening, rules, start};
use super::{Outfit, Referee, Verdict};
use crate::goals::activity::Act;
use crate::goals::executor::{told_to_stop, End, Executor, Input, Obstacle, Report, Turn};
use crate::goals::gate::Action;
use crate::goals::help::Help;
use crate::goals::journal::Cause;
use crate::goals::launch::ApiKey;
use crate::goals::repo::shorten;
use crate::goals::spec::Funding;

const WIND_UP: Duration = Duration::from_secs(10);
const GREETING: Duration = Duration::from_secs(90);
const SUMMARY: usize = 4_000;
/// How often an agent that has finished is told what was refused. Some try the same
/// again and again.
const REMINDERS: u32 = 3;
/// What the protocol answers if nobody is signed in.
const SIGN_IN: i64 = -32000;

#[derive(Debug)]
enum Home {
    Variable(&'static str),
    Flag(&'static str),
}

/// One maker's program.
#[derive(Debug)]
pub struct Maker {
    pub id: &'static str,
    /// As people know it.
    pub name: &'static str,
    pub program: &'static str,
    pub arguments: &'static [&'static str],
    pub hosts: &'static [&'static str],
    /// What leads it to a folder of its own.
    home: Home,
    /// Where it looks for a key. The first one is what we set.
    pub keys: &'static [&'static str],
    pub key_from: &'static str,
    /// Where one gets such a key.
    key_page: &'static str,
    /// If there is one line for it that works on every computer.
    install: Option<&'static str>,
    page: &'static str,
    /// How it is to be asked to use the key, if it has to be asked.
    method: Option<&'static str>,
    /// Settings, for its own folder: file and content.
    settings: Option<(&'static str, &'static str)>,
    max_workers: usize,
    destination: &'static str,
}

pub static GEMINI: Maker = Maker {
    id: "gemini",
    name: "Gemini CLI",
    program: "gemini",
    arguments: &["--acp"],
    hosts: &["generativelanguage.googleapis.com"],
    home: Home::Variable("GEMINI_CLI_HOME"),
    keys: &["GEMINI_API_KEY"],
    key_from: "Google AI Studio",
    key_page: "https://aistudio.google.com/apikey",
    install: Some("npm install -g @google/gemini-cli"),
    page: "https://geminicli.com/docs/",
    method: Some("gemini-api-key"),
    settings: Some((
        ".gemini/settings.json",
        r#"{"security": {"auth": {"selectedType": "gemini-api-key"}},
 "privacy": {"usageStatisticsEnabled": false},
 "general": {"enableAutoUpdate": false},
 "tools": {"exclude": ["google_web_search", "web_fetch", "save_memory"]}}"#,
    )),
    max_workers: 8,
    destination:
        "What agents read is sent to Google. With a key without billing, Google may use it to \
         improve its products, and people may read it: give it no private project. Gemini CLI does \
         not say what a ticket costs, so costs are estimates here, and only the time limit stops \
         an agent.",
};

pub static ANTIGRAVITY: Maker = Maker {
    id: "antigravity",
    name: "Antigravity",
    program: "agy",
    arguments: &[
        "acp",
        "--disable-telemetry",
        "--include-default-customizations=false",
    ],
    hosts: &[
        "generativelanguage.googleapis.com",
        "cloudcode-pa.googleapis.com",
        "daily-cloudcode-pa.googleapis.com",
        "oauth2.googleapis.com",
    ],
    home: Home::Flag("--gemini-dir"),
    keys: &["GEMINI_API_KEY"],
    key_from: "Google AI Studio",
    key_page: "https://aistudio.google.com/apikey",
    install: None,
    page: "https://antigravity.google/docs/install/",
    method: Some("gemini-api-key"),
    settings: None,
    max_workers: 8,
    destination:
        "What agents read is sent to Google. With a key without billing, Google may use it to \
         improve its products, and people may read it: give it no private project. Antigravity \
         does not say what a ticket costs, so costs are estimates here, and only the time limit \
         stops an agent.",
};

pub static COPILOT: Maker = Maker {
    id: "copilot",
    name: "Copilot CLI",
    program: "copilot",
    arguments: &["--acp"],
    hosts: &["api.github.com", "github.com", "*.githubcopilot.com"],
    home: Home::Variable("COPILOT_HOME"),
    keys: &["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"],
    key_from: "GitHub",
    key_page: "https://github.com/settings/personal-access-tokens/new",
    install: Some("npm install -g @github/copilot"),
    page: "https://docs.github.com/en/copilot/how-tos/copilot-cli",
    method: None,
    settings: None,
    max_workers: 4,
    destination:
        "What agents read is sent to GitHub and to the makers of the models that Copilot uses. The \
         settings of your Copilot plan decide what may be done with it. Copilot does not say what \
         a ticket costs, so costs are estimates here, and only the time limit stops an agent.",
};

#[derive(Clone, Debug)]
pub struct AcpExecutor {
    pub maker: &'static Maker,
    /// Differs from the maker's only in tests.
    pub program: String,
    pub key: Option<ApiKey>,
    pub funding: Option<Funding>,
}

impl AcpExecutor {
    fn local_antigravity(&self) -> bool {
        cfg!(target_os = "macos")
            && self.maker.id == ANTIGRAVITY.id
            && self.funding != Some(Funding::Api)
            && self.key().is_none()
    }

    pub fn new(maker: &'static Maker, key: Option<ApiKey>, funding: Option<Funding>) -> Self {
        Self {
            maker,
            program: maker.program.to_string(),
            funding,
            key,
        }
    }

    /// What the user typed counts more than what lies around.
    fn key(&self) -> Option<String> {
        if self.funding == Some(Funding::Client) && self.maker.id != COPILOT.id {
            return None;
        }
        let typed = self.key.as_ref().map(|key| key.reveal().to_string());
        typed.or_else(|| {
            let mut found = self
                .maker
                .keys
                .iter()
                .filter_map(|name| std::env::var(name).ok());
            found.find(|key| !key.trim().is_empty())
        })
    }

    fn outfit(&self, turn: &Turn) -> io::Result<Outfit<'_>> {
        let maker = self.maker;
        let home = home(turn);
        if let Some((file, content)) = maker.settings {
            let file = home.join(file);
            fs::create_dir_all(file.parent().expect("it lies in the folder"))?;
            fs::write(file, content)?;
        }
        let home = home.to_string_lossy().into_owned();
        let mut arguments: Vec<String> = maker.arguments.iter().map(|it| it.to_string()).collect();
        let mut variables = Vec::new();
        match maker.home {
            Home::Variable(name) => variables.push((name, home)),
            Home::Flag(flag) => arguments.extend([flag.to_string(), home]),
        }
        variables.extend(self.key().map(|key| (maker.keys[0], key)));
        Ok(Outfit {
            program: &self.program,
            arguments,
            hosts: maker.hosts,
            variables,
            login: Vec::new(),
        })
    }

    async fn greet(
        &self,
        line: &mut Line,
        turn: &Turn,
        models: &mut crate::goals::models::Readings,
    ) -> Result<String, End> {
        let using_key = self.key().is_some();
        let not_ready = |fault: Fault| End::NotReady {
            detail: match fault.code {
                SIGN_IN if !using_key && self.id() == ANTIGRAVITY.id => {
                    "Antigravity needs a new login. Run agy login, then resume.".to_string()
                }
                SIGN_IN => format!(
                    "{} does not accept the key from {}: {}",
                    self.maker.name, self.maker.key_from, fault.text
                ),
                _ => fault.text,
            },
        };
        let us = json!({
            "protocolVersion": 1,
            // It works with the files itself, inside its cage, like everything it runs.
            "clientCapabilities": {
                "fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false,
            },
            "clientInfo": {
                "name": "aixlarity", "title": "Aixlarity", "version": env!("CARGO_PKG_VERSION"),
            },
        });
        let them = line.settle("initialize", us).await.map_err(not_ready)?;
        if them["protocolVersion"] != 1 {
            return Err(End::NotReady {
                detail: format!(
                    "{} speaks version {} of the Agent Client Protocol, and this program version 1",
                    self.maker.name, them["protocolVersion"]
                ),
            });
        }
        let offers = |method: &str| {
            let methods = them["authMethods"].as_array();
            methods.is_some_and(|all| all.iter().any(|one| one["id"] == method))
        };
        // agy can reuse its own login on session/new. Asking to authenticate
        // with a nonexistent Gemini key would override the user's sign-in.
        if let Some(method) = self
            .maker
            .method
            .filter(|method| using_key && offers(method))
        {
            line.settle("authenticate", json!({"methodId": method}))
                .await
                .map_err(not_ready)?;
        }
        let cwd = if self.local_antigravity() {
            agy::workspace(turn)
        } else {
            turn.dir.clone()
        };
        let mut terms = json!({"cwd": cwd, "mcpServers": []});
        let mut selected;
        let session = match &turn.input {
            Input::Start(_) => {
                let new = line.settle("session/new", terms).await.map_err(not_ready)?;
                let session = new["sessionId"].as_str().unwrap_or_default().to_string();
                selected = new;
                keep_session(turn, &session).map_err(|error| End::NotReady {
                    detail: format!("the name of the session cannot be kept: {error}"),
                })?;
                session
            }
            Input::Continue(_) | Input::Decide { .. } => {
                let known = known_session(turn).ok_or(End::SessionLost)?;
                let can = &them["agentCapabilities"];
                // To load repeats all that was said, which nobody here needs.
                let method = match &can["sessionCapabilities"]["resume"] {
                    Value::Null if can["loadSession"] == true => "session/load",
                    Value::Null => return Err(End::SessionLost),
                    _ => "session/resume",
                };
                terms["sessionId"] = known.clone().into();
                selected = line
                    .settle(method, terms)
                    .await
                    .map_err(|_| End::SessionLost)?;
                known
            }
        };
        if let Some(model) = &turn.model {
            let choice = json!({"sessionId": session, "modelId": model});
            selected = line
                .settle("session/set_model", choice)
                .await
                .map_err(|fault| End::NotReady {
                    detail: format!(
                        "{} cannot use the model '{model}': {}",
                        self.maker.name, fault.text
                    ),
                })?;
        }
        // The original default is stale after set_model. An empty
        // acknowledgement is not evidence of the requested identity.
        record_models(&selected, models);
        Ok(session)
    }
}

#[async_trait::async_trait]
impl Executor for AcpExecutor {
    fn id(&self) -> &'static str {
        self.maker.id
    }

    fn max_workers(&self) -> usize {
        self.maker.max_workers
    }

    fn survives_restart(&self) -> bool {
        true
    }

    async fn ready(&self) -> Result<String, Obstacle> {
        let name = self.maker.name;
        let mut command = tokio::process::Command::from(crate::programs::command(&self.program));
        if self.funding == Some(Funding::Client) {
            command
                .env_remove("GEMINI_API_KEY")
                .env_remove("GOOGLE_API_KEY");
        }
        command.arg("--version").kill_on_drop(true);
        let version = tokio::time::timeout(Duration::from_secs(60), command.output())
            .await
            .map_err(|_| format!("{name} does not answer"))?
            .map_err(|error| match error.kind() {
                io::ErrorKind::NotFound => Obstacle {
                    says: format!("{name} is not installed on this computer."),
                    command: self.maker.install,
                    page: Some(self.maker.page),
                    help: None,
                },
                _ => format!("{name} does not start: {error}").into(),
            })?;
        if !version.status.success() {
            let output = String::from_utf8_lossy(&version.stderr);
            return Err(format!("{name} does not start: {}", output.trim()).into());
        }
        if self.local_antigravity() {
            // Only the exit status belongs here. Leave account details, token
            // refresh and the browser-based login to the installed program.
            let mut login = tokio::process::Command::from(crate::programs::command(&self.program));
            login
                .env_remove("GEMINI_API_KEY")
                .env_remove("GOOGLE_API_KEY");
            login.args(["login", "--status"]).kill_on_drop(true);
            let result = tokio::time::timeout(Duration::from_secs(10), login.output()).await;
            if !matches!(result, Ok(Ok(output)) if output.status.success()) {
                return Err(Obstacle {
                    says: "Antigravity is not signed in. Sign in, or use an API key.".into(),
                    command: Some("agy login"),
                    page: Some(self.maker.page),
                    help: Help::sign_in(),
                });
            }
        } else if self.key().is_none() {
            return Err(Obstacle {
                says: format!("{name} needs a key from {} here.", self.maker.key_from),
                command: None,
                page: Some(self.maker.key_page),
                help: None,
            });
        }
        let version = String::from_utf8_lossy(&version.stdout);
        Ok(version.lines().next().unwrap_or("").trim().to_string())
    }

    fn restrictions(&self) -> Option<String> {
        let maker = self.maker;
        let words = [
            maker.hosts.join(" "),
            maker.arguments.join(" "),
            if self.local_antigravity() {
                agy::restrictions()
            } else {
                String::new()
            },
            maker
                .settings
                .map_or("", |(_, content)| content)
                .to_string(),
        ];
        Some(rules(maker.id, &words))
    }

    fn key_from(&self) -> Option<&'static str> {
        Some(self.maker.key_from)
    }

    fn destination(&self) -> Option<&'static str> {
        Some(self.maker.destination)
    }

    async fn run_turn(&self, mut turn: Turn, mut stop: watch::Receiver<bool>) -> Report {
        let name = self.maker.name;
        // agy starts its own language server on a fresh loopback port even
        // for read-only ACP sessions. Keep pre-existing listeners off limits
        // just as for a ticket that starts a test server.
        let local = self.local_antigravity();
        let caged = if local {
            agy::start(&turn, &self.program).await
        } else {
            turn.own_ports |= self.id() == ANTIGRAVITY.id;
            match self.outfit(&turn) {
                Ok(outfit) => start(&turn, outfit).await,
                Err(error) => Err(error),
            }
        };
        let mut caged = match caged {
            Ok(caged) => caged,
            Err(error) => {
                let detail = format!("{name} could not be started: {error}");
                return Report::new(End::NotReady { detail }, Some(0.0));
            }
        };
        let _note = turn.running.note(caged.line.group.id());
        let mut models = crate::goals::models::Readings::default();
        let greeting = self.greet(&mut caged.line, &turn, &mut models);
        let session = match tokio::time::timeout(GREETING, greeting).await {
            Ok(Ok(session)) => session,
            Ok(Err(end)) => {
                caged.line.close().await;
                let end = match end {
                    End::NotReady { detail } if detail.is_empty() => End::NotReady {
                        detail: last_words(&turn, name),
                    },
                    end => end,
                };
                return Report::new(end, Some(0.0));
            }
            Err(_) => {
                let detail = format!("{name} did not answer within a minute and a half");
                return Report::new(End::NotReady { detail }, Some(0.0));
            }
        };
        let mut talk = Talk {
            models,
            local,
            referee: Referee::new(&turn),
            turn: &turn,
            name,
            session,
            calls: HashMap::new(),
            said: String::new(),
            usd: None,
        };
        let end = talk.converse(&mut caged.line, &mut stop).await;
        caged.line.close().await;
        let mut report = Report::new(end, talk.usd);
        report.models = talk.models;
        report
    }
}

fn record_models(data: &Value, models: &mut crate::goals::models::Readings) {
    models.record(data["models"]["currentModelId"].as_str());
    if let Some(options) = data["configOptions"].as_array() {
        for option in options
            .iter()
            .filter(|option| option["category"] == "model" || option["id"] == "model")
        {
            models.record(option["currentValue"].as_str());
        }
    }
}

struct Talk<'a> {
    models: crate::goals::models::Readings,
    local: bool,
    referee: Referee<'a>,
    turn: &'a Turn,
    name: &'static str,
    session: String,
    /// What it has said about its calls so far. Every message has only what is new.
    calls: HashMap<String, Value>,
    /// Its words since the last call: they come in pieces.
    said: String,
    usd: Option<f64>,
}

impl Talk<'_> {
    async fn converse(&mut self, line: &mut Line, stop: &mut watch::Receiver<bool>) -> End {
        let mut text = opening(&self.turn.input);
        if self.local {
            text.push_str(agy::TOOLS);
        }
        if let Some(schema) = &self.turn.schema {
            text.push_str(&format!(
                "\n\nYour last message must be JSON of this shape and nothing else, without a \
                 fence around it:\n\n{schema}"
            ));
        }
        let mut begun = self.begin(line, &text).await;
        let mut stopped = false;
        let mut reminders = 0;
        let mut before = String::new();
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
                    self.cancel(line).await;
                    give_up = Some(Instant::now() + WIND_UP);
                    continue;
                }
                _ = patience => return self.referee.waits().unwrap_or(End::Interrupted),
            };
            match heard {
                Heard::Asked { id, method, params } => {
                    let answer = match method.as_str() {
                        // Whatever it still wants to do, it is not to begin with it.
                        "session/request_permission" if stopped || self.local => Ok(cancelled()),
                        "session/request_permission" => Ok(self.judge(&params)),
                        other => Err(Fault::no_such_method(other)),
                    };
                    line.answer(id, answer).await;
                    if self.referee.question.is_some() && give_up.is_none() {
                        self.cancel(line).await;
                        give_up = Some(Instant::now() + WIND_UP);
                    }
                }
                Heard::Answered { id, result } if id == begun => {
                    let mut said = self.tell_people();
                    if said.is_empty() {
                        // It was told something and had nothing to add.
                        said.clone_from(&before);
                    }
                    before.clone_from(&said);
                    if let Some(end) = self.referee.waits() {
                        return end;
                    }
                    if stopped {
                        return End::Interrupted;
                    }
                    let reason = match result {
                        Ok(result) => result["stopReason"].as_str().unwrap_or("").to_string(),
                        Err(fault) => return self.failed(&fault),
                    };
                    // Stop before local action dispatch, reminders, loose
                    // JSON repair or shortening the reply for the journal.
                    if reason == "refusal" {
                        return End::withheld(crate::oversight::context::Reason::Refusal);
                    }
                    if let Err(reason) = crate::oversight::context::scan(&said) {
                        return End::withheld(reason);
                    }
                    if self.local && reason == "end_turn" {
                        let response = tokio::select! {
                            result = agy::respond(&mut self.referee, &said) => result,
                            _ = told_to_stop(stop) => return End::Interrupted,
                        };
                        if let Some(results) = response {
                            if let Some(end) = self.referee.waits() {
                                return end;
                            }
                            self.referee.unsaid.push(results);
                            before.clear();
                        }
                    }
                    let had_refusals = !self.referee.refusals.is_empty();
                    if had_refusals {
                        reminders += 1;
                    }
                    if reminders > REMINDERS {
                        self.referee.refusals.clear();
                    }
                    if let Some(news) = self.referee.news(false) {
                        begun = self.begin(line, &news).await;
                        continue;
                    }
                    let detail = match reason.as_str() {
                        "end_turn" => {
                            return End::Claimed {
                                summary: match self.turn.schema {
                                    Some(_) if self.turn.expects_verdict() => said,
                                    Some(_) => bare_json(&said).to_string(),
                                    None => shorten(&said, SUMMARY),
                                },
                            }
                        }
                        "max_tokens" => "it reached the most that it may write in one go",
                        "max_turn_requests" => "it reached the most steps that it may take",
                        _ => "it stopped in the middle",
                    };
                    return End::Failed {
                        cause: Cause::Crashed,
                        detail: format!("{}: {detail}. {said}", self.name),
                    };
                }
                Heard::Answered { .. } => {}
                Heard::Told { method, params } if method == "session/update" => {
                    self.follow(params);
                }
                Heard::Told { .. } => {}
                Heard::Over => {
                    return match self.referee.waits() {
                        Some(end) => end,
                        None if stopped => End::Interrupted,
                        None => End::Failed {
                            cause: Cause::Crashed,
                            detail: last_words(self.turn, self.name),
                        },
                    }
                }
            }
        }
    }

    async fn begin(&self, line: &mut Line, text: &str) -> u64 {
        let prompt = json!([{"type": "text", "text": text}]);
        line.ask(
            "session/prompt",
            json!({"sessionId": self.session, "prompt": prompt}),
        )
        .await
    }

    async fn cancel(&self, line: &mut Line) {
        line.tell("session/cancel", json!({"sessionId": self.session}))
            .await;
    }

    fn follow(&mut self, mut params: Value) {
        if params["sessionId"]
            .as_str()
            .is_some_and(|id| id != self.session)
        {
            return;
        }
        let mut update = params["update"].take();
        match update["sessionUpdate"].as_str() {
            Some("config_option_update") => record_models(&update, &mut self.models),
            Some("agent_message_chunk") => {
                self.said
                    .push_str(update["content"]["text"].as_str().unwrap_or(""));
            }
            Some("tool_call" | "tool_call_update") => {
                self.tell_people();
                if let Some(id) = update["toolCallId"].as_str().map(str::to_string) {
                    let is_new = !self.calls.contains_key(&id);
                    let call = self.learn(&id, update.take());
                    if is_new {
                        self.tell_call(&call);
                    }
                }
            }
            Some("usage_update") if update["cost"]["currency"] == "USD" => {
                self.usd = update["cost"]["amount"].as_f64().or(self.usd);
            }
            _ => {}
        }
    }

    fn learn(&mut self, id: &str, news: Value) -> Value {
        let known = self.calls.entry(id.to_string()).or_insert(json!({}));
        if let (Some(known), Value::Object(news)) = (known.as_object_mut(), news) {
            known.extend(news.into_iter().filter(|(_, value)| !value.is_null()));
        }
        known.clone()
    }

    /// Words before a call are what it says about it. What comes last is its result.
    fn tell_people(&mut self) -> String {
        let said = std::mem::take(&mut self.said).trim().to_string();
        // Host action envelopes can contain the entire new file. The activity
        // feed already gets the checked operation and path from the referee.
        if self.turn.schema.is_none() && !(self.local && said.contains("\"actions\"")) {
            self.referee.note(Act::Say, &said);
        }
        said
    }

    fn tell_call(&self, call: &Value) {
        match call["kind"].as_str() {
            Some("execute") => self.referee.note(Act::Run, &command(call)),
            Some("edit" | "delete" | "move") => {
                for path in paths(call) {
                    self.referee.note(Act::Edit, &path);
                }
            }
            Some("read") => {
                for path in paths(call) {
                    self.referee.note(Act::Read, &path);
                }
            }
            _ => {}
        }
    }

    fn judge(&mut self, params: &Value) -> Value {
        let id = params["toolCall"]["toolCallId"].as_str().unwrap_or("");
        let call = self.learn(id, params["toolCall"].clone());
        let paths = |action: fn(std::path::PathBuf) -> Action| {
            let paths = paths(&call).into_iter();
            paths.map(|path| action(self.turn.dir.join(path))).collect()
        };
        let kind = call["kind"].as_str().unwrap_or("");
        let (tool, actions): (_, Vec<Action>) = match kind {
            "execute" => (
                "shell",
                vec![Action::Run {
                    command: command(&call),
                    unsandboxed: false,
                }],
            ),
            "edit" | "delete" | "move" => ("edit", paths(Action::Write)),
            "read" | "search" => ("read", paths(Action::Read)),
            _ => {
                let title = call["title"].as_str().unwrap_or(kind).to_string();
                ("other", vec![Action::Other(title)])
            }
        };
        let verdict = match (tool, actions.is_empty()) {
            // To look around in the project.
            ("read", true) => Verdict::Go,
            _ => self.referee.judge_all(tool, actions),
        };
        // Only answers that count once: "always" is not ours to give.
        let wanted = match verdict {
            Verdict::Go => "allow_once",
            Verdict::No => "reject_once",
            Verdict::Wait => return cancelled(),
        };
        let options = params["options"].as_array().into_iter().flatten();
        match options.clone().find(|option| option["kind"] == wanted) {
            Some(option) => {
                json!({"outcome": {"outcome": "selected", "optionId": option["optionId"]}})
            }
            None => cancelled(),
        }
    }

    fn failed(&self, fault: &Fault) -> End {
        let mut detail = fault.text.clone();
        if let Some(more) = fault.data["details"].as_str().or(fault.data.as_str()) {
            detail = format!("{detail}: {more}");
        }
        if let Err(reason) = crate::oversight::context::scan(&detail) {
            return End::withheld(reason);
        }
        let detail = shorten(detail.trim(), SUMMARY);
        let low = detail.to_lowercase();
        let tells = |signs: &[&str]| signs.iter().any(|sign| low.contains(sign));
        // The protocol has a number for a missing login and for nothing else that
        // matters here, so the words have to do.
        if fault.code == SIGN_IN || tells(&["api key not valid", "unauthorized", "401"]) {
            return End::NotReady { detail };
        }
        if fault.code == 429
            || tells(&[
                "quota",
                "rate limit",
                "resource_exhausted",
                "overloaded",
                "429",
                "503",
            ])
        {
            return End::RateLimited {
                until: None,
                detail,
            };
        }
        End::Failed {
            cause: Cause::Crashed,
            detail: match detail.is_empty() {
                true => last_words(self.turn, self.name),
                false => detail,
            },
        }
    }
}

fn cancelled() -> Value {
    json!({"outcome": {"outcome": "cancelled"}})
}

/// Some put it into the input of the tool, others show it as the title.
fn command(call: &Value) -> String {
    let input = &call["rawInput"];
    let given = [&input["command"], &input["cmd"], &input["CommandLine"]]
        .into_iter()
        .find(|it| !it.is_null());
    match given {
        Some(Value::String(command)) => command.clone(),
        Some(Value::Array(words)) => {
            let words = words.iter().filter_map(Value::as_str);
            words
                .map(crate::programs::quoted)
                .collect::<Vec<_>>()
                .join(" ")
        }
        _ => {
            let title = call["title"].as_str().unwrap_or("").trim();
            title
                .strip_prefix('`')
                .and_then(|title| title.strip_suffix('`'))
                .unwrap_or(title)
                .to_string()
        }
    }
}

/// Every file that a call names, wherever it names it.
fn paths(call: &Value) -> Vec<String> {
    let list = |name: &str| call[name].as_array().cloned().unwrap_or_default();
    let mut paths: Vec<String> = [list("locations"), list("content")]
        .concat()
        .iter()
        .filter_map(|one| one["path"].as_str())
        .filter(|path| !Path::new(path).as_os_str().is_empty())
        .map(str::to_string)
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// Models like to put a fence around JSON, whatever they are told.
fn bare_json(text: &str) -> &str {
    match (text.find('{'), text.rfind('}')) {
        (Some(from), Some(to)) if from < to => &text[from..=to],
        _ => text.trim(),
    }
}
