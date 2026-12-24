//! What has to be true before agents start.
//!
//! All of it is checked up front. A missing login or a sandbox that does not
//! hold should cost the user one message, not a hundred failed tickets.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;

use super::claude::ClaudeExecutor;
use super::executor::{Executor, Obstacle};
use super::fake::FakeExecutor;
use super::probe::{self, Findings, Place};
use super::sandbox::Sandbox;
use super::spec::{GoalSpec, MAX_WORKERS};

pub const EXECUTORS: &[&str] = &["claude", "fake"];

/// What this program lends to the agents it starts.
#[derive(Clone, Debug, Default)]
pub struct Means {
    /// The command that makes this program act as the permission gate.
    pub gate: Vec<String>,
    /// From a user who has not signed in with the agent's own program, or who
    /// wants this work billed to a key.
    pub key: Option<ApiKey>,
}

/// A key that the user typed. It lives in memory only, is handed to the agent's
/// program and to nobody else, and does not show up when something is printed.
#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let fits = |c: char| c.is_ascii_graphic();
        if text.len() < 20 || !text.chars().all(fits) {
            return Err("This does not look like an API key. Copy it again, all of it.".into());
        }
        Ok(Self(text.to_string()))
    }

    pub(super) fn reveal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(…)")
    }
}

/// Ready to be handed to the engine.
#[derive(Clone)]
pub struct Launch {
    pub executor: Arc<dyn Executor>,
    pub sandbox: Sandbox,
    pub version: String,
}

pub fn executor(name: &str, means: Means) -> Result<Arc<dyn Executor>, String> {
    match name {
        "claude" => Ok(Arc::new(ClaudeExecutor::new(means))),
        "fake" => Ok(Arc::new(FakeExecutor)),
        other => Err(format!(
            "'{other}' cannot work on goals; available: {}",
            EXECUTORS.join(", ")
        )),
    }
}

/// Most agents of this kind that may work at once.
pub fn most_workers(name: &str) -> usize {
    executor(name, Means::default()).map_or(MAX_WORKERS, |executor| executor.max_workers())
}

/// Who gets what these agents read; `None` if it stays on this computer.
pub fn destination(name: &str) -> Option<&'static str> {
    executor(name, Means::default()).ok()?.destination()
}

/// Somebody who can work on goals, for the user to choose from.
#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub id: &'static str,
    pub models: &'static [&'static str],
    pub most_workers: usize,
    pub destination: Option<&'static str>,
    /// Whose API key these agents can use, if they can use one.
    pub key_from: Option<&'static str>,
    /// Whether the user gave one.
    pub has_key: bool,
    /// Installed and signed in, or what is missing.
    pub version: Option<String>,
    pub problem: Option<Obstacle>,
}

/// `key` finds what the user gave for one kind of agent.
pub async fn offers(key: impl Fn(&str) -> Option<ApiKey>) -> Vec<Offer> {
    let mut offers = Vec::new();
    for name in EXECUTORS {
        let means = Means {
            key: key(name),
            ..Means::default()
        };
        let has_key = means.key.is_some();
        let Ok(executor) = executor(name, means) else {
            continue;
        };
        let ready = executor.ready().await;
        offers.push(Offer {
            id: executor.id(),
            models: executor.models(),
            most_workers: executor.max_workers(),
            destination: executor.destination(),
            key_from: executor.key_from(),
            has_key,
            problem: ready.as_ref().err().cloned(),
            version: ready.ok(),
        });
    }
    offers
}

/// `say` tells the user about steps that take a while. `watched` means the user
/// accepts a failed sandbox test and stays to watch.
pub async fn prepare(
    spec: &GoalSpec,
    means: Means,
    config_home: &Path,
    watched: bool,
    say: &(dyn Fn(&str) + Sync),
) -> Result<Launch, String> {
    let sandbox = match Sandbox::detect() {
        Some(sandbox) => sandbox,
        None if spec.allow_unsandboxed_checks => {
            say("No sandbox here. Checks run with your full permissions, as the goal file allows.");
            Sandbox::Off
        }
        None => {
            return Err(format!(
                "Checks run code written by agents, and no sandbox works on this computer. {} \
                 To run them anyway, set \"allow_unsandboxed_checks\": true in the goal file.",
                Sandbox::cure()
            ))
        }
    };
    let executor = executor(&spec.executor, means)?;
    let version = executor.ready().await.map_err(|why| why.to_string())?;
    if executor.restrictions().is_some() {
        let place = Place::standard(config_home).map_err(|error| error.to_string())?;
        let findings = match probe::last(executor.as_ref(), &version, &place) {
            Some(findings) => findings,
            None => {
                say(&format!(
                    "Testing whether the sandbox of {} {version} holds. This happens once per \
                     version and takes about a minute.",
                    executor.id()
                ));
                probe::run(executor.as_ref(), &version, &place)
                    .await
                    .map_err(|error| format!("The sandbox test could not run: {error}"))?
            }
        };
        if !findings.passed() && !watched {
            return Err(refusal(&findings));
        }
    }
    Ok(Launch {
        executor,
        sandbox,
        version,
    })
}

fn refusal(findings: &Findings) -> String {
    let failed: Vec<String> = findings
        .items
        .iter()
        .filter(|item| !item.held)
        .map(|item| format!("- {}: {}", item.what, item.detail))
        .collect();
    format!(
        "The sandbox test failed, so agents do not run unattended:\n{}\nTo repeat it: \
         aixlarity goal probe\nTo go on and watch them yourself: aixlarity goal resume \
         --accept-failed-probe",
        failed.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_sends_the_project_away_says_where_to() {
        for name in EXECUTORS {
            assert_eq!(destination(name).is_some(), *name != "fake", "{name}");
        }
    }

    #[test]
    fn a_key_is_never_printed() {
        let key = ApiKey::parse("  sk-ant-0123456789abcdef\n").unwrap();
        assert_eq!(key.reveal(), "sk-ant-0123456789abcdef");
        let means = Means {
            gate: Vec::new(),
            key: Some(key),
        };
        assert!(!format!("{means:?}").contains("sk-ant"));
        for wrong in [
            "",
            "sk-ant",
            "sk-ant-0123456789 abcdef",
            "sk-ant-0123456789…abcdef",
        ] {
            let refusal = ApiKey::parse(wrong).unwrap_err();
            assert!(wrong.is_empty() || !refusal.contains(wrong));
        }
    }
}
