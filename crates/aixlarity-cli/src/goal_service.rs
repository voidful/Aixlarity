//! What the page of `aixlarity ui` can ask for.
//!
//! Engines run inside this process. When it ends they stop, and the journal says
//! where to go on. Opening the page starts nothing by itself: agents cost money,
//! so somebody has to ask for them.
//!
//! Requests. Those in the first two lines are about no project, and only those from
//! `goals/command` on name a `goal`:
//!
//! - `goals/executors` (who can do the work), `goals/key {executor, key}`
//! - `goals/help {executor}` installs it or signs in, `goals/helping` says how far that
//!   is, `goals/help_stop` ends it
//! - `goals/list` (summary: only progress, compact: setup plus progress),
//!   `goals/files` (goal files in the project), `goals/trust`
//! - `goals/folders`: the parts of the project, to give agents only some
//! - `goals/issues` (open ones on GitHub), `goals/issue {number}`: one as a wish
//! - `goals/plan {text, executor, ...}`, `goals/create {path | json}`,
//!   `goals/demo` and `goals/view` tell what the user should know before starting
//! - `goals/command {command}` for everything in [`Command`]
//! - `goals/preview_quotas {quotas}` compares two dispatches without starting a goal
//! - `goals/deliveries {note?, patch?, commit?}`: owner-only delivery status or exact change.
//! - `goals/check_instruction {check}`: record a personal check without running agents.
//! - `goals/instruction_issues`: owner-only counts of outstanding checks by instruction.
//! - `goals/recap {through}` and `goals/recap_seen {through}`: ticket changes through
//!   the sequence on screen, and the last sequence acknowledged by the owner
//! - `goals/agents`: how long it would take with more or fewer agents
//! - `goals/dossier {ticket}`, `goals/ticket_diff {ticket}`
//! - `goals/findings`: what agents found out and tell each other
//! - `goals/specs {tickets}`: their whole text and the versions the editor saw
//! - `goals/change_recorded {receipt}`: check a queued change before closing its draft
//! - `goals/explain`: one read-only snapshot of how the team got here
//! - `goals/diff {since?}` with the tickets behind every file, `goals/accept {revision, partial}`,
//!   `goals/undo`, `goals/publish {revision, origin, origin_version, partial}`, `goals/remove`

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aixlarity_core::app::AppCommand;
use aixlarity_core::editors;
use aixlarity_core::github::{repository_of, GitHub};
use aixlarity_core::goals::commands::Command;
use aixlarity_core::goals::disk;
use aixlarity_core::goals::engine::Outcome;
use aixlarity_core::goals::help::{help, Progress};
use aixlarity_core::goals::journal::{now_ms, Mode};
use aixlarity_core::goals::launch::{self, ApiKey, Kit};
use aixlarity_core::goals::repo::{Hub, Preview, Project};
use aixlarity_core::goals::spec::GoalSpec;
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{findings, GoalView};
use aixlarity_core::goals::{forecast, Goals, Start, Wish};
use aixlarity_core::goals::{sandbox::Sandbox, spec::Funding};
use aixlarity_core::local_format;
use aixlarity_core::trust::TrustRuleKind;
use aixlarity_core::App;
use serde_json::{json, Value};
use tokio::sync::{broadcast, watch, Notify, OnceCell};
use tokio::task::JoinHandle;
use tokio::time::{timeout_at, Instant};

use crate::goal::{gate_command, issue_at};

/// Larger patches are for `aixlarity goal diff`, not for a page.
const LONGEST_DIFF: usize = 2_000_000;

/// What can be tried without an AI, a login or a cost.
const DEMO: &str = include_str!("../ui/demo-goal.json");
/// Its titles and what its agents say, by the English words.
const DEMO_ZH: &str = include_str!("../ui/demo-zh.json");

/// Over SSH they would open on the wrong screen.
fn editors_here() -> Vec<editors::Editor> {
    match std::env::var_os("SSH_CONNECTION") {
        Some(_) => Vec::new(),
        None => editors::found(),
    }
}

/// The demo as somebody with this language should see it.
fn demo(language: Option<&str>) -> io::Result<String> {
    if language != Some("zh-Hant") {
        return Ok(DEMO.to_string());
    }
    let words: HashMap<String, String> = serde_json::from_str(DEMO_ZH)?;
    let mut goal: Value = serde_json::from_str(DEMO)?;
    translate(&mut goal, &words);
    Ok(goal.to_string())
}

/// Line by line, because what an agent says is one line of its script.
fn translate(value: &mut Value, words: &HashMap<String, String>) {
    match value {
        Value::String(text) => {
            let lines = text.split('\n');
            let said = lines.map(|line| words.get(line).map_or(line, String::as_str));
            *text = said.collect::<Vec<_>>().join("\n");
        }
        Value::Array(all) => all.iter_mut().for_each(|value| translate(value, words)),
        Value::Object(all) => all.values_mut().for_each(|value| translate(value, words)),
        _ => {}
    }
}

/// For writing down where a hundred agents were stopped. Whatever does not get
/// done, the next start finds out by itself.
const CLOSING: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct GoalService {
    /// What the user should be told: `{text, error}`, and the folder of the goal it
    /// is about. Numbers do not come from here, because every page follows the
    /// journal by itself.
    messages: broadcast::Sender<(PathBuf, Value)>,
    engines: Arc<Mutex<Engines>>,
    pub overview: Arc<crate::overview::Overview>,
    closing: Arc<watch::Sender<bool>>,
    /// What the user typed, by the kind of agent it is for. It ends with this
    /// process.
    keys: Arc<Mutex<SessionKeys>>,
    helping: Arc<Helping>,
    /// A browser retry after a lost response must observe the same store.
    /// Never cache request text or attachments here.
    planning: Arc<Mutex<HashMap<(PathBuf, uuid::Uuid), Submission>>>,
}

// A revision describes an in-memory change, never the credential or its
// owner. Keep it under the same lock so a preflight cannot mix revisions.
#[derive(Clone, Default)]
struct SessionKeys {
    revision: u64,
    by_agent: HashMap<String, ApiKey>,
    // Optional user reminders, never a billing identity. No free text,
    // account lookup, journal field or key fingerprint.
    uses: HashMap<String, &'static str>,
}

impl SessionKeys {
    fn check_revision(&self, params: &Value) -> io::Result<()> {
        let expected = match params.get("key_revision") {
            None => Some(0),
            Some(value) => value.as_u64(),
        };
        if expected != Some(self.revision) {
            return Err(io::Error::other(
                "The API key changed in another window. Refresh the AI tools and check the key source before sending.",
            ));
        }
        Ok(())
    }
}

/// The program of a maker that installs an agent or signs the user in, if one runs.
#[derive(Default)]
struct Helping {
    progress: Mutex<Progress>,
    stop: Notify,
}

/// Engines in this process, also those that are still getting ready: testing a
/// sandbox takes a minute, and until then the goal's folder shows nothing.
#[derive(Default)]
struct Engines {
    started: u64,
    list: Vec<AtWork>,
    /// Goals and their projects, since somebody last asked. A goal can come to a
    /// question and stop within a second.
    begun: HashMap<PathBuf, PathBuf>,
}

struct AtWork {
    number: u64,
    project: PathBuf,
    store: Store,
    task: JoinHandle<()>,
}

struct Submission {
    created: Instant,
    store: Arc<OnceCell<Store>>,
}

impl GoalService {
    fn submission(&self, goals: &Goals, params: &Value) -> io::Result<Arc<OnceCell<Store>>> {
        let Some(request) = params.get("submission") else {
            return Ok(Arc::default());
        };
        let id = request
            .as_str()
            .and_then(|token| uuid::Uuid::try_parse(token).ok())
            .filter(|token| {
                token.get_version_num() == 4 && token.get_variant() == uuid::Variant::RFC4122
            })
            .ok_or_else(|| io::Error::other("Invalid submission ID."))?;
        let mut planning = self.planning.lock().unwrap();
        let key = (goals.project.root.clone(), id);
        if let Some(entry) = planning.get(&key) {
            return Ok(entry.store.clone());
        }
        if planning.len() >= 1024 {
            // Only evict completed, idle entries. In-flight planners can
            // outlive HTTP connections, especially on large projects.
            let oldest = planning
                .iter()
                .filter(|(_, s)| Arc::strong_count(&s.store) == 1)
                .min_by_key(|(_, s)| s.created)
                .map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                planning.remove(&key);
            } else {
                return Err(io::Error::other(
                    "Too many plans are being prepared. Try again later.",
                ));
            }
        }
        let entry = Submission {
            created: Instant::now(),
            store: Arc::default(),
        };
        let slot = entry.store.clone();
        planning.insert(key, entry);
        Ok(slot)
    }

    pub fn new() -> Self {
        Self {
            messages: broadcast::channel(100).0,
            engines: Arc::default(),
            overview: Arc::default(),
            closing: Arc::new(watch::channel(false).0),
            keys: Arc::default(),
            helping: Arc::default(),
            planning: Arc::default(),
        }
    }

    pub fn messages(&self) -> broadcast::Receiver<(PathBuf, Value)> {
        self.messages.subscribe()
    }

    /// Whether this process works on the goal, or is getting ready to.
    pub fn is_at_work(&self, store: &Store) -> bool {
        let engines = self.engines.lock().unwrap();
        // Names can repeat between projects, folders do not.
        engines
            .list
            .iter()
            .any(|other| other.store.dir == store.dir)
    }

    pub fn is_busy(&self) -> bool {
        !self.engines.lock().unwrap().list.is_empty()
    }

    /// Goals that are worked on here, and their projects.
    pub fn at_work(&self) -> Vec<(Store, PathBuf)> {
        let engines = self.engines.lock().unwrap();
        let goals = engines.list.iter();
        goals
            .map(|it| (it.store.clone(), it.project.clone()))
            .collect()
    }

    /// Goals that were worked on since the last time this was asked.
    pub fn begun(&self) -> HashMap<PathBuf, PathBuf> {
        std::mem::take(&mut self.engines.lock().unwrap().begun)
    }

    /// A line for each of them.
    pub fn progress(&self) -> Vec<String> {
        let goals = self.at_work();
        let views = goals.iter().filter_map(|(goal, _)| self.look(goal).ok());
        views
            .map(|view| {
                let (counts, needs) = (&view.counts, view.needs.len());
                let mut line = local_format!(
                    "{}：已整合 {}/{} 項任務，{} 項執行中",
                    "{}: {} of {} tickets integrated, {} being worked on",
                    view.title,
                    counts.integrated,
                    counts.total,
                    counts.working
                );
                if needs > 0 {
                    line += &local_format!("，{needs} 項等你處理", ", {needs} waiting for you");
                }
                line
            })
            .collect()
    }

    fn key(&self, executor: &str) -> Option<ApiKey> {
        self.keys.lock().unwrap().by_agent.get(executor).cloned()
    }

    /// `None`: forget the one that is kept.
    fn keep(&self, executor: &str, key: Option<ApiKey>, params: &Value) -> io::Result<()> {
        let label = match &params["key_use"] {
            Value::Null => None,
            Value::String(value) if value == "work" => Some("work"),
            Value::String(value) if value == "personal" => Some("personal"),
            _ => return Err(io::Error::other("Choose a key label from the list.")),
        };
        let mut keys = self.keys.lock().unwrap();
        if executor != "copilot" {
            // Compare and replace together. Otherwise even Forget can remove
            // a different window's newly selected credential.
            keys.check_revision(params)?;
            if key.is_some() || keys.by_agent.contains_key(executor) {
                keys.revision += 1;
            }
        }
        keys.uses.remove(executor);
        if let Some(key) = key {
            keys.by_agent.insert(executor.to_string(), key);
            if let Some(label) = label.filter(|_| executor != "copilot") {
                keys.uses.insert(executor.to_string(), label);
            }
        } else {
            keys.by_agent.remove(executor);
        }
        Ok(())
    }

    /// A foreground phone link can share shutdown and progress with
    /// desktop windows, never a token pasted into one of those windows.
    pub(crate) fn for_phone(&self) -> Self {
        Self {
            keys: Arc::default(),
            ..self.clone()
        }
    }

    fn with_checked_keys(&self, params: &Value) -> io::Result<Self> {
        let keys = self.keys.lock().unwrap();
        keys.check_revision(params)?;
        // Keep the checked credentials through copy creation and task
        // startup, without holding the key ring lock across an await.
        Ok(Self {
            keys: Arc::new(Mutex::new(keys.clone())),
            ..self.clone()
        })
    }

    /// Nothing happens if the agent can work already.
    async fn help(&self, executor: &str, funding: Option<Funding>) -> io::Result<()> {
        // A page that was loaded again knows nothing of the one before.
        self.helping.stop.notify_waiters();
        let means = launch::Means {
            funding,
            key: self.key(executor),
            ..Default::default()
        };
        let Some(obstacle) = launch::obstacle(executor, means).await? else {
            return Ok(());
        };
        *self.helping.progress.lock().unwrap() = Progress::default();
        help(
            &obstacle,
            &self.helping.progress,
            self.helping.stop.notified(),
        )
        .await
    }

    async fn offers(&self, funding: Option<Funding>) -> Value {
        let hardware = tokio::task::spawn_blocking(|| {
            let processors = std::thread::available_parallelism().ok().map(usize::from);
            (
                processors,
                Sandbox::detect().is_some(),
                aixlarity_core::goals::readiness::inventory(),
            )
        });
        // Worker copies are stored under the local state directory. Report
        // only capacities, never the paths or environment of this computer.
        let keys = self.keys.lock().unwrap().clone();
        let (executors, free, machine) = tokio::join!(
            launch::offers_for(funding, |name| keys.by_agent.get(name).cloned()),
            disk::workspace_free(),
            hardware,
        );
        let (processors, sandbox, inventory) = machine.unwrap_or_default();
        json!({"executors": executors, "funding": funding, "key_revision": keys.revision,
            "key_uses": (funding == Some(Funding::Api)).then_some(keys.uses), "inventory":inventory, "machine": {
            "processors": processors, "free_bytes": free,
            "low_disk": free.is_some_and(|n| n < disk::RESERVE),
            "sandbox": sandbox, "checked_at": now_ms()
        }})
    }

    /// Polling a list does not open Git, query providers or change read positions.
    async fn summaries(&self, project: PathBuf, skip: Option<String>) -> io::Result<Vec<Value>> {
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            crate::overview::stores(&project, skip.as_deref())
                .0
                .iter()
                .map(|store| match service.overview.get(&service, store) {
                    Ok(summary) => json!(summary),
                    Err(_) => json!({"id": store.id(), "error": "Cannot read this goal"}),
                })
                .collect()
        })
        .await
        .map_err(io::Error::other)
    }

    /// `project` is the folder that the page is about.
    pub async fn answer(
        &self,
        project: Option<PathBuf>,
        method: &str,
        params: &Value,
    ) -> io::Result<Value> {
        let text = |name: &str| {
            let missing = || io::Error::other(format!("params.{name} is missing"));
            params[name].as_str().ok_or_else(missing)
        };
        let source = || serde_json::from_value::<Option<Funding>>(params["funding"].clone());
        match method {
            "goals/executors" => return Ok(self.offers(source()?).await),
            "goals/key" => {
                let funding = source()?;
                let id = text("executor")?;
                if funding == Some(Funding::Client) && id != "copilot" {
                    return Err(io::Error::other(
                        "Switch to API billing before entering an API key.",
                    ));
                }
                let means = launch::Means {
                    funding,
                    ..Default::default()
                };
                if launch::executor(id, means)
                    .ok()
                    .and_then(|agent| agent.key_from())
                    .is_none()
                {
                    return Err(io::Error::other("This tool does not accept a key here."));
                }
                let key = match params.get("key") {
                    Some(Value::String(value)) => {
                        Some(ApiKey::parse(value).map_err(io::Error::other)?)
                    }
                    Some(Value::Null) => None,
                    _ => return Err(io::Error::other("Enter a key or choose Forget the key.")),
                };
                self.keep(id, key, params)?;
                return Ok(self.offers(funding).await);
            }
            "goals/help" => {
                self.help(text("executor")?, source()?).await?;
                return Ok(self.offers(source()?).await);
            }
            "goals/helping" => return Ok(json!(*self.helping.progress.lock().unwrap())),
            "goals/help_stop" => {
                self.helping.stop.notify_waiters();
                return Ok(json!({}));
            }
            _ => {}
        }
        let project = project.ok_or_else(|| io::Error::other("project is missing"))?;
        if method == "goals/list" && params["summary"] == true {
            let skip = params["skip"].as_str().map(String::from);
            return Ok(json!({"goals": self.summaries(project, skip).await?}));
        }
        let app = &App::new(project);
        let goals = Goals::open(app).await?;
        let repository = || async { repository_of(&goals.project.origin().await?) };
        let no_repository = || io::Error::other("this project does not come from GitHub");
        match method {
            "goals/list" => {
                let read = |store: Store| match self.view(&goals, &store) {
                    Ok(view) => json!(view),
                    Err(error) => json!({"id": store.id(), "error": error.to_string()}),
                };
                let list = if params["compact"] == true {
                    self.summaries(goals.project.root.clone(), None).await?
                } else {
                    goals.stores().into_iter().map(read).collect()
                };
                let stores = goals.stores();
                let history = tokio::task::spawn_blocking(move || {
                    aixlarity_core::goals::readiness::history(stores, now_ms())
                })
                .await
                .map_err(io::Error::other)?;
                return Ok(json!({
                    "workspace": goals.project.root,
                    "trusted": goals.is_trusted(),
                    "github": repository().await,
                    "goals": list,
                    "prices": history.prices,
                    "recent": history.recent,
                }));
            }
            "goals/issues" => {
                let from = repository().await.ok_or_else(no_repository)?;
                return Ok(json!({"issues": GitHub::default().issues(&from).await?}));
            }
            "goals/issue_at" => {
                let issue = issue_at(text("address")?).await?;
                return Ok(json!({"text": issue.as_wish()}));
            }
            "goals/sizes" => {
                let stores = goals.stores();
                let sizes = move || -> serde_json::Map<String, Value> {
                    let size = |store: &Store| (store.id(), json!(disk::size(&store.dir)));
                    stores.iter().map(size).collect()
                };
                let sizes = tokio::task::spawn_blocking(sizes).await;
                return Ok(json!({"sizes": sizes.map_err(io::Error::other)?}));
            }
            "goals/issue" => {
                let from = repository().await.ok_or_else(no_repository)?;
                let number = params["number"].as_u64().unwrap_or(0);
                let issue = GitHub::default().issue(&from, number).await?;
                return Ok(json!({"text": issue.as_wish()}));
            }
            "goals/files" => {
                let read = |path: String| {
                    let text = std::fs::read_to_string(goals.project.root.join(&path));
                    match text.map(|text| GoalSpec::parse(&text)) {
                        Ok(Ok(spec)) => json!({
                            "path": path, "title": spec.title, "tickets": spec.tickets.len(),
                        }),
                        Ok(Err(error)) => json!({"path": path, "error": error}),
                        Err(error) => json!({"path": path, "error": error.to_string()}),
                    }
                };
                let files = goals.project.files_named("*goal.json").await?;
                let files: Vec<Value> = files.into_iter().map(read).collect();
                return Ok(json!({"files": files}));
            }
            "goals/folders" => {
                let folders = goals.project.folders().await?;
                let folder = |(path, files)| json!({"path": path, "files": files});
                let folders: Vec<Value> = folders.into_iter().map(folder).collect();
                return Ok(json!({"folders": folders}));
            }
            "goals/trust" => {
                let path = goals.project.root.clone();
                let kind = TrustRuleKind::Trusted;
                app.handle(AppCommand::TrustSet { path, kind })
                    .await
                    .map_err(|error| io::Error::other(error.to_string()))?;
                return Ok(json!({"trusted": Goals::open(app).await?.is_trusted()}));
            }
            "goals/plan" => {
                let wish: Wish = serde_json::from_value(params.clone())?;
                let run = params["run"] == true
                    && !aixlarity_core::goals::readiness::asks_for_plan(&wish.text);
                if run {
                    goals.check_trust()?;
                    if wish.funding.is_none() || params["accept_failed_probe"] == true {
                        return Err(io::Error::other(
                            "Check the quota source and sandbox before automatic execution.",
                        ));
                    }
                }
                let slot = self.submission(&goals, params)?;
                let store = slot
                    .get_or_try_init(|| async {
                        let service = if wish.funding == Some(Funding::Api) {
                            self.with_checked_keys(params)?
                        } else {
                            self.clone()
                        };
                        let store = goals.plan(wish).await?;
                        crate::project_service::remember(&goals.project.root);
                        let first = if run {
                            goals.board(&store)?.request.map(|request| request.id)
                        } else {
                            None
                        };
                        service.launch(
                            &goals,
                            &store,
                            params["accept_failed_probe"] == true,
                            first,
                        );
                        Ok::<_, io::Error>(store)
                    })
                    .await?;
                return self.describe(&goals, store);
            }
            "goals/create" | "goals/demo" => {
                let spec = if method == "goals/demo" {
                    demo(params["language"].as_str())?
                } else if let Some(json) = params["json"].as_str() {
                    json.to_string()
                } else {
                    std::fs::read_to_string(goals.project.root.join(text("path")?))?
                };
                let store = goals.create(&spec).await?;
                crate::project_service::remember(&goals.project.root);
                return self.describe(&goals, &store);
            }
            _ => {}
        }

        let goal = text("goal")?;
        let store = goals.find(Some(goal))?;
        let chosen_result = || {
            if store.id() != goal {
                return Err(io::Error::other("Specify the full goal ID."));
            }
            params["revision"]
                .as_str()
                .filter(|r| !r.is_empty())
                .ok_or_else(|| {
                    io::Error::other(
                        "No result version was selected. Reload the page and review the result.",
                    )
                })
        };
        Ok(match method {
            "goals/deliveries" => {
                if store.id() != goal {
                    return Err(io::Error::other(
                        "delivery status requires the full goal id",
                    ));
                }
                let selected = params
                    .get("note")
                    .map(|id| {
                        id.as_u64().filter(|n| *n > 0).ok_or_else(|| {
                            io::Error::other("params.note must be a positive integer")
                        })
                    })
                    .transpose()?;
                let board = goals.board(&store)?;
                let report = store.deliveries(&board, selected);
                if params.get("patch").is_some() {
                    let ticket = text("patch")?;
                    let commit = text("commit")?;
                    let Some(work) = report
                        .work(ticket)
                        .filter(|work| selected.is_some() && work.commit == commit)
                    else {
                        return Ok(json!({"stale": true}));
                    };
                    let limit = 160_000;
                    let (diff, follow_up_diff) =
                        work.patches(&Hub::open(store.hub()), limit).await?;
                    let clipped = diff.len() > limit
                        || follow_up_diff.as_ref().is_some_and(|d| d.len() > limit);
                    json!({"sequence": report.sequence, "selected": report.selected,
                        "ticket": ticket, "work": work, "diff": diff, "truncated": clipped,
                        "follow_up_diff": follow_up_diff,
                        "checks_unavailable": report.checks_unavailable})
                } else {
                    json!(report)
                }
            }
            "goals/instruction_issues" => {
                if store.id() != goal {
                    return Err(io::Error::other("Specify the full goal ID."));
                }
                tokio::task::spawn_blocking(move || -> io::Result<Value> {
                    let board = aixlarity_core::goals::board::Board::replay(&store.read()?)
                        .map_err(io::Error::other)?;
                    let groups = store.instruction_corrections(&board)?;
                    let counts: std::collections::BTreeMap<_, _> =
                        groups.iter().map(|(note, n)| (*note, n.total())).collect();
                    Ok(json!({"issues": counts, "corrections": groups, "sequence": board.sequence}))
                })
                .await??
            }
            "goals/check_instruction" => {
                if store.id() != goal {
                    return Err(io::Error::other("Specify the full goal ID."));
                }
                let check = serde_json::from_value(params["check"].clone())?;
                // Never pass a personal check to the scheduler or start an
                // engine. Other owner windows may be holding the update lock.
                let assessment =
                    tokio::task::spawn_blocking(move || store.check_instruction(&check)).await??;
                json!(assessment)
            }
            "goals/recap" | "goals/recap_seen" => {
                // A stale tab must never acknowledge a different goal by prefix,
                // or advance past events that were actually on its screen.
                if store.id() != goal {
                    return Err(io::Error::other("recaps require the full goal id"));
                }
                let through = params["through"]
                    .as_u64()
                    .filter(|sequence| *sequence > 0)
                    .ok_or_else(|| io::Error::other("params.through must be a positive integer"))?;
                let acknowledge = method == "goals/recap_seen";
                // Scanning a long journal or waiting for another tab's receipt
                // must not occupy the runtime thread running the agents.
                tokio::task::spawn_blocking(move || {
                    if acknowledge {
                        store
                            .mark_seen(through)
                            .map(|after| json!({ "after": after }))
                    } else {
                        store.recap(through).map(|recap| json!(recap))
                    }
                })
                .await?
                .map_err(io::Error::other)?
            }
            "goals/view" => {
                let mut answer = self.describe(&goals, &store)?;
                // Guests cannot request the owner's position (see Visitor::may).
                if params["with_position"] == true && store.id() == goal {
                    answer["seen_through"] = json!(store.last_seen());
                    // Only the owner's page offers to send the result. Do not
                    // disclose private remotes or local paths to guest links.
                    if let Some(origin) = goals.project.origin().await {
                        answer["origin"] = json!(Project::origin_label(&origin));
                        answer["origin_version"] = json!(goals.project.origin_version(&origin));
                    }
                }
                // Only of interest before the start, and it reads the whole project.
                if answer["goal"]["mode"] == "draft" {
                    answer["room"] = json!(goals.room(&store).await);
                }
                answer
            }
            "goals/explain" => {
                if store.id() != goal {
                    return Err(io::Error::other("Specify the full goal ID."));
                }
                let running = self.is_at_work(&store) || store.is_running();
                tokio::task::spawn_blocking(move || -> io::Result<Value> {
                    let report = aixlarity_core::goals::explain::report(
                        &store.read()?,
                        running,
                        now_ms(),
                        None,
                    )?;
                    Ok(json!(report))
                })
                .await??
            }
            "goals/dossier" => {
                let mut dossier = goals.dossier(&store, text("ticket")?)?;
                // Guests may open a ticket. Decision notes are served by the owner's report.
                dossier.spec.decision = None;
                json!(dossier)
            }
            "goals/findings" => json!(findings(&goals.board(&store)?)),
            "goals/specs" => {
                let tickets: Vec<String> = serde_json::from_value(params["tickets"].clone())?;
                let (specs, versions) = goals.versioned_specs(&store, &tickets)?;
                json!({"specs": specs, "versions": versions})
            }
            "goals/change_recorded" => {
                if store.id() != goal {
                    return Err(io::Error::other("Specify the full goal ID."));
                }
                json!({"recorded": store.change_recorded(text("receipt")?)?})
            }
            "goals/ticket_diff" => {
                let (patch, binding) = goals
                    .ticket_preview(&store, text("ticket")?, LONGEST_DIFF)
                    .await?;
                let mut answer = json!(patch);
                answer["binding"] = json!(binding);
                answer
            }
            "goals/preview_quotas" => {
                if store.id() != goal {
                    return Err(io::Error::other(
                        "Use the full goal ID to compare or apply limits.",
                    ));
                }
                // Intentionally separate from goals/command: no inbox entry,
                // start, permission decision or contact with an executor.
                let quotas = serde_json::from_value(params["quotas"].clone())?;
                let preview = aixlarity_core::goals::allocation::compare(
                    goals.board(&store)?,
                    quotas,
                    now_ms(),
                )
                .map_err(io::Error::other)?;
                json!(preview)
            }
            "goals/agents" => {
                let board = goals.board(&store)?;
                let most = self.view(&goals, &store)?.most_workers;
                json!({"times": forecast::with_more_agents(&board, most, now_ms())})
            }
            "goals/diff" => {
                let board = goals.board(&store)?;
                let hub = Hub::open(store.hub());
                // Both patches, file attribution and counts describe one replay.
                // Another integration during this read belongs to the next view.
                let total = board.integration_number(&board.head)?;
                let preview = |patch: Preview, after| {
                    let mut result = json!(patch);
                    result["authors"] = json!(board.authors_after(after));
                    result["integrated"] = json!(total - after);
                    result
                };
                let mut answer = preview(
                    hub.preview(&board.base, &board.head, LONGEST_DIFF).await?,
                    0,
                );
                answer["revision"] = json!(board.head);
                if params.get("since").is_some() {
                    let since = text("since")?;
                    let after = board.integration_number(since)?;
                    let mut recent =
                        preview(hub.preview(since, &board.head, LONGEST_DIFF).await?, after);
                    recent["since"] = json!(since);
                    answer["recent"] = recent;
                }
                answer
            }
            "goals/changed_text" => {
                let board = goals.board(&store)?;
                if text("revision")? != board.head {
                    return Ok(json!({"stale": true}));
                }
                // A later ticket may restore a file to its original content.
                // It then appears only in the comparison, not the whole patch.
                let from = if params.get("since").is_some() {
                    let since = text("since")?;
                    board.integration_number(since)?;
                    since
                } else {
                    &board.base
                };
                let source = Hub::open(store.hub())
                    .changed_text(from, &board.head, text("path")?)
                    .await?;
                json!({"source":source})
            }
            "goals/command" => {
                let command: Command = serde_json::from_value(params["command"].clone())?;
                let follow_up = matches!(command, Command::FollowUp { .. });
                let recovering = matches!(command, Command::ResolveFailures { .. });
                let revising = matches!(command, Command::Revise { .. });
                let selected = matches!(command, Command::Selected { .. });
                if (follow_up
                    || recovering
                    || revising
                    || selected
                    || matches!(command, Command::Answer { .. }))
                    && store.id() != goal
                {
                    return Err(io::Error::other("Specify the full goal ID."));
                }
                if matches!(&command, Command::Edit { edit } if !edit.change.is_empty() || !edit.remove.is_empty())
                {
                    return Err(io::Error::other("Open the tickets again before saving."));
                }
                if matches!(&command, Command::Retry { .. } | Command::Recheck { .. }) {
                    return Err(io::Error::other(
                        "Reload the goal to review the current failures.",
                    ));
                }
                if matches!(command, Command::AdjustQuotas { .. }) && store.id() != goal {
                    return Err(io::Error::other(
                        "Use the full goal ID to compare or apply limits.",
                    ));
                }
                if matches!(command, Command::ConfirmReview { .. }) && store.id() != goal {
                    return Err(io::Error::other(
                        "Use the full goal ID to confirm this review.",
                    ));
                }
                let pictures = match &params["pictures"] {
                    Value::Null => Vec::new(),
                    pictures => serde_json::from_value(pictures.clone())?,
                };
                // Even a budget edit can wake an interrupted goal. Check the
                // stored funding source before writing to its inbox and pin
                // exactly that snapshot through startup, just as for a plan.
                // A stop, dismissal or refusal must always be possible and
                // must never wake an idle process with a different key.
                let stopping = matches!(
                    command,
                    Command::Mode {
                        mode: Mode::Paused | Mode::Stopped | Mode::Draining
                    } | Command::PauseRun { .. }
                        | Command::Dismiss
                        | Command::Answer { allowed: false, .. }
                );
                let mut service = Some(self.clone());
                let (running, receipt) = goals
                    .tell_checked(&store, &command, &pictures, |spec| {
                        if !follow_up && spec.limits.funding == Some(Funding::Api) {
                            service = match self.with_checked_keys(params) {
                                Ok(snapshot) => Some(snapshot),
                                Err(_) if stopping => None,
                                Err(error) => return Err(error),
                            };
                        }
                        Ok(())
                    })
                    .await?;
                // Adding a held ticket must not wake a completed goal or
                // restart unrelated work that was interrupted.
                if !follow_up && !running && goals.board(&store)?.wants_a_process() {
                    let watched = params["accept_failed_probe"] == true;
                    if let Some(service) = service {
                        service.start(&goals, &store, watched);
                    }
                }
                let mut result = json!({"goal": self.view(&goals, &store)?});
                if follow_up || recovering || revising || selected {
                    result["queued"] = json!(running);
                }
                if (revising || selected) && running {
                    result["receipt"] = json!(receipt);
                }
                result
            }
            "goals/accept" => {
                let files = goals
                    .accept_at(&store, params["partial"] == true, Some(chosen_result()?))
                    .await?;
                json!({"files": files, "goal": self.view(&goals, &store)?})
            }
            "goals/undo" => {
                let files = goals.undo(&store).await?;
                json!({"files": files, "goal": self.view(&goals, &store)?})
            }
            "goals/open" => {
                let folder = goals.result_folder(&store).await?;
                let file = params["file"].as_str().map(|file| folder.join(file));
                let is_inside = |file: &PathBuf| {
                    let file = file.canonicalize().ok();
                    file.is_some_and(|it| folder.canonicalize().is_ok_and(|of| it.starts_with(of)))
                };
                // One that was deleted is shown by the folder.
                editors::open(text("editor")?, &folder, file.filter(is_inside).as_deref())?;
                json!({"folder": folder})
            }
            "goals/publish" => {
                let revision = chosen_result()?;
                goals
                    .publish_at(
                        &store,
                        params["partial"] == true,
                        Some(revision),
                        Some((text("origin")?, text("origin_version")?)),
                    )
                    .await?;
                json!({"goal": self.view(&goals, &store)?})
            }
            "goals/remove" => {
                goals.remove(&store).await?;
                json!({"removed": store.id()})
            }
            _ => return Err(io::Error::other("method not found")),
        })
    }

    fn view(&self, goals: &Goals, store: &Store) -> io::Result<GoalView> {
        goals.view_if(store, self.is_at_work(store) || store.is_running())
    }

    /// The same without opening its project.
    pub fn look(&self, store: &Store) -> io::Result<GoalView> {
        Goals::look(store, self.is_at_work(store) || store.is_running())
    }

    /// What the user should know before agents see the project.
    fn describe(&self, goals: &Goals, store: &Store) -> io::Result<Value> {
        let board = goals.board(store)?;
        Ok(json!({
            "goal": self.view(goals, store)?,
            "trusted": goals.is_trusted(),
            "model": board.spec.model,
            "destinations": launch::destinations(&board.spec),
            "untracked": board.untracked,
            "brought": board.spec.bring.as_deref().unwrap_or_default(),
            "left_out": board.left_out,
            "submodules": board.submodules,
            "rules": board.rules,
            "services": board.spec.services.as_ref().map(|it| it.names()).unwrap_or_default(),
            "folders": board.spec.checkout,
            "editors": editors_here(),
            "price": goals.price_of(&board.spec),
        }))
    }

    pub(crate) fn start(&self, goals: &Goals, store: &Store, watched: bool) {
        self.launch(goals, store, watched, None);
    }

    pub(crate) fn launch(&self, goals: &Goals, store: &Store, watched: bool, first: Option<u64>) {
        let (service, goals, store) = (self.clone(), goals.clone(), store.clone());
        let (project, goal) = (goals.project.root.clone(), store.clone());
        // Held until the engine is in the list, or it could end before it is.
        let mut engines = self.engines.lock().unwrap();
        engines.started += 1;
        let number = engines.started;
        let task = tokio::spawn(async move {
            let result = service.work(&goals, &store, watched, first).await;
            let mut engines = service.engines.lock().unwrap();
            engines.list.retain(|other| other.number != number);
            drop(engines);
            // An error although it runs: of two commands at once, the other one
            // has started it already.
            if let Err(error) = result {
                if !store.is_running() {
                    service.message(&store, &error.to_string(), true);
                }
            }
        });
        engines.begun.insert(goal.dir.clone(), project.clone());
        engines.list.push(AtWork {
            number,
            project,
            store: goal,
            task,
        });
    }

    fn message(&self, store: &Store, text: &str, error: bool) {
        let message = json!({"text": text, "error": error});
        // Fails only if no page is open.
        let _ = self.messages.send((store.dir.clone(), message));
    }

    async fn work(
        &self,
        goals: &Goals,
        store: &Store,
        watched: bool,
        first: Option<u64>,
    ) -> io::Result<Outcome> {
        let start = Start {
            kit: Kit {
                gate: gate_command(),
                keys: self.keys.lock().unwrap().by_agent.clone(),
            },
            watched,
            say: &|text| self.message(store, text, false),
        };
        let mut closing = self.closing.subscribe();
        let close = async move {
            let _ = closing.wait_for(|closing| *closing).await;
        };
        goals
            .work_with_plan(store, start, first, &mut |_| {}, close)
            .await
    }

    /// Stop all agents. Their goals go on when the user resumes them.
    pub async fn close(&self) {
        let _ = self.closing.send(true);
        self.helping.stop.notify_waiters();
        let engines = std::mem::take(&mut self.engines.lock().unwrap().list);
        let deadline = Instant::now() + CLOSING;
        for mut engine in engines {
            if timeout_at(deadline, &mut engine.task).await.is_err() {
                engine.task.abort();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_window_cannot_change_the_key_of_another_request() {
        let service = GoalService::new();
        let second = service.clone();
        let test_key = || ApiKey::parse("fake-for-an-offline-test").unwrap();
        assert!(service.with_checked_keys(&json!({})).is_ok());
        second
            .keep("claude", Some(test_key()), &json!({"key_use":"work"}))
            .unwrap();
        assert!(service.with_checked_keys(&json!({})).is_err());
        let check = json!({"key_revision": 1});
        let task = service.with_checked_keys(&check).unwrap();
        assert!(second
            .keep("claude", None, &json!({"key_revision": 0}))
            .is_err());
        assert!(second
            .keep(
                "claude",
                Some(test_key()),
                &json!({"key_revision": 1, "key_use":"other"})
            )
            .is_err());
        assert_eq!(task.keys.lock().unwrap().uses["claude"], "work");
        second.keep("claude", Some(test_key()), &check).unwrap();
        assert!(service.keys.lock().unwrap().uses.is_empty());
        assert!(service.with_checked_keys(&check).is_err());
        second
            .keep("claude", None, &json!({"key_revision": 2}))
            .unwrap();
        assert!(task.key("claude").is_some());
        assert!(service.key("claude").is_none());
        second
            .keep("copilot", Some(test_key()), &json!({}))
            .unwrap();
        assert!(service
            .with_checked_keys(&json!({"key_revision": 3}))
            .is_ok());
        assert!(service.for_phone().key("copilot").is_none());
        assert!(service.key("copilot").is_some());
    }

    #[test]
    fn the_demo_is_the_same_in_another_language() {
        let words: HashMap<String, String> = serde_json::from_str(DEMO_ZH).unwrap();
        let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let (english, chinese) = (
            read(&demo(None).unwrap()),
            read(&demo(Some("zh-Hant")).unwrap()),
        );
        let tickets = |goal: &Value| goal["tickets"].as_array().unwrap().clone();
        for (one, other) in tickets(&english).iter().zip(tickets(&chinese)) {
            assert_eq!(one["checks"], other["checks"]);
            assert_eq!(words[one["title"].as_str().unwrap()], other["title"]);
        }
        for (word, said) in &words {
            assert!(!chinese.to_string().contains(word), "'{word}' is left");
            assert!(chinese.to_string().contains(said), "'{word}' is gone");
        }
    }
}
