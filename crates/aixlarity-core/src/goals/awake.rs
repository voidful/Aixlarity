//! Keeps the computer awake while agents work.
//!
//! People start a goal and go away, which is the point of it. A computer that nobody
//! touches falls asleep after some minutes, and its agents with it: their connections
//! break, and the morning shows ten minutes of work. Claude Code keeps macOS awake for
//! the same reason.
//!
//! The screen may still go dark, and a laptop that is closed still sleeps. Agents go on
//! after both, see `journal`.

use std::process::{Command, Stdio};

use super::process::Group;

/// The computer sleeps again once this is dropped, and also if we get killed: both
/// helpers watch for the end of our process.
pub(super) struct Awake(#[allow(dead_code)] Option<Group>);

impl Awake {
    /// Best effort. A server has no such helper, and does not fall asleep either.
    pub fn keep() -> Self {
        Self(helper(std::process::id()).and_then(|mut command| {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            Group::spawn(command).ok()
        }))
    }
}

fn helper(us: u32) -> Option<Command> {
    if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/caffeinate");
        command.args(["-i", "-w", &us.to_string()]);
        return Some(command);
    }
    if cfg!(target_os = "linux") {
        let mut command = Command::new("systemd-inhibit");
        command
            .args(["--what=idle", "--who=Aixlarity", "--mode=block"])
            .arg("--why=Agents are at work")
            .args(["tail", "-f", "/dev/null", &format!("--pid={us}")]);
        return Some(command);
    }
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn is_there(id: u32) -> bool {
        let status = Command::new("kill")
            .args(["-0", &id.to_string()])
            .stderr(Stdio::null())
            .status();
        status.unwrap().success()
    }

    #[tokio::test]
    async fn lets_the_computer_sleep_afterwards() {
        let awake = Awake::keep();
        let helper = awake.0.as_ref().expect("macOS has caffeinate").id();
        assert!(is_there(helper));
        drop(awake);
        for _ in 0..100 {
            if !is_there(helper) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("the helper is still there");
    }
}
