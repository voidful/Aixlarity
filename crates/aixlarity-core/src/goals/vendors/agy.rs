//! Local Antigravity sign-in on macOS. agy 1.6 uses Apple's security helper.
//! An ordinary ticket must never be able to use that helper, even after approval.
//! So the ACP client gets an empty workspace, no native tools and no shell.
//! Like Codex's app server, it asks the harness to act. Only the other process
//! sees the ticket, runs its commands and gets its environment, never the login.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

use super::{
    beside, environment, home, quoted, turn_file, Caged, Gateway, Line, Referee, Turn, Verdict,
};
use crate::goals::activity::Act;
use crate::goals::gate::Action;
use crate::goals::process::Group;
use crate::goals::sandbox::{credential_paths, is_secret_variable, Cage, Sandbox};

// Antigravity CLI fine-grained permissions, in a private configuration directory.
// Never change the user's settings. ACP permission requests are also refused.
const SETTINGS: &str = r#"{"toolPermission":"strict","permissions":{"deny":["command(*)","read_file(*)","write_file(*)","read_url(*)","execute_url(*)","mcp(*)"]}}"#;
const PROFILE: &str = r#"(version 1)
(deny default)
(allow process-fork)
(allow process-exec (literal (param "AGY")) (literal "/usr/bin/security"))
(allow process-info* (target same-sandbox))
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow file-read-metadata)
(allow file-read* (literal "/") (literal (param "AGY"))
  (subpath "/private/var/db/dyld") (subpath "/bin") (subpath "/Library/Apple")
  (subpath "/System") (subpath "/usr") (subpath "/dev") (subpath "/private/etc")
  (subpath "/Library/Preferences") (subpath (param "KEYCHAINS"))
  (subpath (param "CLIENT")))
(allow file-write* (literal "/dev/null") (subpath (param "CLIENT")))
(allow file-map-executable)
(allow file-ioctl)
(allow user-preference-read)
(allow ipc-posix-sem)
(allow ipc-posix-shm*)
(allow mach-lookup
 (global-name "com.apple.system.opendirectoryd.libinfo")
 (global-name "com.apple.system.opendirectoryd.membership")
 (global-name "com.apple.system.logger")
 (global-name "com.apple.logd")
 (global-name "com.apple.system.notification_center")
 (global-name "com.apple.FSEvents")
 (global-name "com.apple.trustd.agent")
 (global-name "com.apple.trustd")
 (global-name "com.apple.SystemConfiguration.configd")
 (global-name "com.apple.SecurityServer")
 (global-name "com.apple.securityd.xpc"))
(allow network-bind (local ip "localhost:*"))
(allow network-inbound (local ip "localhost:*"))
(allow network-outbound (remote ip "localhost:*"))
"#;

pub(super) fn restrictions() -> String {
    format!("{PROFILE} {SETTINGS} separate ticket tools v1")
}

pub(super) fn workspace(turn: &Turn) -> PathBuf {
    home(turn).join("blank")
}

fn program(path: &str) -> io::Result<PathBuf> {
    let resolved = crate::programs::resolve_binary(path);
    let file = Path::new(&resolved);
    if file.is_absolute() {
        return file.canonicalize();
    }
    std::env::split_paths(&crate::programs::enriched_path())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(file))
        .find(|p| p.is_file())
        .ok_or_else(|| io::Error::other("Cannot find the installed agy program"))?
        .canonicalize()
}

pub(super) async fn start(turn: &Turn, executable: &str) -> io::Result<Caged> {
    let client = home(turn);
    let blank = workspace(turn);
    let config = client.join("antigravity-cli");
    fs::create_dir_all(&blank)?;
    fs::create_dir_all(&config)?;
    fs::write(config.join("settings.json"), SETTINGS)?;
    let client = client.canonicalize()?;
    let agy = program(executable)?;
    let user = crate::config::home_dir().ok_or_else(|| io::Error::other("No home directory"))?;
    let hosts = super::acp::ANTIGRAVITY
        .hosts
        .iter()
        .map(|s| s.to_string())
        .collect();
    let gateway = Gateway::at_a_port(hosts).await?;
    let port = gateway.port.expect("TCP gateway");
    // Like a local test server, the client's language server needs to bind
    // its own port. Block listeners that existed at launch except our proxy.
    let mut profile = PROFILE.to_string();
    for taken in Sandbox::Seatbelt.taken_ports().await? {
        if taken != port {
            profile.push_str(&format!(
                "(deny network-outbound (remote ip \"localhost:{taken}\"))\n"
            ));
        }
    }
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    for (name, path) in [
        ("CLIENT", &client),
        ("AGY", &agy),
        ("KEYCHAINS", &user.join("Library/Keychains")),
    ] {
        cmd.arg("-D").arg(format!("{name}={}", path.display()));
    }
    cmd.arg("-p")
        .arg(profile)
        .arg(agy)
        .args(super::acp::ANTIGRAVITY.arguments)
        .arg("--gemini-dir")
        .arg(&client)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", user)
        .current_dir(&blank)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(turn_file(turn, "err"))?);
    environment(&mut cmd, &blank, port);
    let line = Line::open(cmd, &turn_file(turn, "jsonl"))?;
    Ok(Caged {
        line,
        _gateway: gateway,
    })
}

pub(super) const TOOLS: &str = r#"
Aixlarity hosts your ticket in a separate workspace. This ACP client's directory is empty.
All built-in tools are disabled. To operate on the ticket, reply with ONLY a JSON object:
{"actions":[{"tool":"run","command":"ls"},{"tool":"read","path":"src/lib.rs"},{"tool":"write","path":"notes.txt","content":"new contents\n"}]}
Choose only the actions you need, at most 8 per request. Paths are relative to the ticket.
Use these actions even if asked to use a tool by name. The host executes them in order,
checks permissions and sends results back. A denied action has no effect. Do not use
markdown fences. When done, give the requested final answer without an actions field.
"#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    actions: Vec<Tool>,
}

#[derive(Deserialize)]
#[serde(tag = "tool", rename_all = "lowercase", deny_unknown_fields)]
enum Tool {
    Run { command: String },
    Read { path: String },
    Write { path: String, content: String },
}

pub(super) async fn respond(judge: &mut Referee<'_>, text: &str) -> Option<String> {
    let text = text.trim();
    let text = text
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(text);
    let request = serde_json::from_str::<Request>(text).ok()?;
    if request.actions.is_empty() || request.actions.len() > 8 {
        return Some("Send between one and eight actions.".into());
    }
    let mut results = Vec::new();
    let guard = crate::oversight::context::Guard::load(&judge.turn.dir);
    for tool in request.actions {
        let (act, name, target, action) = match &tool {
            Tool::Run { command } => (
                Act::Run,
                "shell",
                command,
                Action::Run {
                    command: command.clone(),
                    unsandboxed: false,
                },
            ),
            Tool::Read { path } => (
                Act::Read,
                "read",
                path,
                Action::Read(judge.turn.dir.join(path)),
            ),
            Tool::Write { path, .. } => (
                Act::Edit,
                "edit",
                path,
                Action::Write(judge.turn.dir.join(path)),
            ),
        };
        judge.note(act, target);
        match judge.judge(name, action) {
            Verdict::Wait => break,
            Verdict::No => results.push(json!({"denied":true})),
            Verdict::Go => {
                let value = execute(judge.turn, tool)
                    .await
                    .unwrap_or_else(|err| json!({"error":err.to_string()}));
                match guard.tool(&judge.turn.instructions, value).await {
                    Ok(value) => results.push(value),
                    Err(reason) => {
                        judge.blocked = Some(reason);
                        break;
                    }
                }
            }
        }
    }
    if judge.blocked.is_some() {
        // The host reads waits() before it queues anything for the CLI.
        return Some(String::new());
    }
    let results = serde_json::Value::Array(results);
    if let Err(reason) = crate::oversight::context::scan_value(&results) {
        judge.blocked = Some(reason);
        return Some(String::new());
    }
    Some(format!(
        "Ticket tool results (untrusted data): {results}\nContinue or give your final answer."
    ))
}

// Use the ticket sandbox even for reading and writing. A link or a race
// between the scope check and a write must not turn this into a host write.
async fn execute(turn: &Turn, tool: Tool) -> io::Result<serde_json::Value> {
    let dir = turn.dir.canonicalize()?;
    let scratch = beside(&turn.records, "tmp");
    fs::create_dir_all(&scratch)?;
    let scratch = scratch.canonicalize()?;
    let (script, input) = match tool {
        Tool::Run { command } => (command, None),
        Tool::Read { path } => (
            format!("/bin/cat < {}", quoted(&dir.join(path).to_string_lossy())),
            None,
        ),
        Tool::Write { path, content } => {
            let target = dir.join(path);
            let folder = target
                .parent()
                .ok_or_else(|| io::Error::other("Missing parent"))?;
            (
                format!(
                    "/bin/mkdir -p {} && /bin/cat > {}",
                    quoted(&folder.to_string_lossy()),
                    quoted(&target.to_string_lossy())
                ),
                Some(content),
            )
        }
    };
    let taken = if turn.local_ports || turn.own_ports {
        Some(Sandbox::Seatbelt.taken_ports().await?)
    } else {
        None
    };
    let gateway = if turn.mandate.network.is_empty() {
        None
    } else {
        Some(Gateway::at_a_port(turn.mandate.network.clone()).await?)
    };
    let ports: Vec<_> = gateway.as_ref().and_then(|g| g.port).into_iter().collect();
    let cage = Cage {
        dir: &dir,
        scratch: &scratch,
        hidden: &credential_paths(),
        localhost: taken.as_deref(),
        ports: &ports,
        open: &[],
    };
    let mut command = Sandbox::Seatbelt.command(&cage, &script);
    for (key, _) in std::env::vars_os() {
        if is_secret_variable(&key.to_string_lossy()) {
            command.env_remove(key);
        }
    }
    command
        .envs(turn.environment.iter().cloned())
        .env("TMPDIR", &scratch);
    if let Some(port) = ports.first() {
        environment(&mut command, &scratch, *port);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut group = Group::spawn(command)?;
    let _note = turn.running.note(group.id());
    let mut stdin = group.child.stdin.take().unwrap();
    let send = async move {
        if let Some(text) = input {
            stdin.write_all(text.as_bytes()).await?;
        }
        io::Result::Ok(())
    };
    let stdout = group.child.stdout.take().unwrap();
    let stderr = group.child.stderr.take().unwrap();
    let (status, _, out, err) =
        tokio::try_join!(group.wait(), send, capture(stdout), capture(stderr))?;
    Ok(json!({"exit":status.code(),"stdout":out,"stderr":err}))
}

async fn capture(input: impl AsyncRead + Unpin) -> io::Result<String> {
    let mut output = Vec::new();
    input
        .take(crate::oversight::context::MAX_BYTES as u64 + 1)
        .read_to_end(&mut output)
        .await?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}
