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

use super::bill::Bill;
use super::rpc::{Fault, Heard};
use super::{home, keep_session, known_session, last_words, opening, rules, start};
use super::{Outfit, Referee, Verdict};
use crate::goals::activity::Act;
use crate::goals::executor::{told_to_stop, End, Executor, Input, Obstacle, Report, Turn};
use crate::goals::gate::Action;
use crate::goals::journal::Cause;
use crate::goals::repo::shorten;
use crate::goals::spec::Funding;

/// As many as of Claude Code, for the same reason. Sixteen were tried with a real
/// model. The engine begins with fewer and slows down when OpenAI says so.
const MAX_WORKERS: usize = 20;
const WIND_UP: Duration = Duration::from_secs(10);
/// Longer than it takes to change to another network.
const NO_ANSWER: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 90 });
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
    "image_generation",
    "in_app_browser",
    "memories",
    // Until version 0.180. Now it is `agents.enabled`, and this changes nothing.
    "multi_agent",
];

const CERTIFICATES: &str = "CODEX_CA_CERTIFICATE";

#[derive(Clone, Debug)]
pub struct CodexExecutor {
    pub program: String,
    /// Where the user's own Codex keeps its login.
    pub user_home: Option<PathBuf>,
    pub funding: Option<Funding>,
}

impl CodexExecutor {
    pub fn new(funding: Option<Funding>) -> Self {
        let set = std::env::var_os("CODEX_HOME").map(PathBuf::from);
        Self {
            program: "codex".to_string(),
            funding,
            user_home: set.or_else(|| Some(crate::config::home_dir()?.join(".codex"))),
        }
    }

    fn login(&self) -> Option<PathBuf> {
        let file = self.user_home.as_ref()?.join("auth.json");
        fs::canonicalize(file).ok()
    }

    async fn ask(&self, args: &[&str]) -> io::Result<std::process::Output> {
        let mut command = tokio::process::Command::from(crate::programs::command(&self.program));
        if self.funding.is_some() {
            command
                .env_remove("OPENAI_API_KEY")
                .env_remove("CODEX_API_KEY");
        }
        command.args(args).kill_on_drop(true);
        tokio::time::timeout(GREETING, command.output())
            .await
            .map_err(|_| io::Error::other("no answer within a minute"))?
    }

    /// Only Codex exposes a supported, read-only quota request before
    /// starting a thread. No user input, cwd, conversation or trace is sent.
    pub(crate) async fn allowance(&self) -> Option<crate::goals::allocation::Window> {
        use std::process::Stdio;
        if self.funding != Some(Funding::Client) {
            return None;
        }
        let mut command = crate::programs::command(&self.program);
        command
            .arg("app-server")
            .current_dir(std::env::temp_dir())
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut line = super::Line::quiet(command).ok()?;
        let query = async {
            initialize(&mut line).await.ok()?;
            let account = line
                .settle("account/read", json!({"refreshToken": false}))
                .await
                .ok()?;
            if account["account"]["type"] != "chatgpt" {
                return None;
            }
            let now = crate::goals::journal::now_ms();
            let reply = line
                .settle("account/rateLimits/read", json!({}))
                .await
                .ok()?;
            let limits = reply["rateLimitsByLimitId"]
                .get("codex")
                .unwrap_or(&reply["rateLimits"]);
            crate::goals::allocation::Window::codex(limits, now)
        };
        let result = tokio::time::timeout(Duration::from_secs(4), query)
            .await
            .ok()
            .flatten();
        let _ = tokio::time::timeout(Duration::from_millis(500), line.close()).await;
        result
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
            variables: [
                Some(("CODEX_HOME", home.to_string_lossy().into_owned())),
                certificates().map(|file| (CERTIFICATES, file.to_string())),
            ]
            .into_iter()
            .flatten()
            .collect(),
            login: vec![login, lock],
        })
    }
}

/// Codex asks the keychain service of macOS whom to trust, and our cage keeps that
/// service away, because passwords are there as well. Without an answer Codex takes
/// OpenAI for a stranger. So it gets the list that comes with macOS, unless the user
/// has named one: https://developers.openai.com/codex/auth#custom-ca-bundles
fn certificates() -> Option<&'static str> {
    let named = [CERTIFICATES, "SSL_CERT_FILE"].map(std::env::var_os);
    let known = "/etc/ssl/cert.pem";
    (cfg!(target_os = "macos")
        && named.iter().flatten().all(|file| file.is_empty())
        && Path::new(known).exists())
    .then_some(known)
}

/// How a session is to be, new or continued.
fn terms(turn: &Turn) -> Value {
    // Agents of its own would come on top of the number that the user allows.
    let mut config = json!({"web_search": "disabled", "agents.enabled": false});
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
        if !signed_in
            .as_ref()
            .is_ok_and(|output| output.status.success())
        {
            return Err(Obstacle {
                says: "Codex is not signed in.".to_string(),
                command: Some("codex login"),
                page: Some(PAGE),
                help: None,
            });
        }
        if let (Some(source), Ok(output)) = (self.funding, signed_in) {
            // Only inspect the login kind. The rest may include account details.
            let supports = |bytes: &[u8]| {
                let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
                text.contains(match source {
                    Funding::Client => "logged in using chatgpt",
                    Funding::Api => "logged in using an api key",
                })
            };
            if !supports(&output.stderr) && !supports(&output.stdout) {
                return Err(source_problem(source).to_string().into());
            }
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

    /// From the best to the cheapest, as in https://developers.openai.com/codex/models.
    fn models(&self) -> &'static [&'static str] {
        &[
            "gpt-6.3-astra",
            "gpt-6.2-sol",
            "gpt-6.1-terra",
            "gpt-6-luna",
        ]
    }

    fn cheap_model(&self) -> Option<String> {
        Some("gpt-6-luna".to_string())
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
             whether it may be used for training. Costs count what OpenAI asks for the same \
             tokens through its API, also with a ChatGPT plan. For a model whose price is not \
             known here, they are estimates, and only the time limit stops an agent.",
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
        let greeting =
            tokio::time::timeout(GREETING, greet(&mut caged.line, &turn, self.funding)).await;
        let (thread, model) = match greeting {
            Ok(Ok(session)) => session,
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
        let begins = matches!(turn.input, Input::Start(_));
        let mut bill = Bill::new(&model, begins);
        let mut models = crate::goals::models::Readings::default();
        models.record(Some(&model));
        let mut window = None;
        let end = converse(
            &mut caged.line,
            &turn,
            thread,
            &mut bill,
            &mut stop,
            &mut window,
            &mut models,
        )
        .await;
        caged.line.close().await;
        let mut report = Report::new(end, bill.session_usd());
        report.window = window;
        report.models = models;
        report
    }
}

async fn initialize(line: &mut super::Line) -> Result<(), Fault> {
    let us =
        json!({"name": "aixlarity", "title": "Aixlarity", "version": env!("CARGO_PKG_VERSION")});
    line.settle("initialize", json!({"clientInfo": us})).await?;
    line.tell("initialized", json!({})).await;
    Ok(())
}

fn source_problem(source: Funding) -> &'static str {
    match source {
        Funding::Client => {
            "Codex requires a ChatGPT login. Check codex login status or select another tool."
        }
        Funding::Api => {
            "Codex requires an API key login. Check codex login status or select another tool."
        }
    }
}

/// The name of the session and of its model, once Codex has agreed to our terms.
async fn greet(
    line: &mut super::Line,
    turn: &Turn,
    funding: Option<Funding>,
) -> Result<(String, String), End> {
    let not_ready = |fault: Fault| End::NotReady { detail: fault.text };
    initialize(line).await.map_err(not_ready)?;
    if let Some(source) = funding {
        // Recheck the actual app-server account before thread/start or resume.
        // Unlike a login override, account/read does not change a saved login.
        let kind = match source {
            Funding::Client => "chatgpt",
            Funding::Api => "apiKey",
        };
        let account = line
            .private("account/read", json!({"refreshToken": false}))
            .await;
        if !account.is_ok_and(|reply| reply["account"]["type"] == kind) {
            return Err(End::NotReady {
                detail: source_problem(source).into(),
            });
        }
    }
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
    let model = session["model"].as_str().unwrap_or_default();
    Ok((thread.to_string(), model.to_string()))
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
    /// Since when it gets no answer from its service, and why.
    cut_off: Option<(Instant, String)>,
}

async fn converse(
    line: &mut super::Line,
    turn: &Turn,
    thread: String,
    bill: &mut Bill,
    stop: &mut watch::Receiver<bool>,
    window: &mut Option<super::super::allocation::Window>,
    models: &mut crate::goals::models::Readings,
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
        cut_off: None,
    };
    let mut begun = talk.begin(line, &opening(&turn.input)).await;
    let mut stopped = false;
    let mut broke = false;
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
            _ = patience => return match broke {
                true => over_budget(),
                false => talk.referee.waits().unwrap_or(End::Interrupted),
            },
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
            // About another session, whose end is not the end of this one.
            Heard::Told { params, .. }
                if params["threadId"]
                    .as_str()
                    .is_some_and(|it| it != talk.thread) => {}
            Heard::Told { method, params }
                if method == "model/rerouted" && params["threadId"] == talk.thread =>
            {
                models.rerouted = true;
                models.record(params["toModel"].as_str());
            }
            Heard::Told { method, params } if method == "turn/completed" => {
                if let Some(end) = talk.referee.waits() {
                    return end;
                }
                let done = &params["turn"];
                match done["status"].as_str() {
                    _ if stopped => return End::Interrupted,
                    Some("interrupted") if broke => return over_budget(),
                    Some("completed") => {}
                    Some("interrupted") => {
                        return End::Failed {
                            cause: Cause::Crashed,
                            detail: "Codex stopped in the middle".to_string(),
                        }
                    }
                    _ => return talk.failed(&done["error"]),
                }
                if let Err(reason) = crate::oversight::context::scan(&talk.said) {
                    return End::withheld(reason);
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
                                Some(_) if turn.expects_verdict() => talk.said,
                                Some(_) => without_nulls(&talk.said),
                                None => shorten(talk.said.trim(), SUMMARY),
                            },
                        }
                    }
                }
            }
            Heard::Told { method, params } if method == "thread/tokenUsage/updated" => {
                let now = talk.now.is_some() && params["turnId"].as_str() == talk.now.as_deref();
                bill.add(&params["tokenUsage"], now);
                if bill.is_over(turn.cap_usd) && give_up.is_none() {
                    broke = true;
                    talk.interrupt(line).await;
                    give_up = Some(Instant::now() + WIND_UP);
                }
            }
            Heard::Told { method, params } => {
                if method == "account/rateLimits/updated" {
                    *window = super::super::allocation::Window::codex(
                        &params["rateLimits"],
                        super::super::journal::now_ms(),
                    );
                }
                talk.follow(&method, params);
                // Only when another try has failed: silence may be a long thought.
                match &talk.cut_off {
                    Some((since, why))
                        if method == "error" && since.elapsed() >= NO_ANSWER && !stopped =>
                    {
                        return End::RateLimited {
                            until: None,
                            detail: why.clone(),
                        }
                    }
                    _ => {}
                }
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

/// OpenAI takes a format only if every field has to be there. What may be left out
/// becomes something that may be null:
/// https://developers.openai.com/api/docs/guides/structured-outputs#supported-schemas
fn strict(schema: &Value) -> Value {
    let mut schema = schema.clone();
    match &mut schema {
        Value::Array(items) => items.iter_mut().for_each(|item| *item = strict(item)),
        Value::Object(fields) => {
            fields.values_mut().for_each(|field| *field = strict(field));
            let required = fields.get("required").cloned().unwrap_or(json!([]));
            let Some(Value::Object(properties)) = fields.get_mut("properties") else {
                return schema;
            };
            for (name, property) in properties.iter_mut() {
                let required = required.as_array();
                if !required.is_some_and(|it| it.contains(&json!(name))) {
                    *property = json!({"anyOf": [property.take(), {"type": "null"}]});
                }
            }
            let names = json!(properties.keys().collect::<Vec<_>>());
            fields.insert("required".to_string(), names);
        }
        _ => {}
    }
    schema
}

/// The way back: what is null was left out.
fn without_nulls(answer: &str) -> String {
    fn clean(value: &mut Value) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(clean),
            Value::Object(fields) => {
                fields.retain(|_, field| !field.is_null());
                fields.values_mut().for_each(clean);
            }
            _ => {}
        }
    }
    match serde_json::from_str::<Value>(answer) {
        Ok(mut value) => {
            clean(&mut value);
            value.to_string()
        }
        // Whoever asked says what is wrong with it.
        Err(_) => answer.to_string(),
    }
}

fn over_budget() -> End {
    End::Failed {
        cause: Cause::OverBudget,
        detail: "Codex reached the cost limit of this ticket".to_string(),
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
            "outputSchema": self.turn.schema.as_ref().map(strict),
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
        if method.starts_with("item/") {
            self.cut_off = None;
        }
        match method {
            // Codex tries for as long as it takes, which without a network is forever.
            "error" if params["willRetry"] == true => {
                let error = &params["error"];
                let why = [&error["additionalDetails"], &error["message"]]
                    .into_iter()
                    .find_map(Value::as_str)
                    .unwrap_or("");
                let why = format!("Codex cannot reach its service: {}", shorten(why, SUMMARY));
                if self.cut_off.is_none() {
                    self.referee.note(Act::Other, &why);
                }
                // The first reason is the best one. Later ones only say that it is over.
                self.cut_off.get_or_insert((Instant::now(), why));
            }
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
                    .map(|seconds| seconds.saturating_mul(1000));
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
        let message = error["message"].as_str().unwrap_or("").trim();
        if let Err(reason) = crate::oversight::context::scan(message) {
            return End::withheld(reason);
        }
        let detail = shorten(message, SUMMARY);
        // Some are words, others an object with one entry.
        let info = &error["codexErrorInfo"];
        let kind = info
            .as_str()
            .or_else(|| info.as_object()?.keys().next().map(String::as_str))
            .unwrap_or("");
        match kind {
            // OpenAI's own words name roles and scopes, but not where to change them.
            _ if detail.contains("api.responses.write") => End::NotReady {
                detail: "This OpenAI key may not use models. Allow it to write to \
                         \"Responses\" (/v1/responses) at https://platform.openai.com/api-keys, or \
                         use another key."
                    .to_string(),
            },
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
    use crate::goals::planner;

    /// What OpenAI refuses, by the rules it documents.
    fn refused(schema: &Value, at: &str, found: &mut Vec<String>) {
        if let Some(properties) = schema["properties"].as_object() {
            if schema["additionalProperties"] != false {
                found.push(format!("{at} is open"));
            }
            for (name, property) in properties {
                let required = schema["required"].as_array();
                if !required.is_some_and(|it| it.contains(&json!(name))) {
                    found.push(format!("{at}/{name} may be missing"));
                }
                refused(property, &format!("{at}/{name}"), found);
            }
        }
        refused_items(schema, at, found);
    }

    fn refused_items(schema: &Value, at: &str, found: &mut Vec<String>) {
        let kinds = schema["anyOf"].as_array().into_iter().flatten();
        for inner in kinds.chain(schema.get("items")) {
            refused(inner, at, found);
        }
    }

    #[test]
    fn openai_takes_the_format_of_a_plan() {
        let ours = planner::schema(true);
        let mut found = Vec::new();
        refused(&ours, "", &mut found);
        assert!(found.contains(&"/add/model may be missing".to_string()));
        found.clear();
        refused(&strict(&ours), "", &mut found);
        assert_eq!(found, Vec::<String>::new());

        let answer = r#"{"add":[{"id":"a","model":null,"checks":[{"timeout_seconds":null}]}]}"#;
        assert_eq!(
            without_nulls(answer),
            r#"{"add":[{"checks":[{}],"id":"a"}]}"#
        );
        assert_eq!(without_nulls("no plan"), "no plan");
    }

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
