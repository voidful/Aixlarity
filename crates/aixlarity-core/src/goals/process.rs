//! Programs that can be stopped together with everything they started.
//!
//! Killing only the program we launched leaves its children behind: test
//! servers, compilers, a shell the agent was using. On Unix each program gets a
//! process group of its own, and stopping means stopping the group.

use std::io;

use tokio::process::{Child, Command};

#[derive(Clone, Copy, Debug)]
pub enum Signal {
    /// Please finish: lets an agent save its session and report its cost.
    Interrupt,
    Kill,
}

/// A running program and its children. Dropping it kills all of them.
#[derive(Debug)]
pub struct Group {
    pub child: Child,
    id: u32,
    over: bool,
}

impl Group {
    pub fn spawn(mut command: std::process::Command) -> io::Result<Self> {
        #[cfg(unix)]
        {
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
            accept_interrupts(&mut command);
        }
        let child = Command::from(command).kill_on_drop(true).spawn()?;
        let id = child.id().unwrap_or(0);
        Ok(Self {
            child,
            id,
            over: false,
        })
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn signal(&self, signal: Signal) {
        signal_group(self.id, signal);
    }

    /// Wait for the program, then clear away whatever it left running.
    pub async fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        let status = self.child.wait().await?;
        self.signal(Signal::Kill);
        self.over = true;
        Ok(status)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if !self.over {
            self.signal(Signal::Kill);
        }
    }
}

/// A program started in the background, with `&` or from an IDE that was, ignores
/// interrupts, and so does everything it starts. Agents would never notice that
/// they are asked to finish.
#[cfg(unix)]
fn accept_interrupts(command: &mut std::process::Command) {
    extern "C" {
        fn signal(number: i32, handler: usize) -> usize;
    }
    const INTERRUPT: i32 = 2;
    const DEFAULT: usize = 0;
    // SAFETY: this runs in the child between fork and exec, where only a few
    // functions may be called. `signal` is one of them, and nothing else is.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(command, || {
            signal(INTERRUPT, DEFAULT);
            Ok(())
        });
    }
}

#[cfg(unix)]
pub fn signal_group(id: u32, signal: Signal) {
    // The standard library can only kill single processes. This is the C
    // function behind `kill(1)`; it is linked into every Unix program anyway.
    extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    let number = match signal {
        Signal::Interrupt => 2,
        Signal::Kill => 9,
    };
    // 0 and 1 would mean "my own group" and "everything I may signal".
    if let Ok(id @ 2..) = i32::try_from(id) {
        // SAFETY: takes two integers, touches no memory of ours. A group that
        // no longer exists is reported as an error, which is fine here.
        unsafe { kill(-id, number) };
    }
}

#[cfg(not(unix))]
pub fn signal_group(_id: u32, _signal: Signal) {}

/// The command line of a running process, to recognize our own orphans.
pub async fn command_line(id: u32) -> Option<String> {
    let output = Command::new("ps")
        .args(["-ww", "-o", "command=", "-p", &id.to_string()])
        .output()
        .await
        .ok()?;
    let line = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!line.is_empty()).then_some(line)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Duration;

    async fn is_running(id: &str) -> bool {
        command_line(id.parse().unwrap())
            .await
            .is_some_and(|line| line.contains("sleep"))
    }

    #[tokio::test]
    async fn stopping_a_program_stops_its_children() {
        let file = std::env::temp_dir().join(format!("aixlarity-pid-{}", uuid::Uuid::new_v4()));
        let script = format!("sleep 300 & echo $! > {}; wait", file.display());
        let mut command = std::process::Command::new("sh");
        command.args(["-c", &script]);
        let group = Group::spawn(command).unwrap();
        let mut child = String::new();
        for _ in 0..200 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            child = std::fs::read_to_string(&file).unwrap_or_default();
            if child.ends_with('\n') {
                break;
            }
        }
        let child = child.trim().to_string();
        assert!(is_running(&child).await);
        drop(group);
        for _ in 0..200 {
            if !is_running(&child).await {
                let _ = std::fs::remove_file(&file);
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the child outlived its parent");
    }
}
