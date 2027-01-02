//! What has to be true before agents start.
//!
//! All of it is checked up front. A missing login or a sandbox that does not
//! hold should cost the user one message, not a hundred failed tickets.

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use serde::Serialize;

use super::board::Board;
use super::claude::ClaudeExecutor;
use super::executor::{Executor, Obstacle};
use super::fake::FakeExecutor;
use super::probe::{self, Findings, Place};
use super::sandbox::Sandbox;
use super::spec::{Funding, GoalSpec, MAX_WORKERS};
use super::vendors::acp::{AcpExecutor, ANTIGRAVITY, COPILOT, GEMINI};
use super::vendors::chat;
use super::vendors::codex::CodexExecutor;

/// In the order in which people see them.
pub const EXECUTORS: &[&str] = &[
    "claude",
    "codex",
    "gemini",
    "antigravity",
    "copilot",
    "ollama",
    "lmstudio",
    "vllm",
    "llamacpp",
    "openai",
    "grok",
    "deepseek",
    "mistral",
    "groq",
    "openrouter",
    "fake",
];

/// What this program lends to all agents of a goal, of whatever kind.
#[derive(Clone, Debug, Default)]
pub struct Kit {
    /// See [`Means`].
    pub gate: Vec<String>,
    /// By the kind of agent. Nobody gets the key of another one's maker.
    pub keys: HashMap<String, ApiKey>,
}

impl Kit {
    pub fn means_for(&self, executor: &str) -> Means {
        Means {
            funding: None,
            gate: self.gate.clone(),
            key: self.keys.get(executor).cloned(),
        }
    }
}

/// What this program lends to the agents it starts.
#[derive(Clone, Debug, Default)]
pub struct Means {
    /// Enforced on every launch, including later reviews and resumes.
    pub funding: Option<Funding>,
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
    pub crew: Crew,
    pub sandbox: Sandbox,
}

/// Everybody who may work on a goal.
#[derive(Clone)]
pub struct Crew {
    /// The goal's own kind. It also plans.
    pub usual: Arc<dyn Executor>,
    others: Vec<Arc<dyn Executor>>,
}

impl Crew {
    /// `None` if nobody has looked whether that kind can work here.
    pub fn who_is(&self, name: &str, board: &Board) -> Option<&Arc<dyn Executor>> {
        if name == board.spec.executor {
            return Some(&self.usual);
        }
        self.others.iter().find(|other| other.id() == name)
    }

    /// Compose an in-process crew for a harness, e.g. a scripted author and
    /// a reviewer in integration tests. Goals still resolve each ticket by
    /// its configured executor ID. The CLI only launches the built-in roster.
    pub fn with(mut self, other: impl Executor + 'static) -> Self {
        self.others.push(Arc::new(other));
        self
    }

    fn all(&self) -> impl Iterator<Item = &Arc<dyn Executor>> {
        std::iter::once(&self.usual).chain(&self.others)
    }

    pub fn max_workers(&self) -> usize {
        self.all().map(|one| one.max_workers()).sum()
    }

    /// Pretend agents are done before anybody has to wait for them.
    pub fn is_real(&self) -> bool {
        self.all().any(|one| one.id() != "fake")
    }
}

impl From<Arc<dyn Executor>> for Crew {
    fn from(usual: Arc<dyn Executor>) -> Self {
        Self {
            usual,
            others: Vec::new(),
        }
    }
}

impl<E: Executor + 'static> From<Arc<E>> for Crew {
    fn from(usual: Arc<E>) -> Self {
        Self::from(usual as Arc<dyn Executor>)
    }
}

/// Capabilities of the installed adapters, not a guess at a paid plan.
/// Copilot's GitHub token authenticates the Copilot client. Gemini CLI
/// currently uses its isolated API-key setup here.
pub fn supports(name: &str, source: Funding) -> Result<(), String> {
    match (name, source) {
        _ if chat::source(name) == Some(source) => Ok(()),
        ("claude" | "codex", _)
        | ("copilot", Funding::Client)
        | ("gemini" | "antigravity", Funding::Api) => Ok(()),
        ("antigravity", Funding::Client) if cfg!(target_os = "macos") => Ok(()),
        ("copilot", Funding::Api) => Err("Copilot CLI uses client quota here.".into()),
        ("gemini" | "antigravity", Funding::Client) => {
            Err("This tool needs API billing on this computer.".into())
        }
        _ => Err("Choose an available AI tool for this source.".into()),
    }
}

pub fn executor(name: &str, mut means: Means) -> Result<Arc<dyn Executor>, String> {
    if let Some(source) = means.funding {
        supports(name, source)?;
        if source == Funding::Client && name != "copilot" {
            means.key = None;
        }
    }
    match name {
        "claude" => Ok(Arc::new(ClaudeExecutor::new(means))),
        "codex" => Ok(Arc::new(CodexExecutor::new(means.funding))),
        "gemini" => Ok(Arc::new(AcpExecutor::new(
            &GEMINI,
            means.key,
            means.funding,
        ))),
        "antigravity" => Ok(Arc::new(AcpExecutor::new(
            &ANTIGRAVITY,
            means.key,
            means.funding,
        ))),
        "copilot" => Ok(Arc::new(AcpExecutor::new(
            &COPILOT,
            means.key,
            means.funding,
        ))),
        "fake" => Ok(Arc::new(FakeExecutor)),
        _ if chat::source(name).is_some() => Ok(Arc::new(chat::Chat::new(name, means).unwrap())),
        other => Err(format!(
            "'{other}' cannot work on goals; available: {}",
            EXECUTORS.join(", ")
        )),
    }
}

/// Most agents of this kind that may work at once.
pub fn most_workers(name: &str) -> usize {
    // Asked for every picture of the goal, and to make an executor means to look for
    // its program on the disk.
    static KNOWN: LazyLock<Vec<(&str, usize)>> = LazyLock::new(|| {
        let of = |name| executor(name, Means::default()).map(|it| (it.id(), it.max_workers()));
        EXECUTORS.iter().filter_map(|name| of(name).ok()).collect()
    });
    let known = KNOWN.iter().find(|(other, _)| *other == name);
    known.map_or(MAX_WORKERS, |(_, most)| *most)
}

/// Who gets what these agents read; `None` if it stays on this computer.
pub fn destination(name: &str) -> Option<&'static str> {
    executor(name, Means::default()).ok()?.destination()
}

/// The same for everybody who works on a goal.
pub fn destinations(spec: &GoalSpec) -> Vec<&'static str> {
    spec.executors()
        .into_iter()
        .filter_map(destination)
        .collect()
}

/// Somebody who can work on goals, for the user to choose from.
#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub id: &'static str,
    /// Missing setup can be repaired, an incompatible source cannot.
    pub compatible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<super::allocation::Window>,
    pub models: Vec<String>,
    pub local: bool,
    pub text_only: bool,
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

/// What keeps these agents from working, if anything does.
pub async fn obstacle(name: &str, means: Means) -> io::Result<Option<Obstacle>> {
    let executor = executor(name, means).map_err(io::Error::other)?;
    Ok(executor.ready().await.err())
}

/// `key` finds what the user gave for one kind of agent.
pub async fn offers(key: impl Fn(&str) -> Option<ApiKey>) -> Vec<Offer> {
    offers_for(None, key).await
}

pub async fn offers_for(
    funding: Option<Funding>,
    key: impl Fn(&str) -> Option<ApiKey>,
) -> Vec<Offer> {
    // All at once: each takes a moment to say its version.
    let asked: Vec<_> = EXECUTORS
        .iter()
        .filter_map(|name| {
            let funding = funding.filter(|_| *name != "fake");
            let incompatible = funding.and_then(|source| supports(name, source).err());
            let compatible = incompatible.is_none();
            let accepts_key =
                compatible && (funding != Some(Funding::Client) || *name == "copilot");
            let means = Means {
                funding: funding.filter(|_| compatible),
                key: accepts_key.then(|| key(name)).flatten(),
                ..Means::default()
            };
            let has_key = means.key.is_some();
            let executor = executor(name, means).ok()?;
            let asking = executor.clone();
            let ready = tokio::spawn(async move {
                if let Some(why) = incompatible {
                    return Err(why.into());
                }
                let version = asking.ready().await?;
                let window = if funding == Some(Funding::Client) && asking.id() == "codex" {
                    CodexExecutor::new(funding).allowance().await
                } else {
                    None
                };
                Ok((version, window))
            });
            Some((executor, compatible, accepts_key, has_key, ready))
        })
        .collect();
    let mut offers = Vec::new();
    for (executor, compatible, accepts_key, has_key, ready) in asked {
        let ready = ready
            .await
            .unwrap_or_else(|error| Err(error.to_string().into()));
        offers.push(Offer {
            id: executor.id(),
            models: if chat::source(executor.id()) == Some(Funding::Client) {
                ready
                    .as_ref()
                    .map(|(model, _)| vec![model.clone()])
                    .unwrap_or_default()
            } else {
                executor.models().iter().map(|m| (*m).to_string()).collect()
            },
            local: chat::source(executor.id()) == Some(Funding::Client),
            text_only: chat::source(executor.id()).is_some(),
            most_workers: executor.max_workers(),
            destination: executor.destination(),
            compatible,
            key_from: executor.key_from().filter(|_| accepts_key),
            has_key,
            problem: ready.as_ref().err().cloned(),
            window: ready.as_ref().ok().and_then(|(_, window)| *window),
            version: ready.ok().map(|(version, _)| version),
        });
    }
    offers
}

/// `say` tells the user about steps that take a while. `watched` means the user
/// accepts a failed sandbox test and stays to watch.
pub async fn prepare(
    spec: &GoalSpec,
    kit: &Kit,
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
    let mut crew = Vec::new();
    for name in spec.executors() {
        let mut means = kit.means_for(name);
        means.funding = spec.limits.funding;
        crew.push(ready(name, means, config_home, watched, say).await?);
    }
    let usual = crew.remove(0);
    Ok(Launch {
        crew: Crew {
            usual,
            others: crew,
        },
        sandbox,
    })
}

/// One kind of agent, once it is sure that it can work here and that its cage holds.
async fn ready(
    name: &str,
    means: Means,
    config_home: &Path,
    watched: bool,
    say: &(dyn Fn(&str) + Sync),
) -> Result<Arc<dyn Executor>, String> {
    let executor = executor(name, means)?;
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
            return Err(refusal(name, &findings));
        }
    }
    Ok(executor)
}

fn refusal(name: &str, findings: &Findings) -> String {
    let failed: Vec<String> = findings
        .items
        .iter()
        .filter(|item| !item.held)
        .map(|item| format!("- {}: {}", item.what, item.detail))
        .collect();
    format!(
        "The sandbox test failed, so agents do not run unattended:\n{}\nTo repeat it: \
         aixlarity goal probe {name}\nTo go on and watch them yourself: aixlarity goal resume \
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
            funding: None,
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
