//! `aixlarity app`: the screen of `aixlarity ui` in a window of its own, started from
//! an icon instead of a terminal.
//!
//! On macOS a small native program shows the window, see `packaging/macos/`. It starts
//! this one with `--shell`, and both talk through pipes, one line at a time:
//!
//! - `link` asks for a link that opens one window. The answer is `{"link": "…"}`.
//! - `{"busy": true}` says that agents are at work here, so the window asks before it
//!   ends them.
//! - The local preview also exchanges phone pairing messages here. The
//!   secret is never handled by a web view, a URL or an HTTP method.
//! - The end of the input means that the window's program is gone, however it ended.
//!
//! Elsewhere it is a window of a Chromium browser without tabs and address bar, or a
//! tab in the browser that the user has. Nobody tells us when that is closed. We end
//! when no page has asked for anything for a while and no agent is at work.

use std::ffi::{OsStr, OsString};
use std::io::{self, IsTerminal, Read, Write as _};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::time::sleep;

use crate::door::Entrance;
use crate::share::Settings;
use crate::ui::{link, open_in_browser, Site};

/// Longer than a browser lets a page in the background sleep.
const ALONE: Duration = Duration::from_secs(180);
const LOOK: Duration = Duration::from_millis(500);
/// Some people's shells do a lot before they answer.
const SHELL_LASTS: Duration = Duration::from_secs(10);

/// Browsers that show a page in a window of its own with `--app`.
const BROWSERS: &[&str] = &[
    "google-chrome-stable",
    "google-chrome",
    "chromium",
    "chromium-browser",
    "microsoft-edge-stable",
    "microsoft-edge",
    "brave-browser",
    // Every Windows has this one, and Linux inside of it can start it.
    "/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
];

pub async fn run(shell: bool) -> anyhow::Result<()> {
    let door = match shell {
        // The system keeps one program per icon.
        true => None,
        false => match Entrance::find().await? {
            Entrance::First(door) => Some(door),
            Entrance::Second { code, origin, .. } => {
                show(&link(&origin, &code, None));
                return Ok(());
            }
        },
    };
    let (site, listener) = Site::open(None, None, Some(crate::usage::Usage::default())).await?;
    site.remember(Settings::read());
    tokio::spawn(site.clone().call_the_user());
    tokio::spawn(site.clone().listen(listener));
    match door {
        None => for_shell(&site).await,
        Some(door) => {
            let mut attends = tokio::spawn(site.clone().attend(door));
            tokio::select! {
                () = in_browser(&site) => {}
                _ = &mut attends => {}
            }
            // Whoever comes now has to wait until we are gone.
            attends.abort();
        }
    }
    site.close().await;
    // Returning would wait for the next line on stdin.
    std::process::exit(0)
}

async fn for_shell(site: &Site) {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut busy = false;
    let mut phone = crate::mobile::desktop::Phone::new(site.scheduler());
    let terminated = crate::goal::terminated();
    tokio::pin!(terminated);
    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) if line == "link" => tell(json!({"link": format!("{}&desktop=yes", site.link(None))})),
                Ok(Some(line)) => phone.message(line).await,
                _ => break,
            },
            _ = sleep(LOOK) => {}
            _ = &mut terminated => break,
        }
        if site.is_busy() != busy {
            busy = !busy;
            tell(json!({"busy": busy}));
        }
    }
    phone.close().await;
}

/// Not `println!`, which ends the program when nobody listens any more.
pub(crate) fn tell(news: Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{news}").and_then(|()| out.flush());
}

async fn in_browser(site: &Site) {
    show(&site.link(None));
    let terminated = crate::goal::terminated();
    tokio::pin!(terminated);
    while site.is_busy() || site.alone_for() < ALONE {
        tokio::select! {
            _ = sleep(LOOK) => {}
            _ = tokio::signal::ctrl_c() => return,
            _ = &mut terminated => return,
        }
    }
}

/// For a moment the list of processes shows the link. Commands of agents see only
/// their own processes on Linux and cannot reach this program's port, and the code
/// works once.
fn show(link: &str) {
    let own_window = |browser: &&str| {
        Command::new(browser)
            .arg(format!("--app={link}&desktop=yes"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    };
    if !BROWSERS.iter().any(own_window) {
        open_in_browser(link);
    }
}

/// Away from this terminal: what closes it does not reach the new program.
#[cfg(unix)]
pub fn in_own_session(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    extern "C" {
        fn setsid() -> i32;
    }
    // SAFETY: runs between fork and exec, where only a few functions may be called.
    // `setsid` is one of them.
    unsafe {
        command.pre_exec(|| {
            setsid();
            Ok(())
        });
    }
}

#[cfg(not(unix))]
pub fn in_own_session(_: &mut Command) {}

/// Take over what the user's shell sets up, above all the `PATH` to their tools. A
/// program that was started from an icon has none of it, and agents and checks would
/// not find `cargo` or `node`. VS Code asks the login shell in the same way.
///
/// Only for the very beginning: with several threads, changing the environment is
/// not safe.
pub fn take_environment_of_shell() {
    if io::stdin().is_terminal() {
        return;
    }
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    for (name, value) in environment_of(&shell, SHELL_LASTS).unwrap_or_default() {
        std::env::set_var(name, value);
    }
}

/// Says something about the shell that was asked, not about the user's environment.
const ITS_OWN: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

#[cfg(unix)]
fn environment_of(shell: &OsStr, patience: Duration) -> Option<Vec<(OsString, OsString)>> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    // Startup files may print something, before and after.
    let mark = uuid::Uuid::new_v4().simple().to_string();
    let script = format!("printf %s {mark}; /usr/bin/env -0; printf %s {mark}");
    let is_csh = shell.as_bytes().ends_with(b"/csh") || shell.as_bytes().ends_with(b"/tcsh");
    let mut command = Command::new(shell);
    command
        .args([if is_csh { "-ic" } else { "-ilc" }, &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Otherwise a shell that takes itself for interactive waits for a terminal that
    // belongs to somebody else.
    in_own_session(&mut command);
    let mut child = command.spawn().ok()?;
    let mut output = child.stdout.take()?;
    let (say, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = output.read_to_end(&mut text);
        let _ = say.send(text);
    });
    let text = hear.recv_timeout(patience);
    // What the startup files left running is not ours to keep.
    aixlarity_core::goals::process::signal_group(
        child.id(),
        aixlarity_core::goals::process::Signal::Kill,
    );
    let _ = child.wait();

    let text = text.ok()?;
    let find = |from: usize| {
        let rest = text.get(from..)?;
        let mut places = rest.windows(mark.len());
        places.position(|part| part == mark.as_bytes())
    };
    let begin = find(0)? + mark.len();
    let end = begin + find(begin)?;
    let split = |line: &[u8]| {
        let sign = line.iter().position(|byte| *byte == b'=')?;
        let (name, value) = (&line[..sign], &line[sign + 1..]);
        let is_ours = !name.is_empty() && !ITS_OWN.iter().any(|own| own.as_bytes() == name);
        is_ours.then(|| {
            (
                OsString::from_vec(name.to_vec()),
                OsString::from_vec(value.to_vec()),
            )
        })
    };
    Some(
        text[begin..end]
            .split(|byte| *byte == 0)
            .filter_map(split)
            .collect(),
    )
}

/// Windows gives every program the user's environment.
#[cfg(not(unix))]
fn environment_of(_: &OsStr, _: Duration) -> Option<Vec<(OsString, OsString)>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn asks_the_shell_for_the_environment() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;
        let name = format!("aixlarity-desktop-{}", uuid::Uuid::new_v4());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        // Like a shell with startup files that print, set something, and leave a
        // program running that keeps the output open.
        let shell = |name: &str, last: &str| {
            let path = folder.join(name);
            let script = format!(
                "#!/bin/sh\necho Welcome\nexport TRY_TOOLS='/opt/a b:/opt/c' TRY_LINES='1\n2=3'\n\
                 eval \"$2\"\necho Bye\n{last}\n"
            );
            fs::write(&path, script).unwrap();
            fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
            path.into_os_string()
        };
        let long = Duration::from_secs(60);
        let found = environment_of(&shell("quick", ""), long).unwrap();
        let value = |wanted: &str| {
            let mut all = found.iter().filter(|(name, _)| name == wanted);
            all.next().map(|(_, value)| value.to_str().unwrap())
        };
        assert_eq!(value("TRY_TOOLS"), Some("/opt/a b:/opt/c"));
        assert_eq!(value("TRY_LINES"), Some("1\n2=3"));
        assert_eq!(value("PWD"), None);

        // One that never ends is not waited for, and does not stay.
        let short = Duration::from_millis(300);
        assert_eq!(environment_of(&shell("stuck", "sleep 600"), short), None);
        assert_eq!(environment_of(OsStr::new("/no/such/shell"), long), None);
        fs::remove_dir_all(folder).unwrap();
    }
}
