//! Claude Code as a worker.
//!
//! This starts the `claude` program the user installed and signed in to, in the
//! documented print mode, and changes nothing about it. Aixlarity never sees,
//! stores or passes on a login (docs/project-definition.md, section 2). An API key
//! that the user types into our screen goes to this program and nowhere else.
//!
//! Three documented features do the work:
//!
//! - `--session-id` and `--resume`: a turn is one process, and the session
//!   outlives it. Nothing is lost while a ticket waits, and nothing runs.
//! - A `PreToolUse` hook asks our gate before every tool call. If the gate says
//!   "defer", the process ends with the call pending, and resuming the session
//!   later runs exactly that call. Its answer can also carry a message from the
//!   user, which the agent then reads next to the result of the call.
//! - The sandbox around shell commands, set up so that it must work, cannot be
//!   skipped, and reaches only the hosts of the ticket.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;
use tokio::time::Instant;

use super::activity::{self, Act};
use super::executor::{told_to_stop, End, Executor, Input, Obstacle, Report, Turn};
use super::gate::{high_impact, Action, Policy, Ruling};
use super::help::Help;
use super::journal::{now_ms, Ask, Cause, Step};
use super::launch::Means;
use super::mail;
use super::process::{Group, Signal};
use super::prompts;
use super::repo::{beside, shorten};
use super::sandbox::{credential_paths, is_secret_variable};
use super::spec::{Funding, HighRisk, Mandate};
use super::store::Running;

/// Up to here one person can still follow what happens (section 8 of the
/// definition). More needs the sandbox test and the plan view of later phases.
const MAX_WORKERS: usize = 20;
/// Enough for an interrupted agent to save its session and report its cost.
const WIND_UP: Duration = Duration::from_secs(10);
const SUMMARY: usize = 4_000;
/// Characters for messages from the user in one answer of the gate. Claude Code
/// cuts off what is longer than 10,000, and there may be a reminder as well.
const MESSAGES: usize = 9_000;
/// What its maker tells people to do.
const INSTALL: &str = "curl -fsSL https://claude.ai/install.sh | bash";
const SETUP: &str = "https://code.claude.com/docs/en/setup";

/// Where Claude Code looks for a key. In print mode it comes before a login.
const KEY: &str = "ANTHROPIC_API_KEY";
const ANTHROPIC: &str = "https://api.anthropic.com";

#[derive(Clone, Debug)]
pub struct ClaudeExecutor {
    program: String,
    /// The policy file is added to the gate as its last argument.
    means: Means,
}

impl ClaudeExecutor {
    pub fn new(means: Means) -> Self {
        Self {
            program: "claude".to_string(),
            means,
        }
    }

    fn command(&self, environment: &[(OsString, String)]) -> std::process::Command {
        let mut command = crate::programs::command(&self.program);
        command.envs(environment.iter().cloned());
        // Started from inside a Claude Code session, we inherit variables that
        // describe that session. They would make the new one part of it.
        if std::env::var_os("CLAUDECODE").is_some() {
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().starts_with("CLAUDE") {
                    command.env_remove(name);
                }
            }
        }
        // Claude Code print mode prefers environment credentials to OAuth.
        // Never let a key configured for a different goal win that race.
        if self.means.funding == Some(Funding::Client) {
            for name in [
                KEY,
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_BASE_URL",
                "CLAUDE_CODE_USE_BEDROCK",
                "CLAUDE_CODE_USE_VERTEX",
                "CLAUDE_CODE_USE_FOUNDRY",
                "ANTHROPIC_PROFILE",
                "ANTHROPIC_FEDERATION_RULE_ID",
            ] {
                command.env_remove(name);
            }
        } else if let Some(key) = &self.means.key {
            // This one would come first, and the user has just said which to use.
            command.env_remove("ANTHROPIC_AUTH_TOKEN");
            command.env(KEY, key.reveal());
        }
        // An `@` in a ticket is text, not a request to attach a file. And what
        // one worker noticed must not silently steer the others.
        command
            .env("CLAUDE_CODE_DISABLE_FILE_MENTIONS", "1")
            .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
            .stdin(Stdio::null());
        command
    }

    async fn ask(&self, args: &[&str]) -> io::Result<std::process::Output> {
        let mut command = tokio::process::Command::from(self.command(&[]));
        if self.means.funding.is_some() && args.first() == Some(&"auth") {
            command.args(["--setting-sources", "user"]);
        }
        command.args(args).kill_on_drop(true);
        tokio::time::timeout(Duration::from_secs(60), command.output())
            .await
            .map_err(|_| io::Error::other("no answer within a minute"))?
    }

    fn settings(&self, turn: &Turn, policy: &Path) -> Value {
        let gate = &self.means.gate;
        let (program, arguments) = gate.split_first().expect("the gate is a program");
        let mut arguments = arguments.to_vec();
        arguments.push(policy.to_string_lossy().into_owned());
        // Commands need most of the environment, but not the user's tokens.
        let mut secrets: Vec<String> = std::env::vars_os()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| is_secret_variable(name))
            .collect();
        secrets.extend(self.means.key.iter().map(|_| KEY.to_string()));
        secrets.sort();
        secrets.dedup();
        let mut network = json!({
            "strictAllowlist": true, "allowedDomains": turn.mandate.network,
        });
        if turn.local_ports {
            network["allowLocalBinding"] = json!(true);
        }
        json!({
            "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{
                "type": "command", "command": program, "args": arguments, "timeout": 60,
                // A gate that crashes or hangs must not open the way.
                "onFailure": "block",
            }]}]},
            "sandbox": {
                "enabled": true,
                "failIfUnavailable": true,
                "allowUnsandboxedCommands": false,
                // Every command goes through the gate, also a harmless one.
                "autoAllowBashIfSandboxed": false,
                "network": network,
                "filesystem": {"denyRead": credential_paths()},
                "credentials": {"envVars": secrets.iter()
                    .map(|name| json!({"name": name, "mode": "deny"}))
                    .collect::<Vec<_>>()},
            },
            "permissions": {"blockWritesOutsideWorkingDirectories": true},
        })
    }

    fn start(&self, turn: &Turn) -> io::Result<Group> {
        let policy_file = beside(&turn.records, "policy.json");
        let settings_file = beside(&turn.records, "settings.json");
        let policy = Policy::new(turn, now_ms(), beside(&turn.records, "calls.jsonl"));
        fs::write(&policy_file, serde_json::to_vec_pretty(&policy)?)?;
        let settings = self.settings(turn, &policy_file);
        fs::write(&settings_file, serde_json::to_vec_pretty(&settings)?)?;

        let mut command = self.command(&turn.environment);
        if self.means.funding.is_some() {
            // Local project settings cannot change the chosen billing account.
            // Managed rules and our explicit per-turn settings still apply.
            command.args(["--setting-sources", "user"]);
        }
        command
            .args(arguments(turn, &settings_file))
            .current_dir(&turn.dir)
            // A pipe on purpose: if we disappear, the agent notices at its next
            // message and ends, instead of working on for nobody.
            .stdout(Stdio::piped())
            .stderr(fs::File::create(turn_file(turn, "err"))?);
        if message(&turn.input).is_some() {
            command.stdin(Stdio::piped());
        }
        Group::spawn(command)
    }
}

/// The restrictions in here are what the sandbox test vouches for.
fn arguments(turn: &Turn, settings: &Path) -> Vec<String> {
    let session = match turn.input {
        Input::Start(_) => "--session-id",
        Input::Continue(_) | Input::Decide { .. } => "--resume",
    };
    let budget = format!("{:.4}", turn.cap_usd);
    let settings = settings.to_string_lossy();
    // A planner reads and thinks; it has nothing to write.
    let tools = match turn.schema {
        Some(_) => "Bash,Read",
        None => "Bash,Read,Edit,Write",
    };
    let mut arguments: Vec<String> = [
        "-p",
        session,
        &turn.session,
        "--settings",
        &settings,
        "--permission-mode",
        "default",
        // No connectors: they act outside the sandbox and the ticket.
        "--strict-mcp-config",
        "--tools",
        tools,
        "--disallowedTools",
        "mcp__*",
        "--max-budget-usd",
        &budget,
        "--output-format",
        "stream-json",
        "--verbose",
    ]
    .map(str::to_string)
    .to_vec();
    if let Some(model) = &turn.model {
        arguments.extend(["--model".to_string(), model.clone()]);
    }
    if let Some(schema) = &turn.schema {
        arguments.extend(["--json-schema".to_string(), schema.to_string()]);
    }
    arguments
}

/// A pending call continues only if the session is resumed without a message.
fn message(input: &Input) -> Option<&str> {
    match input {
        Input::Start(text) | Input::Continue(text) => Some(text),
        Input::Decide { .. } => None,
    }
}

fn turn_file(turn: &Turn, ending: &str) -> PathBuf {
    beside(&turn.records, &format!("{}.{ending}", turn.step.turn))
}

#[async_trait::async_trait]
impl Executor for ClaudeExecutor {
    fn id(&self) -> &'static str {
        "claude"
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
                    says: "Claude Code is not installed on this computer.".to_string(),
                    command: Some(INSTALL),
                    page: Some(SETUP),
                    help: Some(Help::Install),
                },
                _ => format!("Claude Code does not start: {error}").into(),
            })?;
        if !version.status.success() {
            let output = String::from_utf8_lossy(&version.stderr);
            return Err(format!("Claude Code does not start: {}", output.trim()).into());
        }
        // Prints who is signed in as well. That is not looked at.
        let status = self
            .ask(&["auth", "status"])
            .await
            .ok()
            .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok())
            .unwrap_or_default();
        if status["loggedIn"] == false {
            return Err(Obstacle {
                says: "Claude Code is not signed in. Sign in, or use an API key.".to_string(),
                command: Some("claude auth login"),
                page: Some(SETUP),
                help: Help::sign_in(),
            });
        }
        if let Some(source) = self.means.funding {
            let method = status["authMethod"].as_str();
            let matches = match source {
                Funding::Client => {
                    matches!(method, Some("claude.ai" | "oauth_token"))
                        && status["apiKeySource"] != KEY
                }
                Funding::Api if self.means.key.is_some() => {
                    method == Some("api_key") && status["apiKeySource"] == KEY
                }
                Funding::Api => {
                    matches!(method, Some("api_key" | "api_key_helper" | "third_party"))
                }
            };
            if !matches || status["loggedIn"] != true {
                return Err(Obstacle {
                    says: match source {
                        Funding::Client => "Claude Code needs a client login for this goal. No API key will be used.",
                        Funding::Api => "Claude Code needs an API credential for this goal.",
                    }.into(),
                    command: (source == Funding::Client).then_some("claude auth login"),
                    page: Some(SETUP),
                    help: (source == Funding::Client).then(Help::sign_in).flatten(),
                });
            }
        }
        // It says so for any key, right or wrong.
        if status["apiKeySource"] == KEY && status["apiProvider"] == "firstParty" {
            let base = std::env::var("ANTHROPIC_BASE_URL").unwrap_or(ANTHROPIC.to_string());
            let own = std::env::var(KEY).unwrap_or_default();
            let (key, whose) = match &self.means.key {
                Some(key) => (key.reveal(), "this API key"),
                None => (own.as_str(), "the API key in ANTHROPIC_API_KEY"),
            };
            if is_refused(&base, key).await {
                return Err(format!(
                    "Anthropic does not accept {whose}. Copy it again, all of it, or use another one"
                )
                .into());
            }
        }
        Ok(String::from_utf8_lossy(&version.stdout).trim().to_string())
    }

    fn restrictions(&self) -> Option<String> {
        // A made-up turn, so that only a change of the rules changes the text.
        let turn = Turn {
            step: Step {
                ticket: String::new(),
                attempt: 1,
                turn: 1,
            },
            round: 1,
            dir: PathBuf::new(),
            session: String::new(),
            input: Input::Start(String::new()),
            instructions: String::new(),
            model: None,
            mandate: Mandate {
                write: Vec::new(),
                unlock: Vec::new(),
                network: Vec::new(),
                high_risk: HighRisk::Ask,
                budget_usd: None,
                timeout_seconds: None,
            },
            protected: Vec::new(),
            local_ports: false,
            own_ports: false,
            cap_usd: 0.0,
            deadline: 0,
            records: PathBuf::new(),
            running: Running::nowhere(),
            environment: Vec::new(),
            schema: None,
        };
        let rules = Self::new(Means {
            funding: None,
            gate: vec!["gate".to_string()],
            key: None,
        });
        let mut settings = rules.settings(&turn, Path::new(""));
        // Which tokens are in the environment differs from shell to shell.
        settings["sandbox"]["credentials"] = Value::Null;
        let sources = if self.means.funding.is_some() {
            "user"
        } else {
            ""
        };
        Some(format!(
            "{:?}\n{settings}{sources}",
            arguments(&turn, Path::new(""))
        ))
    }

    /// Claude Code's own short names. They follow the newest version.
    fn models(&self) -> &'static [&'static str] {
        &["fable", "opus", "sonnet", "haiku"]
    }

    fn cheap_model(&self) -> Option<String> {
        Some("haiku".to_string())
    }

    fn key_from(&self) -> Option<&'static str> {
        Some("Anthropic")
    }

    /// From https://code.claude.com/docs/en/data-usage on 2026-12-24. To name only
    /// the user's own case we would have to look into their login.
    fn destination(&self) -> Option<&'static str> {
        Some(
            "What agents read is sent to Anthropic, or to the cloud provider that your Claude \
             Code is set up for. With a Free, Pro, Max or Ultra plan, the privacy settings of \
             your Claude account decide whether it may be used for training.",
        )
    }

    async fn run_turn(&self, turn: Turn, mut stop: watch::Receiver<bool>) -> Report {
        let mut group = match self.start(&turn) {
            Ok(group) => group,
            Err(error) => {
                let detail = format!("Claude Code could not be started: {error}");
                return Report::new(End::NotReady { detail }, Some(0.0));
            }
        };
        let _note = turn.running.note(group.id());
        if let (Some(mut stdin), Some(text)) = (group.child.stdin.take(), message(&turn.input)) {
            // An agent that ends early closes this; its result says why.
            let _ = stdin.write_all(text.as_bytes()).await;
        }

        let stdout = group.child.stdout.take().expect("stdout is a pipe");
        let mut stdout = BufReader::new(stdout);
        let mut copy = fs::File::create(turn_file(&turn, "jsonl")).ok();
        let mut stream = Stream::default();
        // Claude Code reports the real path, which can differ on macOS.
        let homes = [turn.dir.canonicalize().ok(), Some(turn.dir.clone())];
        let mut line = Vec::new();
        let mut stopped = false;
        let mut ended = false;
        let mut give_up: Option<Instant> = None;
        loop {
            let patience = async {
                match give_up {
                    Some(time) => tokio::time::sleep_until(time).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                // What was read so far stays in `line` if another branch wins.
                read = stdout.read_until(b'\n', &mut line) => {
                    if !matches!(read, Ok(1..)) {
                        break;
                    }
                    if let Some(copy) = &mut copy {
                        let _ = copy.write_all(&line);
                    }
                    for (act, text) in stream.read(&line) {
                        let path = Path::new(&text);
                        let inside = homes.iter().flatten().find_map(|home| {
                            path.strip_prefix(home).ok()
                        });
                        turn.note(act, &inside.unwrap_or(path).to_string_lossy());
                    }
                    line.clear();
                    if stream.result.is_some() && give_up.is_none() {
                        give_up = Some(Instant::now() + WIND_UP);
                    }
                }
                _ = told_to_stop(&mut stop), if !stopped => {
                    stopped = true;
                    group.signal(Signal::Interrupt);
                    give_up = Some(Instant::now() + WIND_UP);
                }
                // Something it started may keep the output open after it ended.
                _ = group.child.wait(), if !ended => {
                    ended = true;
                    give_up = Some(Instant::now() + Duration::from_secs(1));
                }
                _ = patience => break,
            }
        }
        // It closed its output, so it is about to end. If not, it is killed.
        let _ = tokio::time::timeout(Duration::from_secs(5), group.wait()).await;
        let errors = fs::read_to_string(turn_file(&turn, "err")).unwrap_or_default();
        stream.report(stopped, &errors)
    }
}

/// What matters in Claude Code's `stream-json` output.
#[derive(Debug, Default)]
struct Stream {
    models: super::models::Readings,
    window: Option<super::allocation::Window>,
    started: bool,
    result: Option<Value>,
    /// A usage limit was reached; ends at this time if known.
    limit: Option<Option<u64>>,
    /// Last reason for which it had to repeat a request.
    trouble: Option<String>,
}

impl Stream {
    /// Returns what the agent did, if this line says so.
    fn read(&mut self, line: &[u8]) -> Vec<(Act, String)> {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return Vec::new();
        };
        let acts = acts(&message);
        match (message["type"].as_str(), message["subtype"].as_str()) {
            (Some("system"), Some("init")) => {
                self.started = true;
                self.models.record(message["model"].as_str());
            }
            // A child tool run may legitimately use another model. Only
            // collect top-level protocol metadata, never tool result text.
            (Some("assistant"), _) if message["parent_tool_use_id"].is_null() => {
                self.models.record(message["message"]["model"].as_str());
            }
            (Some("system"), Some("api_retry")) => {
                self.trouble = message["error"].as_str().map(str::to_string);
            }
            (Some("rate_limit_event"), _) => {
                let info = &message["rate_limit_info"];
                self.window = info["utilization"].as_f64().and_then(|fraction| {
                    super::allocation::Window::from_usage(
                        fraction * 100.0,
                        info["resetsAt"].as_u64(),
                        super::journal::now_ms(),
                    )
                });
                self.limit = (info["status"] == "rejected").then(|| {
                    info["resetsAt"]
                        .as_u64()
                        .map(|seconds| seconds.saturating_mul(1000))
                });
            }
            (Some("result"), _) => self.result = Some(message),
            _ => {}
        }
        acts
    }

    fn report(&self, stopped: bool, errors: &str) -> Report {
        // Counts the whole session, also after `--resume`.
        let usd = self
            .result
            .as_ref()
            .and_then(|result| result["total_cost_usd"].as_f64());
        let nothing_happened = !self.started && self.result.is_none();
        let usd = usd.or(nothing_happened.then_some(0.0));
        let mut report = Report::new(self.end(stopped, errors), usd);
        report.window = self.window;
        report.models = self.models.clone();
        report
    }

    fn end(&self, stopped: bool, errors: &str) -> End {
        let result = self.result.as_ref().unwrap_or(&Value::Null);
        if result["stop_reason"] == "refusal" || result["subtype"] == "refusal" {
            return End::withheld(crate::oversight::context::Reason::Refusal);
        }
        if result["stop_reason"] == "tool_deferred" {
            return End::Asked(ask(&result["deferred_tool_use"]));
        }
        let text = result["result"].as_str().unwrap_or("").trim();
        if let Err(reason) = crate::oversight::context::scan(text) {
            return End::withheld(reason);
        }
        if result["subtype"] == "success" && result["is_error"] != true {
            return End::Claimed {
                summary: match &result["structured_output"] {
                    Value::Null => shorten(text, SUMMARY),
                    answer => answer.to_string(),
                },
            };
        }
        if stopped {
            return End::Interrupted;
        }

        let mut said: Vec<&str> = vec![text];
        said.extend(
            result["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
        said.retain(|part| !part.is_empty());
        let said = said.join("\n");
        // Hints that have nothing to do with this end go to stderr as well.
        let detail = match said.is_empty() {
            true => errors.trim(),
            false => &said,
        };
        if let Err(reason) = crate::oversight::context::scan(detail) {
            return End::withheld(reason);
        }
        let detail = shorten(detail, SUMMARY);
        let tells = |sign: &str| said.contains(sign) || errors.contains(sign);
        if tells("No conversation found") {
            return End::SessionLost;
        }

        let status = result["api_error_status"].as_u64().unwrap_or(0);
        let trouble = self.trouble.as_deref().unwrap_or("");
        let login = ["/login", "Invalid API key", "Credit balance"];
        if matches!(status, 401..=403)
            || matches!(trouble, "authentication_failed" | "billing_error")
            || login.into_iter().any(tells)
        {
            return End::NotReady { detail };
        }
        // Limits and outages pass. They say nothing about the ticket.
        if self.limit.is_some()
            || status == 429
            || status >= 500
            || matches!(trouble, "rate_limit" | "overloaded" | "server_error")
        {
            return End::RateLimited {
                until: self.limit.flatten(),
                detail,
            };
        }
        if !self.started {
            // Bad option, no sandbox, broken installation: the next ticket
            // would end the same way.
            let detail = match detail.is_empty() {
                true => "Claude Code ended before it began".to_string(),
                false => detail,
            };
            return End::NotReady { detail };
        }
        let cause = match result["subtype"].as_str() {
            Some("error_max_budget_usd") => Cause::OverBudget,
            _ => Cause::Crashed,
        };
        End::Failed { cause, detail }
    }
}

/// Claude Code finds out by itself that a key is wrong, but tries for some minutes
/// first. A list of the models costs nothing and tells at once. No answer or
/// another one proves nothing, because gateways do not always have that list.
/// https://platform.claude.com/docs/en/api/models/list
async fn is_refused(base: &str, key: &str) -> bool {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return false;
    };
    let request = client
        .get(format!("{}/v1/models?limit=1", base.trim_end_matches('/')))
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01");
    matches!(request.send().await, Ok(answer) if answer.status() == 401)
}

/// Tool calls and spoken text of one message, in vendor-neutral words.
fn acts(message: &Value) -> Vec<(Act, String)> {
    if message["type"] != "assistant" {
        return Vec::new();
    }
    let blocks = message["message"]["content"].as_array();
    let act = |block: &Value| {
        let input = |name: &str| block["input"][name].as_str().map(str::to_string);
        match block["type"].as_str()? {
            "text" => Some((Act::Say, block["text"].as_str()?.trim().to_string())),
            "tool_use" => match block["name"].as_str()? {
                "Read" => Some((Act::Read, input("file_path")?)),
                "Edit" | "Write" => Some((Act::Edit, input("file_path")?)),
                "Bash" => Some((Act::Run, input("command")?)),
                "StructuredOutput" => None,
                other => Some((Act::Other, other.to_string())),
            },
            _ => None,
        }
    };
    let blocks = blocks.into_iter().flatten().filter_map(act);
    blocks.filter(|(_, text)| !text.is_empty()).collect()
}

fn ask(call: &Value) -> Ask {
    let (action, cause) = match call["input"]["command"].as_str() {
        Some(command) => (command.to_string(), high_impact(command).join(", ")),
        None => (call["input"].to_string(), "unusual tool".to_string()),
    };
    Ask {
        call: call["id"].as_str().unwrap_or("").to_string(),
        tool: call["name"].as_str().unwrap_or("").to_string(),
        action,
        cause,
    }
}

/// Answer one `PreToolUse` hook call: JSON in, JSON out.
pub fn answer_hook(policy_file: &Path, input: &str) -> io::Result<String> {
    let policy = Policy::load(policy_file)?;
    let call: Value = serde_json::from_str(input)?;
    let argument = |name: &str| call["tool_input"][name].as_str();
    let path = |name: &str| argument(name).map(|path| policy.dir.join(path));
    let action = match call["tool_name"].as_str().unwrap_or("") {
        "Read" => path("file_path").map(Action::Read),
        "Glob" | "Grep" => Some(Action::Read(path("path").unwrap_or(policy.dir.clone()))),
        "Edit" | "Write" => path("file_path").map(Action::Write),
        "NotebookEdit" => path("notebook_path").map(Action::Write),
        "Bash" => argument("command").map(|command| Action::Run {
            command: command.to_string(),
            unsandboxed: call["tool_input"]["dangerouslyDisableSandbox"] == true,
        }),
        "StructuredOutput" => Some(Action::Answer),
        _ => None,
    }
    .unwrap_or_else(|| Action::Other(call["tool_name"].as_str().unwrap_or("").to_string()));

    let now = now_ms();
    let ruling = policy.rule(call["tool_use_id"].as_str().unwrap_or(""), &action);
    // No record, no permission: an error here blocks the call.
    policy.log(now, &action, &ruling)?;
    let (decision, reason) = match &ruling {
        Ruling::Allow => ("allow", None),
        Ruling::Deny(reason) => ("deny", Some(reason.as_str())),
        Ruling::Ask(cause) => ("defer", Some(cause.as_str())),
    };
    let mut output = json!({"hookEventName": "PreToolUse", "permissionDecision": decision});
    if let Some(reason) = reason {
        output["permissionDecisionReason"] = reason.into();
    }
    // A call that waits for the user ends the turn, and nobody would read it.
    let messages = match ruling {
        Ruling::Ask(_) => Vec::new(),
        _ => mail::take(&policy.records, MESSAGES),
    };
    let mut context: Vec<String> = policy.time_left(now).into_iter().collect();
    if !messages.is_empty() {
        let texts: Vec<&str> = messages.iter().map(|one| one.text.as_str()).collect();
        activity::note(&policy.records, policy.turn, Act::Hear, &texts.join("\n"));
        context.push(prompts::aside(&messages));
    }
    if !context.is_empty() {
        output["additionalContext"] = context.join("\n\n").into();
    }
    Ok(json!({ "hookSpecificOutput": output }).to_string())
}

#[cfg(test)]
mod tests;
