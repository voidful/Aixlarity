use std::process::Stdio;
use tokio::io::AsyncBufReadExt;
use tokio::io::BufReader;
use tokio::process::Command;

use crate::agent::{AgentMessage, AgentRunOptions, PermissionLevel};
use crate::programs::{self, resolve_binary};

/// Default timeout for external CLI calls (1 hour).
/// Set high to support long-running autonomous agent tasks.
/// Prevents truly-stuck CLIs from hanging forever, but gives
/// complex multi-file tasks plenty of room to complete.
const CLI_TIMEOUT_SECS: u64 = 3600;

/// Lines from stderr that are just CLI noise and should be suppressed.
fn is_noise(line: &str) -> bool {
    let l = line.trim();
    l.contains("no stdin data received")
        || l.contains("proceeding without it")
        || l.contains("redirect stdin explicitly")
        || l.starts_with("Warning: no stdin")
}

/// Upper bound for the conversation excerpt handed to a CLI that starts fresh.
const HANDOFF_MAX_CHARS: usize = 16_000;

/// How to launch one external agent for one turn.
///
/// Building this is kept separate from spawning it so the safety-relevant part
/// (which permission flags a vendor CLI is started with) is a pure function
/// that tests can check exhaustively without any CLI installed.
#[derive(Debug)]
struct Invocation {
    /// CLI name to resolve to a binary: "claude", "codex" or "gemini".
    program: &'static str,
    args: Vec<String>,
    /// Vendor session this run belongs to, when the CLI lets us choose it.
    session_id: Option<String>,
}

/// Split the provider's model field: "engine" or "engine:submodel".
/// Examples: "claude", "claude:opus", "gemini:gemini-2.5-flash".
pub(super) fn parse_engine(model: &str) -> (&str, Option<&str>) {
    match model.split_once(':') {
        Some((engine, sub)) => (engine, Some(sub.trim()).filter(|s| !s.is_empty())),
        None => (model, None),
    }
}

/// Decide the arguments for one external agent run.
///
/// Two rules hold for every engine and every permission level:
///
/// 1. Never pass a flag that skips the vendor's own permission checks
///    (`bypassPermissions`, `--yolo`, `danger-full-access`, ...). Nobody can
///    answer a prompt in a headless run, so an action that needs approval is
///    denied by the CLI. That is the safe direction: `full-auto` promises that
///    high-impact actions still stop, and we cannot see or gate the tool calls
///    of an external agent from here. The mode is always passed explicitly so
///    a permissive default in the user's own CLI config does not leak in.
/// 2. Never continue "the most recent" conversation (`--continue`,
///    `--resume latest`). With several agents in one directory that can be
///    another agent's conversation, or the user's own. Only an exact session
///    id is resumed; otherwise the run starts fresh with a written handoff.
fn build_invocation(
    options: &AgentRunOptions,
    messages: &[AgentMessage],
    resume: Option<&str>,
) -> anyhow::Result<Invocation> {
    let (engine, sub_model) = parse_engine(&options.provider.model);
    let read_only =
        options.planning || matches!(options.sandbox, crate::config::SandboxPolicy::ReadOnly);

    let mut args: Vec<String> = Vec::new();
    let mut push = |parts: &[&str]| args.extend(parts.iter().map(|part| part.to_string()));

    let (program, session_id) = match engine {
        "claude" => {
            // `dontAsk` denies whatever would have prompted. `acceptEdits` adds
            // file edits; other shell commands need a rule in the user's own
            // Claude settings.
            let mode = match options.permission {
                _ if read_only => "plan",
                PermissionLevel::Suggest => "dontAsk",
                PermissionLevel::AutoEdit | PermissionLevel::FullAuto => "acceptEdits",
            };
            let prompt = match resume {
                Some(_) => latest_user_message(options, messages),
                None => handoff_prompt(options, messages),
            };
            push(&["-p", &prompt]);
            if let Some(model) = sub_model {
                push(&["--model", model]);
            }
            push(&["--permission-mode", mode]);

            let session_id = match resume {
                Some(id) => {
                    push(&["--resume", id]);
                    id.to_string()
                }
                None => {
                    let id = uuid::Uuid::new_v4().to_string();
                    push(&["--session-id", &id]);
                    id
                }
            };
            ("claude", Some(session_id))
        }
        "codex" => {
            // `codex exec` never prompts, so its sandbox is what limits it.
            let sandbox = match options.permission {
                _ if read_only => "read-only",
                PermissionLevel::Suggest => "read-only",
                PermissionLevel::AutoEdit | PermissionLevel::FullAuto => "workspace-write",
            };
            push(&["exec"]);
            if let Some(model) = sub_model {
                push(&["--model", model]);
            }
            push(&["--sandbox", sandbox]);
            // The workspace may not be in Codex's own trust store yet; this only
            // skips the "is this a git repo" check, not the sandbox.
            push(&["--skip-git-repo-check"]);
            push(&[&handoff_prompt(options, messages)]);
            ("codex", None)
        }
        "gemini" => {
            let mode = match options.permission {
                _ if read_only => "plan",
                PermissionLevel::Suggest => "default",
                PermissionLevel::AutoEdit | PermissionLevel::FullAuto => "auto_edit",
            };
            push(&["-p", &handoff_prompt(options, messages)]);
            if let Some(model) = sub_model {
                push(&["--model", model]);
            }
            push(&["--approval-mode", mode]);
            if matches!(options.sandbox, crate::config::SandboxPolicy::Off) {
                push(&["--sandbox", "false"]);
            }
            ("gemini", None)
        }
        other => anyhow::bail!(
            "Unsupported external CLI engine '{}'. Use claude, codex or gemini.",
            other
        ),
    };

    Ok(Invocation {
        program,
        args,
        session_id,
    })
}

fn latest_user_message(options: &AgentRunOptions, messages: &[AgentMessage]) -> String {
    messages
        .iter()
        .rfind(|m| m.role == "user")
        .map(|m| m.content.clone())
        .unwrap_or_else(|| options.initial_prompt.clone())
}

/// Prompt for a run that starts a new vendor conversation. Without this, an
/// agent joining mid-conversation (after a provider switch, a fork, or on a CLI
/// we do not resume) would only see the latest message and lose the context.
fn handoff_prompt(options: &AgentRunOptions, messages: &[AgentMessage]) -> String {
    let latest = latest_user_message(options, messages);
    let history_end = messages.iter().rposition(|m| m.role == "user").unwrap_or(0);

    // Newest first, so the cap drops the oldest turns.
    let mut kept = Vec::new();
    let mut used = 0;
    for message in messages[..history_end].iter().rev() {
        let content = message.content.trim();
        if content.is_empty() || !matches!(message.role.as_str(), "user" | "assistant") {
            continue;
        }
        let entry = format!("[{}]\n{}", message.role, content);
        let room = HANDOFF_MAX_CHARS - used;
        let length = entry.chars().count();
        if length > room {
            let head: String = entry.chars().take(room).collect();
            kept.push(format!("{}\n[cut here; earlier messages omitted]", head));
            break;
        }
        used += length;
        kept.push(entry);
    }
    if kept.is_empty() {
        return latest;
    }
    kept.reverse();
    format!(
        "Earlier conversation, for context only:\n\n{}\n\n---\n\nCurrent request:\n\n{}",
        kept.join("\n\n"),
        latest
    )
}

/// Run one turn on an external agent. The returned id is the vendor session to
/// resume next turn, and is only set when the run succeeded.
pub(super) async fn call_external_cli(
    options: &AgentRunOptions,
    messages: &[AgentMessage],
) -> anyhow::Result<(AgentMessage, (usize, usize), Option<String>)> {
    let (engine, _) = parse_engine(&options.provider.model);
    let resume = options
        .external_session
        .as_ref()
        .filter(|session| session.engine == engine)
        .map(|session| session.session_id.as_str());

    let mut invocation = build_invocation(options, messages, resume)?;
    let mut output = run_invocation(options, &invocation).await?;

    // The CLI may have cleaned up the conversation since the last turn. It
    // rejects the id before doing any work, so starting over is safe.
    if resume.is_some() && output.session_is_gone() {
        eprintln!("[external-cli] saved session no longer exists; starting a new one");
        invocation = build_invocation(options, messages, None)?;
        output = run_invocation(options, &invocation).await?;
    }

    let session_id = invocation.session_id.filter(|_| output.success);
    let message = AgentMessage {
        role: "assistant".to_string(),
        content: render_output(options, &output),
        tool_calls: None,
        tool_call_id: None,
        attachments: None,
    };
    Ok((message, (0, 0), session_id))
}

/// What Claude Code prints to stderr when `--resume` names an unknown session.
const SESSION_NOT_FOUND: &str = "No conversation found with session ID";

/// Raw result of one CLI process.
struct CliOutput {
    binary: String,
    stdout: String,
    stderr: String,
    success: bool,
    /// Exit status text, or `None` when the run timed out and was killed.
    status: Option<String>,
}

impl CliOutput {
    fn session_is_gone(&self) -> bool {
        !self.success && self.stderr.contains(SESSION_NOT_FOUND)
    }
}

async fn run_invocation(
    options: &AgentRunOptions,
    invocation: &Invocation,
) -> anyhow::Result<CliOutput> {
    let binary = resolve_binary(invocation.program);
    // Arguments carry the whole prompt, so log only what is being launched.
    eprintln!("[external-cli] spawning: {}", binary);

    let mut child = Command::from(programs::command(invocation.program))
        .args(&invocation.args)
        .current_dir(&options.workspace_root)
        // Pipe /dev/null into stdin to suppress "no stdin data" warnings
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("Failed to spawn {}: {}", binary, e))?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    let mut stdout_reader = BufReader::new(stdout).lines();
    let mut stderr_reader = BufReader::new(stderr).lines();

    let mut final_response = String::new();
    let mut stderr_buffer = String::new();

    let mut child_exited = false;
    let mut grace_period_started = false;
    let grace_duration = std::time::Duration::from_millis(150);
    let mut grace_sleep = Box::pin(tokio::time::sleep(std::time::Duration::from_secs(86400))); // Sleep forever initially

    // Wrap the read loop in a timeout to prevent the daemon from hanging
    // indefinitely when a CLI is stuck (e.g. Claude connecting to a dead
    // auth proxy, or Gemini waiting for interactive input).
    let read_result =
        tokio::time::timeout(std::time::Duration::from_secs(CLI_TIMEOUT_SECS), async {
            loop {
                tokio::select! {
                    Ok(Some(line)) = stdout_reader.next_line() => {
                        // Filter noise from stdout too (some CLIs write warnings to stdout)
                        if is_noise(&line) {
                            continue;
                        }
                        final_response.push_str(&line);
                        final_response.push('\n');

                        if let Some(cb) = &options.stream_handler {
                            (cb.0)(format!("{}\n", line));
                        }
                    }
                    Ok(Some(line)) = stderr_reader.next_line() => {
                        // Only forward meaningful stderr lines, suppress noise
                        if !is_noise(&line) {
                            eprintln!("[external-cli stderr] {}", line);
                            stderr_buffer.push_str(&line);
                            stderr_buffer.push('\n');
                        }
                    }
                    _ = child.wait(), if !child_exited => {
                        child_exited = true;
                    }
                    _ = &mut grace_sleep, if grace_period_started => {
                        // Grace period ended. Break the loop even if stdout is still open.
                        break;
                    }
                    else => break, // EOF reached on both streams
                }

                if child_exited && !grace_period_started {
                    grace_period_started = true;
                    // Reset the sleep to the grace duration
                    grace_sleep
                        .as_mut()
                        .reset(tokio::time::Instant::now() + grace_duration);
                }
            }
        })
        .await;

    if read_result.is_err() {
        // Timeout — kill the child process
        let _ = child.kill().await;
        return Ok(CliOutput {
            binary,
            stdout: final_response,
            stderr: stderr_buffer,
            success: false,
            status: None,
        });
    }

    let status = child.wait().await?;
    Ok(CliOutput {
        binary,
        stdout: final_response,
        stderr: stderr_buffer,
        success: status.success(),
        status: Some(status.to_string()),
    })
}

/// Turn a finished process into the assistant message, adding diagnostics when
/// it failed. Diagnostics are also streamed so the UI shows them immediately.
fn render_output(options: &AgentRunOptions, output: &CliOutput) -> String {
    let stream = |text: &str| {
        if let Some(cb) = &options.stream_handler {
            (cb.0)(text.to_string());
        }
    };
    let mut response = output.stdout.clone();

    match &output.status {
        None => {
            let timeout_msg = format!(
                "\n⚠️ External CLI `{}` timed out after {}s with no response.\n\
                 Possible causes:\n\
                 • Claude: check ~/.claude/settings.json — if ANTHROPIC_BASE_URL points to a local proxy, make sure it is running\n\
                 • Gemini: ensure you are authenticated (`gemini auth login`)\n\
                 • Network connectivity issues\n",
                output.binary, CLI_TIMEOUT_SECS
            );
            stream(&timeout_msg);
            response.push_str(&timeout_msg);
        }
        Some(status) if !output.success => {
            response.push_str(&format!("\n[Process exited with status {}]\n", status));
            if !output.stderr.trim().is_empty() {
                let logs = format!("\n### 🚨 CLI Error Logs:\n```\n{}```\n", output.stderr);
                stream(&logs);
                response.push_str(&logs);
            }
        }
        Some(_) => {}
    }

    if !response.trim().is_empty() {
        return response;
    }
    format!(
        "⚠️ `{}` produced no output.\n\n\
         **Troubleshooting:**\n\
         • **Claude**: Check `~/.claude/settings.json`. If `ANTHROPIC_BASE_URL` is set to a local proxy (e.g. `http://127.0.0.1:15721`), that proxy must be running. Remove the setting or set `ANTHROPIC_API_KEY` directly.\n\
         • **Gemini**: Run `gemini auth login` in a terminal first. Also ensure `node` is accessible.\n\
         • **Codex**: Run `codex auth login` in a terminal first.\n",
        output.binary
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SandboxPolicy;
    use crate::providers::{ProviderFamily, ProviderProfile, ProviderProtocol, ProviderSource};

    const ENGINES: [&str; 3] = ["claude", "codex", "gemini"];
    const SESSION: &str = "11111111-2222-4333-8444-555555555555";

    fn options(model: &str) -> AgentRunOptions {
        let provider = ProviderProfile {
            id: "engine-test".to_string(),
            family: ProviderFamily::ExternalCli,
            protocol: ProviderProtocol::ExternalCliStream,
            label: "test".to_string(),
            api_base: "local".to_string(),
            api_key_env: String::new(),
            model: model.to_string(),
            best_for: String::new(),
            strengths: Vec::new(),
            supports_multimodal: false,
            supports_grounding: false,
            source: ProviderSource::BuiltIn,
        };
        AgentRunOptions::with_defaults(
            provider,
            std::path::PathBuf::from("."),
            "do the task".to_string(),
            String::new(),
        )
    }

    fn message(role: &str, content: &str) -> AgentMessage {
        AgentMessage {
            role: role.to_string(),
            content: content.to_string(),
            tool_calls: None,
            tool_call_id: None,
            attachments: None,
        }
    }

    /// The value following `flag`, so tests check pairs and not loose words.
    fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1).map(String::as_str)
    }

    fn mode_flag(engine: &str) -> &'static str {
        match engine {
            "claude" => "--permission-mode",
            "codex" => "--sandbox",
            _ => "--approval-mode",
        }
    }

    /// Every combination a user can select, for every engine.
    fn for_every_combination(mut check: impl FnMut(&str, &AgentRunOptions, &[String])) {
        for engine in ENGINES {
            for permission in [
                PermissionLevel::Suggest,
                PermissionLevel::AutoEdit,
                PermissionLevel::FullAuto,
            ] {
                for sandbox in [
                    SandboxPolicy::Off,
                    SandboxPolicy::ReadOnly,
                    SandboxPolicy::WorkspaceWrite,
                    SandboxPolicy::Container,
                ] {
                    for planning in [false, true] {
                        for resume in [None, Some(SESSION)] {
                            let mut options = options(engine);
                            options.permission = permission.clone();
                            options.sandbox = sandbox.clone();
                            options.planning = planning;
                            let messages = [message("user", "do the task")];
                            let run = build_invocation(&options, &messages, resume).unwrap();
                            check(engine, &options, &run.args);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_setting_ever_skips_the_vendor_permission_checks() {
        for_every_combination(|engine, options, args| {
            for arg in args {
                let arg = arg.to_ascii_lowercase();
                for banned in ["bypass", "yolo", "danger", "full-auto", "skip-permissions"] {
                    assert!(
                        !arg.contains(banned),
                        "{engine} got `{arg}` for {options:?}"
                    );
                }
                assert_ne!(arg, "-y", "{engine} got the short form of --yolo");
            }
            // Leaving the mode out would fall back to the user's CLI config,
            // which may be permissive.
            let mode = value_of(args, mode_flag(engine));
            assert!(mode.is_some(), "{engine} was started without a mode");
        });
    }

    #[test]
    fn no_setting_ever_continues_the_most_recent_conversation() {
        for_every_combination(|engine, _, args| {
            for banned in ["--continue", "-c", "--last", "latest"] {
                assert!(
                    !args.iter().any(|arg| arg == banned),
                    "{engine} got {banned}"
                );
            }
            if let Some(id) = value_of(args, "--resume") {
                assert_eq!(id, SESSION);
            }
        });
    }

    #[test]
    fn planning_and_read_only_sandbox_stay_read_only_at_every_level() {
        for_every_combination(|engine, options, args| {
            if options.planning || options.sandbox == SandboxPolicy::ReadOnly {
                let expected = if engine == "codex" {
                    "read-only"
                } else {
                    "plan"
                };
                assert_eq!(value_of(args, mode_flag(engine)), Some(expected));
            }
        });
    }

    #[test]
    fn permission_levels_map_to_documented_vendor_modes() {
        let cases = [
            ("claude", PermissionLevel::Suggest, "dontAsk"),
            ("claude", PermissionLevel::AutoEdit, "acceptEdits"),
            ("claude", PermissionLevel::FullAuto, "acceptEdits"),
            ("codex", PermissionLevel::Suggest, "read-only"),
            ("codex", PermissionLevel::AutoEdit, "workspace-write"),
            ("codex", PermissionLevel::FullAuto, "workspace-write"),
            ("gemini", PermissionLevel::Suggest, "default"),
            ("gemini", PermissionLevel::AutoEdit, "auto_edit"),
            ("gemini", PermissionLevel::FullAuto, "auto_edit"),
        ];
        for (engine, permission, expected) in cases {
            let mut options = options(engine);
            options.permission = permission;
            options.sandbox = SandboxPolicy::WorkspaceWrite;
            let run = build_invocation(&options, &[message("user", "x")], None).unwrap();
            assert_eq!(value_of(&run.args, mode_flag(engine)), Some(expected));
        }
    }

    #[test]
    fn concurrent_claude_runs_get_different_sessions() {
        let options = options("claude:opus");
        let messages = [message("user", "x")];
        let first = build_invocation(&options, &messages, None).unwrap();
        let second = build_invocation(&options, &messages, None).unwrap();

        assert_ne!(first.session_id, second.session_id);
        // The id we remember is the id the CLI was told to use.
        assert_eq!(
            value_of(&first.args, "--session-id"),
            first.session_id.as_deref()
        );
        assert_eq!(value_of(&first.args, "--model"), Some("opus"));
    }

    #[test]
    fn resuming_sends_only_the_new_message_and_starting_fresh_sends_history() {
        let options = options("claude");
        let messages = [
            message("user", "the codeword is pelican"),
            message("assistant", "noted"),
            message("tool", "raw tool output"),
            message("user", "what is the codeword?"),
        ];

        let resumed = build_invocation(&options, &messages, Some(SESSION)).unwrap();
        assert_eq!(value_of(&resumed.args, "-p"), Some("what is the codeword?"));
        assert_eq!(resumed.session_id.as_deref(), Some(SESSION));

        let fresh = build_invocation(&options, &messages, None).unwrap();
        let prompt = value_of(&fresh.args, "-p").unwrap();
        assert!(prompt.contains("the codeword is pelican"));
        assert!(prompt.ends_with("what is the codeword?"));
        assert!(!prompt.contains("raw tool output"));
    }

    #[test]
    fn handoff_drops_the_oldest_history_first_and_keeps_the_request() {
        let options = options("codex");
        let long = "長".repeat(HANDOFF_MAX_CHARS);
        let messages = [
            message("user", "oldest"),
            message("assistant", &long),
            message("user", "recent question"),
            message("assistant", "recent answer"),
            message("user", "current request"),
        ];
        let prompt = handoff_prompt(&options, &messages);

        assert!(!prompt.contains("oldest"));
        assert!(prompt.contains("earlier messages omitted"));
        assert!(prompt.contains("recent question"));
        assert!(prompt.ends_with("current request"));
        assert!(prompt.chars().count() < HANDOFF_MAX_CHARS + 500);
    }

    #[test]
    fn unknown_engine_is_an_error_instead_of_a_reply() {
        let error = build_invocation(&options("external-cli"), &[], None).unwrap_err();
        assert!(error.to_string().contains("claude, codex or gemini"));
    }

    #[test]
    fn only_a_missing_session_triggers_a_fresh_start() {
        let output = |success, stderr: &str| CliOutput {
            binary: "claude".to_string(),
            stdout: String::new(),
            stderr: stderr.to_string(),
            success,
            status: Some("exit status: 1".to_string()),
        };
        // Wording observed from Claude Code 2.1.357.
        let gone = "No conversation found with session ID: e35ca78b";
        assert!(output(false, gone).session_is_gone());
        assert!(!output(true, gone).session_is_gone());
        assert!(!output(false, "Credit balance is too low").session_is_gone());
    }
}
