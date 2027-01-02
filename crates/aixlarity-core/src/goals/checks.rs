//! Acceptance: the system runs the checks itself, on clean files.
//!
//! An agent's word that the tests pass is worth nothing on its own. It may have
//! run different tests, run them before the last edit, or changed them. So the
//! proposal goes into a directory the agent never saw, and the exit code
//! decides.
//!
//! Checks can be wrong, too, and then every further try costs money for nothing.
//! So a check that fails is also run without the agent's change: one that says the
//! same either way does not see the change at all.

pub mod needs;
pub mod quality;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::journal::{CheckResult, Without};
use super::process::Group;
use super::repo::{beside, shorten, Hub};
use super::sandbox::{is_secret_variable, Cage, Sandbox};
use super::services::{quoted, Services, FILE, LAST_WORDS, PORTS, PROGRAM};
use super::spec::Check;
use super::store::Running;
use needs::{Need, NOT_HERE};

const FAILED_OUTPUT: usize = 4_000;
const PASSED_OUTPUT: usize = 300;
/// A check that takes longer is not run a second time only to compare. Its agent
/// is waiting for the answer.
const WORTH_COMPARING: f64 = 60.0;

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
    /// Started anew for every check.
    pub services: Option<Services>,
    /// Remembers our processes, so a restart can clear away orphans.
    pub running: Running,
    /// (tree, command) pairs that passed. Same files, same command, same answer.
    pub passed: Mutex<HashSet<(String, String)>>,
    /// What failed checks had said without the change, by commit and command.
    /// `None`: they had passed.
    pub without: Mutex<HashMap<(String, String), Option<String>>>,
    /// Programs that are here. A thousand tickets mostly need the same few.
    pub found: Mutex<HashSet<String>>,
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
                    without: None,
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

    /// Say of failed checks how they went on `base`, which lacks the change.
    pub async fn compare(
        &self,
        slot: &str,
        base: &str,
        checks: &[Check],
        results: &mut [CheckResult],
        log: &Path,
    ) -> io::Result<()> {
        for (check, result) in checks.iter().zip(results) {
            let timed_out = result.seconds >= check.timeout_seconds as f64;
            if result.passed || timed_out || result.seconds > WORTH_COMPARING {
                continue;
            }
            let key = (base.to_string(), check.run.clone());
            let known = self.without.lock().unwrap().get(&key).cloned();
            let before = match known {
                Some(before) => before,
                None => {
                    let dir = self.prepare(slot, base, base).await?;
                    let before = self
                        .run_one(&dir, check, &beside(log, "without.txt"))
                        .await?;
                    let before = (!before.passed).then(|| words_of(&before.output));
                    self.without.lock().unwrap().insert(key, before.clone());
                    before
                }
            };
            result.without = match before {
                None => Some(Without::Passed),
                // Many checks fail without a word, and that says nothing.
                Some(before) if says_something(&result.output) => {
                    (before == words_of(&result.output)).then_some(Without::Same)
                }
                Some(_) => None,
            };
        }
        Ok(())
    }

    /// One sentence for each check whose program is not here. `needs`: with the
    /// name of the check.
    pub async fn what_is_missing(&self, dir: &Path, needs: &[(String, Need)]) -> Vec<String> {
        let mut wanted: Vec<Need> = Vec::new();
        for (_, need) in needs {
            if !wanted.contains(need) {
                wanted.push(need.clone());
            }
        }
        // If one cannot even ask, the checks will say what is wrong.
        let missing = self.missing(dir, &wanted).await.unwrap_or_default();
        let lacking = needs.iter().filter(|(_, need)| missing.contains(need));
        lacking
            .map(|(check, need)| format!("The check \"{check}\" needs {need}, which is not here."))
            .collect()
    }

    /// Those of `needs` that this computer does not have, as seen from `dir`.
    async fn missing(&self, dir: &Path, needs: &[Need]) -> io::Result<Vec<Need>> {
        let mut missing = Vec::new();
        for need in needs {
            // Whether a module is there depends on the directory.
            let is_known = self.found.lock().unwrap().contains(&need.program);
            if is_known && need.module.is_none() {
                continue;
            }
            let cage = Cage {
                dir,
                scratch: dir,
                hidden: &self.hidden,
                localhost: None,
                ports: &[],
                open: &[],
            };
            let mut command = self.caged(&cage, &need.question());
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let mut group = Group::spawn(command)?;
            let answer = tokio::time::timeout(Duration::from_secs(20), group.wait()).await;
            // No answer is no proof.
            match answer {
                Ok(Ok(status)) if status.success() => {
                    self.found.lock().unwrap().insert(need.program.clone());
                }
                Ok(Ok(status)) if status.code() == Some(NOT_HERE) => {
                    missing.push(need.clone());
                }
                _ => {}
            }
        }
        Ok(missing)
    }

    /// A command that sees what checks see.
    fn caged(&self, cage: &Cage<'_>, script: &str) -> Command {
        let mut command = self.sandbox.command(cage, script);
        command
            .env("PATH", crate::programs::enriched_path())
            .envs(self.hub.environment(cage.dir));
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if is_secret_variable(&text) || text.starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        command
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
        let ports = self.services.as_ref().map(Services::free_ports);
        let ports = ports.transpose()?.unwrap_or_default();
        let taken = match check.localhost {
            true => Some(self.sandbox.taken_ports().await?),
            false => None,
        };
        let cage = Cage {
            dir,
            scratch: &scratch,
            hidden: &self.hidden,
            localhost: taken.as_deref(),
            ports: &ports,
            open: &[],
        };
        let script = match &self.services {
            None => check.run.clone(),
            Some(_) => {
                let program = self.hub.programs().join(PROGRAM);
                let program = quoted(&program.to_string_lossy());
                format!("exec {program} sh -c {}", quoted(&check.run))
            }
        };
        let mut command = self.caged(&cage, &script);
        if !ports.is_empty() {
            let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
            command.env(PORTS, ports.join(" "));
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
            // Servers complain in their logs about much that does not matter.
            let own = output.split(LAST_WORDS).next().unwrap_or_default();
            if self.sandbox != Sandbox::Off && blames_the_sandbox(own) {
                output.push_str(&format!(
                    "\n[Checks run without network and can only write inside the project. A \
                     server or database that the tests need belongs in {FILE}. If the tests open \
                     ports themselves, only the user can allow it, in the ticket: say that they \
                     have to. Do not make such a test pass by pretending the connection.]"
                ));
            }
        }
        Ok(CheckResult {
            known: false,
            name: check.name.clone(),
            passed,
            seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            output,
            without: None,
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
        .map(|result| {
            let without = match result.without {
                None => "",
                Some(Without::Same) => "\n[It says the same without the change.]",
                Some(Without::Passed) => "\n[Without the change it passes.]",
            };
            format!("{}:\n{}{without}", result.name, result.output)
        })
        .collect();
    shorten(&failed.join("\n\n"), limit)
}

/// Whether nothing that failed takes any notice of the change. Then the change is
/// in the wrong place, or the checks cannot work here.
pub fn see_nothing(results: &[CheckResult]) -> bool {
    let mut failed = results.iter().filter(|result| !result.passed).peekable();
    failed.peek().is_some() && failed.all(|result| result.without == Some(Without::Same))
}

/// Apart from times, counts and process numbers, which are different every time.
fn words_of(output: &str) -> String {
    let mut words = String::with_capacity(output.len());
    for part in output.split(|c: char| c.is_ascii_digit()) {
        if !part.is_empty() {
            words.push_str(part);
            words.push('#');
        }
    }
    words
}

/// The last line is ours, see `run_one`.
fn says_something(output: &str) -> bool {
    output.contains('\n')
}
