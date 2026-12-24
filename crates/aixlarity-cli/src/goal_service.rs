//! What the page of `aixlarity ui` can ask for.
//!
//! Engines run inside this process. When it ends they stop, and the journal says
//! where to go on. Opening the page starts nothing by itself: agents cost money,
//! so somebody has to ask for them.
//!
//! Requests. The first two are about no project, and all but the first ten name a
//! `goal`:
//!
//! - `goals/executors` (who can do the work), `goals/key {executor, key}`
//! - `goals/list`, `goals/files` (goal files in the project), `goals/trust`
//! - `goals/issues` (open ones on GitHub), `goals/issue {number}`: one as a wish
//! - `goals/plan {text, executor, ...}`, `goals/create {path | json}`,
//!   `goals/demo` and `goals/view` tell what the user should know before starting
//! - `goals/command {command}` for everything in [`Command`]
//! - `goals/agents`: how long it would take with more or fewer agents
//! - `goals/dossier {ticket}`, `goals/ticket_diff {ticket}`
//! - `goals/findings`: what agents found out and tell each other
//! - `goals/specs {tickets}`: their whole text, to change it or to bring it back
//! - `goals/diff` with the tickets behind every file, `goals/accept {partial}`,
//!   `goals/undo`, `goals/publish {partial}`, `goals/remove`

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aixlarity_core::app::AppCommand;
use aixlarity_core::github::{repository_of, GitHub};
use aixlarity_core::goals::commands::Command;
use aixlarity_core::goals::engine::Outcome;
use aixlarity_core::goals::journal::now_ms;
use aixlarity_core::goals::launch::{self, ApiKey, Means};
use aixlarity_core::goals::repo::shorten;
use aixlarity_core::goals::spec::GoalSpec;
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{findings, GoalView};
use aixlarity_core::goals::{forecast, Goals, Start, Wish};
use aixlarity_core::trust::TrustRuleKind;
use aixlarity_core::App;
use serde_json::{json, Value};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tokio::time::{timeout_at, Instant};

use crate::goal::gate_command;

/// Larger patches are for `aixlarity goal diff`, not for a page.
const LONGEST_DIFF: usize = 2_000_000;

/// What can be tried without an AI, a login or a cost.
const DEMO: &str = include_str!("../ui/demo-goal.json");
/// Its titles and what its agents say, by the English words.
const DEMO_ZH: &str = include_str!("../ui/demo-zh.json");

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
    closing: Arc<watch::Sender<bool>>,
    /// What the user typed, by the kind of agent it is for. It ends with this
    /// process.
    keys: Arc<Mutex<HashMap<String, ApiKey>>>,
}

/// Engines in this process, also those that are still getting ready: testing a
/// sandbox takes a minute, and until then the goal's folder shows nothing.
#[derive(Default)]
struct Engines {
    started: u64,
    list: Vec<(u64, Store, JoinHandle<()>)>,
}

impl GoalService {
    pub fn new() -> Self {
        Self {
            messages: broadcast::channel(100).0,
            engines: Arc::default(),
            closing: Arc::new(watch::channel(false).0),
            keys: Arc::default(),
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
            .any(|(_, goal, _)| goal.dir == store.dir)
    }

    pub fn is_busy(&self) -> bool {
        !self.engines.lock().unwrap().list.is_empty()
    }

    /// A line for every goal that is worked on here.
    pub fn progress(&self) -> Vec<String> {
        let engines = self.engines.lock().unwrap();
        let goals: Vec<Store> = engines
            .list
            .iter()
            .map(|(_, goal, _)| goal.clone())
            .collect();
        drop(engines);
        let views = goals.iter().filter_map(|goal| self.look(goal).ok());
        views
            .map(|view| {
                let (counts, needs) = (&view.counts, view.needs.len());
                let mut line = format!(
                    "{}: {} of {} tickets integrated, {} being worked on",
                    view.title, counts.integrated, counts.total, counts.working
                );
                if needs > 0 {
                    line += &format!(", {needs} waiting for you");
                }
                line
            })
            .collect()
    }

    fn key(&self, executor: &str) -> Option<ApiKey> {
        self.keys.lock().unwrap().get(executor).cloned()
    }

    /// `None`: forget the one that is kept.
    fn keep(&self, executor: &str, key: Option<ApiKey>) {
        let mut keys = self.keys.lock().unwrap();
        match key {
            Some(key) => keys.insert(executor.to_string(), key),
            None => keys.remove(executor),
        };
    }

    async fn offers(&self) -> Value {
        json!({"executors": launch::offers(|name| self.key(name)).await})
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
        match method {
            "goals/executors" => return Ok(self.offers().await),
            "goals/key" => {
                let key = params["key"].as_str().map(ApiKey::parse).transpose();
                self.keep(text("executor")?, key.map_err(io::Error::other)?);
                return Ok(self.offers().await);
            }
            _ => {}
        }
        let project = project.ok_or_else(|| io::Error::other("project is missing"))?;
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
                let list: Vec<Value> = goals.stores().into_iter().map(read).collect();
                return Ok(json!({
                    "workspace": goals.project.root,
                    "trusted": goals.is_trusted(),
                    "github": repository().await,
                    "goals": list,
                }));
            }
            "goals/issues" => {
                let from = repository().await.ok_or_else(no_repository)?;
                return Ok(json!({"issues": GitHub::default().issues(&from).await?}));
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
                let store = goals.plan(wish).await?;
                self.start(&goals, &store, params["accept_failed_probe"] == true);
                return self.describe(&goals, &store);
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
                return self.describe(&goals, &store);
            }
            _ => {}
        }

        let store = goals.find(Some(text("goal")?))?;
        Ok(match method {
            "goals/view" => {
                let mut answer = self.describe(&goals, &store)?;
                // Without what an address can contain to sign in with.
                answer["origin"] = json!(goals.project.origin().await.map(|origin| {
                    let end = origin.rsplit_once('@').map_or(&*origin, |(_, end)| end);
                    repository_of(&origin).unwrap_or_else(|| end.to_string())
                }));
                answer
            }
            "goals/dossier" => json!(goals.dossier(&store, text("ticket")?)?),
            "goals/findings" => json!(findings(&goals.board(&store)?)),
            "goals/specs" => {
                let tickets: Vec<String> = serde_json::from_value(params["tickets"].clone())?;
                json!({"specs": goals.specs(&store, &tickets)?})
            }
            "goals/ticket_diff" => {
                let diff = goals.ticket_diff(&store, text("ticket")?, LONGEST_DIFF);
                json!({"diff": diff.await?})
            }
            "goals/agents" => {
                let board = goals.board(&store)?;
                let most = self.view(&goals, &store)?.most_workers;
                json!({"times": forecast::with_more_agents(&board, most, now_ms())})
            }
            "goals/diff" => {
                let patch = goals.patch(&store).await?;
                let text = String::from_utf8_lossy(&patch);
                json!({"diff": shorten(&text, LONGEST_DIFF), "authors": goals.authors(&store)?})
            }
            "goals/command" => {
                let command: Command = serde_json::from_value(params["command"].clone())?;
                let running = goals.tell(&store, &command).await?;
                if !running && goals.board(&store)?.wants_a_process() {
                    let watched = params["accept_failed_probe"] == true;
                    self.start(&goals, &store, watched);
                }
                json!({"goal": self.view(&goals, &store)?})
            }
            "goals/accept" => {
                let files = goals.accept(&store, params["partial"] == true).await?;
                json!({"files": files, "goal": self.view(&goals, &store)?})
            }
            "goals/undo" => {
                let files = goals.undo(&store).await?;
                json!({"files": files, "goal": self.view(&goals, &store)?})
            }
            "goals/publish" => {
                goals.publish(&store, params["partial"] == true).await?;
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
            "destination": launch::destination(&board.spec.executor),
            "untracked": board.untracked,
            "brought": board.spec.bring.unwrap_or_default(),
            "left_out": board.left_out,
        }))
    }

    fn start(&self, goals: &Goals, store: &Store, watched: bool) {
        let (service, goals, store) = (self.clone(), goals.clone(), store.clone());
        let goal = store.clone();
        // Held until the engine is in the list, or it could end before it is.
        let mut engines = self.engines.lock().unwrap();
        engines.started += 1;
        let number = engines.started;
        let task = tokio::spawn(async move {
            let result = service.work(&goals, &store, watched).await;
            let mut engines = service.engines.lock().unwrap();
            engines.list.retain(|(other, ..)| *other != number);
            drop(engines);
            // An error although it runs: of two commands at once, the other one
            // has started it already.
            if let Err(error) = result {
                if !store.is_running() {
                    service.message(&store, &error.to_string(), true);
                }
            }
        });
        engines.list.push((number, goal, task));
    }

    fn message(&self, store: &Store, text: &str, error: bool) {
        let message = json!({"text": text, "error": error});
        // Fails only if no page is open.
        let _ = self.messages.send((store.dir.clone(), message));
    }

    async fn work(&self, goals: &Goals, store: &Store, watched: bool) -> io::Result<Outcome> {
        let executor = goals.board(store)?.spec.executor;
        let start = Start {
            means: Means {
                gate: gate_command(),
                key: self.key(&executor),
            },
            watched,
            say: &|text| self.message(store, text, false),
        };
        let mut closing = self.closing.subscribe();
        let close = async move {
            let _ = closing.wait_for(|closing| *closing).await;
        };
        goals.work(store, start, &mut |_| {}, close).await
    }

    /// Stop all agents. Their goals go on when the user resumes them.
    pub async fn close(&self) {
        let _ = self.closing.send(true);
        let engines = std::mem::take(&mut self.engines.lock().unwrap().list);
        let deadline = Instant::now() + CLOSING;
        for (_, _, mut engine) in engines {
            if timeout_at(deadline, &mut engine).await.is_err() {
                engine.abort();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
