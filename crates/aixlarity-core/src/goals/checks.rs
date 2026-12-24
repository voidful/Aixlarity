//! Acceptance: the system runs the checks itself, on clean files.
//!
//! An agent's word that the tests pass is worth nothing on its own. It may have
//! run different tests, run them before the last edit, or changed them. So the
//! proposal goes into a directory the agent never saw, and the exit code
//! decides.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::journal::CheckResult;
use super::process::Group;
use super::repo::{beside, shorten, Hub};
use super::sandbox::{is_secret_variable, Cage, Sandbox};
use super::spec::Check;
use super::store::Running;

const FAILED_OUTPUT: usize = 4_000;
const PASSED_OUTPUT: usize = 300;

#[derive(Debug)]
pub struct CheckRunner {
    pub hub: Hub,
    pub sandbox: Sandbox,
    /// Holds one directory per slot. Slots are reused, because updating a
    /// directory touches only the files that differ.
    pub root: PathBuf,
    /// Survive from one check to the next, for incremental builds.
    pub cache_dirs: Vec<String>,
    pub hidden: Vec<PathBuf>,
    /// Remembers our processes, so a restart can clear away orphans.
    pub running: Running,
    /// (tree, command) pairs that passed. Same files, same command, same answer.
    pub passed: Mutex<HashSet<(String, String)>>,
}

impl CheckRunner {
    /// Run every check on `tree`. All of them run even if one fails: the agent
    /// can then fix everything in one go, and its turns cost more than ours.
    pub async fn run(
        &self,
        slot: &str,
        tree: &str,
        head: &str,
        checks: &[Check],
        log: &Path,
    ) -> io::Result<Vec<CheckResult>> {
        let mut results = Vec::with_capacity(checks.len());
        for (number, check) in checks.iter().enumerate() {
            let key = (tree.to_string(), check.run.clone());
            if self.passed.lock().unwrap().contains(&key) {
                results.push(CheckResult {
                    name: check.name.clone(),
                    passed: true,
                    known: true,
                    seconds: 0.0,
                    output: String::new(),
                });
                continue;
            }
            // Every check starts from clean files, also after another check.
            let dir = self.prepare(slot, tree, head).await?;
            let log = beside(log, &format!("{number}.txt"));
            let result = self.run_one(&dir, check, &log).await?;
            if result.passed {
                self.passed.lock().unwrap().insert(key);
            }
            results.push(result);
        }
        Ok(results)
    }

    async fn prepare(&self, slot: &str, tree: &str, head: &str) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.root)?;
        // Sandbox rules compare real paths, and `/tmp` is a link on macOS.
        let dir = fs::canonicalize(&self.root)?.join(slot);
        if dir.join(".git").exists() {
            let reused = self.hub.renew_tree(&dir, tree, head, &self.cache_dirs);
            if reused.await.is_ok() {
                return Ok(dir);
            }
            // A test may leave folders nobody can enter. Open them, then start
            // over with a fresh directory.
            #[cfg(unix)]
            let _ = std::process::Command::new("chmod")
                .args(["-R", "u+rwX"])
                .arg(&dir)
                .status();
        }
        self.hub.make_tree(&dir, head).await?;
        self.hub.fill_tree(&dir, tree, head).await?;
        Ok(dir)
    }

    async fn run_one(&self, dir: &Path, check: &Check, log: &Path) -> io::Result<CheckResult> {
        let scratch = beside(dir, "scratch");
        if scratch.exists() {
            fs::remove_dir_all(&scratch)?;
        }
        fs::create_dir_all(&scratch)?;
        if let Some(folder) = log.parent() {
            fs::create_dir_all(folder)?;
        }
        let cage = Cage {
            dir,
            scratch: &scratch,
            hidden: &self.hidden,
            localhost: check.localhost,
        };
        let mut command = self.sandbox.command(&cage, &check.run);
        command
            .env("PATH", crate::programs::enriched_path())
            .envs(self.hub.environment(dir));
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if is_secret_variable(&text) || text.starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        // Straight to a file: no pipe can fill up, and nothing is lost when the
        // command is killed.
        let output = fs::File::create(log)?;
        command
            .envs(["TMPDIR", "TMP", "TEMP", "AIXLARITY_SCRATCH"].map(|name| (name, &scratch)))
            // Test runners wait for keys in "watch" mode without this.
            .env("CI", "true")
            .stdin(Stdio::null())
            .stderr(output.try_clone()?)
            .stdout(output);

        let started = Instant::now();
        let mut group = Group::spawn(command)?;
        let note = self.running.note(group.id());
        let limit = Duration::from_secs(check.timeout_seconds);
        let status = tokio::time::timeout(limit, group.wait()).await;
        drop(group);
        drop(note);

        let (passed, verdict) = match status {
            Ok(status) => {
                let status = status?;
                (status.success(), format!("[{status}]"))
            }
            Err(_) => (false, format!("[stopped after {} s]", limit.as_secs())),
        };
        let limit = if passed { PASSED_OUTPUT } else { FAILED_OUTPUT };
        let mut output = tail(log, limit)?;
        if !passed {
            if !output.is_empty() {
                output.push('\n');
            }
            output.push_str(&verdict);
            if self.sandbox != Sandbox::Off && blames_the_sandbox(&output) {
                output.push_str(
                    "\n[Checks run without network and can only write inside the project. If \
                     the tests open ports on this computer, the goal file must say \
                     \"localhost\": true for this check.]",
                );
            }
        }
        Ok(CheckResult {
            known: false,
            name: check.name.clone(),
            passed,
            seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            output,
        })
    }
}

/// The end of a log. Reads only what it needs: logs can be huge.
fn tail(path: &Path, limit: usize) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let length = file.metadata()?.len();
    let wanted = (limit * 2) as u64;
    file.seek(SeekFrom::Start(length.saturating_sub(wanted)))?;
    let mut bytes = Vec::new();
    file.take(wanted).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim();
    if text.len() <= limit {
        return Ok(text.to_string());
    }
    // `shorten` keeps both ends; here only the end matters.
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    Ok(format!("[...] {}", &text[start..]))
}

fn blames_the_sandbox(output: &str) -> bool {
    [
        "Operation not permitted",
        "Read-only file system",
        "EPERM",
        "EROFS",
        "Could not resolve host",
        "ENOTFOUND",
        "Network is unreachable",
    ]
    .iter()
    .any(|sign| output.contains(sign))
}

/// Failed checks as one text, for the agent and for the user.
pub fn describe_failures(results: &[CheckResult], limit: usize) -> String {
    let failed: Vec<String> = results
        .iter()
        .filter(|result| !result.passed)
        .map(|result| format!("{}:\n{}", result.name, result.output))
        .collect();
    shorten(&failed.join("\n\n"), limit)
}
