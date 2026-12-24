//! Installs an agent or signs the user in, with the command of its own maker.
//!
//! "Type this into a terminal" is where somebody who never opened one gives up. So the
//! page offers a button next to the command. Only commands that are written in this
//! program run here, never one that came from the page. The login belongs to the maker's
//! program: it opens the maker's page in the browser, and nothing of it comes by here.

use std::future::Future;
use std::io;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tokio::time::timeout;

use super::executor::Obstacle;
use super::process::Group;
use crate::lines::Lines;

/// To download a program, or to find the password for a login.
const PATIENCE: Duration = Duration::from_secs(15 * 60);

/// What a click can do about an [`Obstacle`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Help {
    Install,
    SignIn,
}

impl Help {
    /// A login opens a page in the browser of the computer that this runs on. From a
    /// codespace or through SSH nobody would see it.
    pub fn sign_in() -> Option<Self> {
        let away = ["CODESPACES", "SSH_CONNECTION"];
        let is_away = away.iter().any(|name| std::env::var_os(name).is_some());
        (!is_away).then_some(Self::SignIn)
    }
}

/// How far it is, for people.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Progress {
    pub line: String,
    /// Where to sign in, should no page have opened.
    pub address: Option<String>,
}

/// Runs the command of `obstacle`. When `stop` completes it ends, and nothing is wrong.
pub async fn help(
    obstacle: &Obstacle,
    progress: &Mutex<Progress>,
    stop: impl Future<Output = ()>,
) -> io::Result<()> {
    let nothing = || io::Error::other("There is nothing to do.");
    let line = obstacle.command.ok_or_else(nothing)?;
    let mut command = match obstacle.help.ok_or_else(nothing)? {
        // Without `pipefail`, a download that breaks off counts as done.
        Help::Install => {
            let mut bash = crate::programs::command("bash");
            bash.args(["-o", "pipefail", "-c", line]);
            bash
        }
        Help::SignIn => {
            let mut words = line.split(' ');
            let mut program = crate::programs::command(words.next().unwrap_or_default());
            program.args(words);
            program
        }
    };
    // It may ask for something that only a terminal could answer. An open pipe lets it
    // wait for the browser meanwhile.
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut group = Group::spawn(command)?;
    let mut said = Lines::new(group.child.stdout.take().expect("stdout is a pipe"));
    let mut complained = Lines::new(group.child.stderr.take().expect("stderr is a pipe"));
    let hear = |line: String| {
        let line = plain(&line);
        let mut progress = progress.lock().unwrap();
        match line.split(' ').find(|word| word.starts_with("https://")) {
            Some(address) if obstacle.help == Some(Help::SignIn) => {
                progress.address = Some(address.to_string());
            }
            _ => progress.line = line,
        }
    };
    let work = async {
        tokio::join!(
            async {
                while let Some(line) = said.next().await {
                    hear(line);
                }
            },
            async {
                while let Some(line) = complained.next().await {
                    hear(line);
                }
            },
        );
        group.wait().await
    };
    let status = tokio::select! {
        status = timeout(PATIENCE, work) => status,
        () = stop => return Ok(()),
    };
    match status {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(Err(error)) => Err(error),
        Ok(Ok(_)) => {
            let words = [complained.last_words(), said.last_words()];
            let words = words.iter().find(|words| !words.is_empty());
            Err(io::Error::other(words.map_or_else(
                || format!("`{line}` did not work."),
                |words| plain(words),
            )))
        }
        Err(_) => Err(io::Error::other("Nothing happened for a long time.")),
    }
}

/// Without the colors that are meant for a terminal.
fn plain(text: &str) -> String {
    let mut parts = text.split("\u{1b}[");
    let mut plain = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let end = part.find(|c: char| c.is_ascii_alphabetic());
        plain += end.map_or("", |end| &part[end + 1..]);
    }
    plain.trim().to_string()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::future::pending;

    fn obstacle(help: Help, command: &'static str) -> Obstacle {
        Obstacle {
            says: String::new(),
            command: Some(command),
            page: None,
            help: Some(help),
        }
    }

    #[tokio::test]
    async fn installs_and_says_what_went_wrong() {
        let progress = Mutex::<Progress>::default();
        let install = |command| obstacle(Help::Install, command);
        let fine = install("printf '\\033[32mAll there\\033[0m\\n' | cat");
        help(&fine, &progress, pending()).await.unwrap();
        assert_eq!(progress.lock().unwrap().line, "All there");
        // The first command of a pipe is the download.
        let broken = install("sh -c 'echo no network >&2; exit 6' | cat");
        let error = help(&broken, &progress, pending()).await.unwrap_err();
        assert_eq!(error.to_string(), "no network");
        let silent = install("false");
        let error = help(&silent, &progress, pending()).await.unwrap_err();
        assert_eq!(error.to_string(), "`false` did not work.");
    }

    #[tokio::test]
    async fn a_login_waits_for_the_browser_and_can_be_stopped() {
        let dir = std::env::temp_dir().join(format!("aixlarity-help-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let program = dir.join("agent");
        let text = "#!/bin/sh\necho visit:\necho https://example.com/login?a=1\nprintf 'Code > '\nread code || exit 1\nsleep 60\n";
        crate::programs::write_program(&program, text).unwrap();
        let line: &'static str = Box::leak(format!("{} login", program.display()).into());
        let progress = Mutex::<Progress>::default();
        let stop = async {
            while progress.lock().unwrap().address.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let login = obstacle(Help::SignIn, line);
        help(&login, &progress, stop).await.unwrap();
        let address = progress.lock().unwrap().address.clone();
        assert_eq!(address.as_deref(), Some("https://example.com/login?a=1"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
