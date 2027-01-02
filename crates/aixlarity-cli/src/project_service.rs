//! What the page can ask for before it has a project, GitHub included.
//!
//! - `projects/list`: those opened before. Optional `{current, skip}` omits a
//!   goal already on screen, only in the project it belongs to.
//! - `projects/browse {path}`: the folders in a folder
//! - `projects/open {path}` finds the repository around a folder and remembers it,
//!   `projects/begin {path}` makes one, `projects/forget {path}`
//! - `projects/example`: something to try things in
//! - `projects/repositories`: the user's own on GitHub
//! - `projects/copy {from, into}`, `projects/copy_stop`, `projects/sign_in`: these
//!   take a while. How far they are is in [`News`], which every open page follows.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aixlarity_core::app::AppCommand;
use aixlarity_core::github::{Account, GitHub, Source, SIGN_IN_PAGE};
use aixlarity_core::goals::repo::Project;
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::Goals;
use aixlarity_core::projects::{self, Recent};
use aixlarity_core::trust::TrustRuleKind;
use aixlarity_core::App;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};

use crate::goal_service::GoalService;
use crate::overview;

/// What takes its time, and what nobody should have to wait for.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct News {
    /// Whether the user is signed in to GitHub, as soon as somebody knows.
    github: Option<Account>,
    /// What is copied from GitHub, and how far it is, in git's own words.
    copying: Option<(String, String)>,
    /// What the user has to type on GitHub's page to sign in.
    code: Option<String>,
}

#[derive(Clone)]
pub struct ProjectService {
    goals: GoalService,
    news: Arc<watch::Sender<News>>,
    /// Tells the copy that is being made to stop.
    stop: Arc<Notify>,
}

impl ProjectService {
    pub fn new(goals: GoalService) -> Self {
        Self {
            goals,
            news: Arc::new(watch::channel(News::default()).0),
            stop: Arc::default(),
        }
    }

    pub fn news(&self) -> watch::Receiver<News> {
        if self.news.borrow().github.is_none() {
            tokio::spawn(self.clone().look_for_account());
        }
        self.news.subscribe()
    }

    async fn look_for_account(self) {
        let account = Some(GitHub::default().account().await);
        self.news.send_if_modified(|news| {
            let is_new = news.github != account;
            news.github = account;
            is_new
        });
    }

    pub async fn answer(&self, method: &str, params: &Value) -> io::Result<Value> {
        let folder = || {
            let path = params["path"].as_str().map(PathBuf::from);
            path.ok_or_else(|| io::Error::other("params.path is missing"))
        };
        match method {
            "projects/list" => {
                let selected = params["current"]
                    .as_str()
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .zip(params["skip"].as_str().map(String::from));
                self.list(selected).await
            }
            "projects/browse" => {
                let path = params["path"].as_str().map(PathBuf::from);
                // A folder on another computer can take its time.
                let listing = move || projects::browse(path.as_deref());
                let listing = tokio::task::spawn_blocking(listing).await;
                Ok(json!(listing.map_err(io::Error::other)??))
            }
            "projects/open" => open(&folder()?).await,
            "projects/begin" => {
                projects::begin(&folder()?).await?;
                open(&folder()?).await
            }
            "projects/forget" => {
                recent().remove(&folder()?)?;
                self.list(None).await
            }
            "projects/example" => {
                let (path, is_new) = projects::example().await?;
                if is_new {
                    // It contains nothing but what this program has just written.
                    let app = App::new(path.clone());
                    let (path, kind) = (path.clone(), TrustRuleKind::Trusted);
                    app.handle(AppCommand::TrustSet { path, kind })
                        .await
                        .map_err(|error| io::Error::other(error.to_string()))?;
                }
                open(&path).await
            }
            "projects/repositories" => {
                let list = GitHub::default().repositories().await?;
                Ok(json!({"repositories": list}))
            }
            "projects/copy" => {
                let from = params["from"].as_str().unwrap_or("");
                let into = params["into"].as_str().map(PathBuf::from);
                self.copy(from, into).await
            }
            "projects/copy_stop" => {
                self.stop.notify_waiters();
                Ok(json!({}))
            }
            "projects/sign_in" => self.sign_in().await,
            _ => Err(io::Error::other("method not found")),
        }
    }

    async fn list(&self, selected: Option<(PathBuf, String)>) -> io::Result<Value> {
        let service = self.goals.clone();
        let read = move || {
            let paths = recent().list();
            let mut projects = Vec::with_capacity(paths.len());
            let mut seen_through = None;
            for path in &paths {
                let skip = selected
                    .as_ref()
                    .filter(|(current, _)| current == path)
                    .map(|(_, id)| id.as_str());
                let (stores, current) = overview::stores(path, skip);
                // A second owner window or the CLI may have marked activity
                // read. Consult just the tiny local cursor for the exact ID.
                if let Some(current) = current {
                    seen_through = current.last_seen();
                }
                projects.push(describe(&service, path, stores));
            }
            // A tab may outlive its entry in Recent. Do not probe arbitrary
            // folders with git, or search any other local workspaces.
            let direct =
                selected
                    .filter(|(path, _)| !paths.contains(path))
                    .and_then(|(path, id)| {
                        let (stores, current) = overview::stores(&path, Some(&id));
                        current.map(|store| (path, stores, store))
                    });
            (projects, direct, seen_through)
        };
        let (mut projects, direct, mut seen_through) = tokio::task::spawn_blocking(read)
            .await
            .map_err(io::Error::other)?;
        if let Some((path, stores, current)) = direct {
            // The same project lookup and trust context as goals/view, without
            // adding it back to Recent or disclosing why a stale link failed.
            let app = App::new(path.clone());
            if Goals::open(&app)
                .await
                .is_ok_and(|goals| goals.project.root == path)
            {
                let service = self.goals.clone();
                let read = move || (describe(&service, &path, stores), current.last_seen());
                let (project, position) = tokio::task::spawn_blocking(read)
                    .await
                    .map_err(io::Error::other)?;
                projects.insert(0, project);
                seen_through = position;
            }
        }
        let mut result = json!({
            "projects": projects, "shelf": projects::shelf(), "sign_in_page": SIGN_IN_PAGE,
        });
        if let Some(seq) = seen_through {
            result["seen_through"] = json!(seq);
        }
        Ok(result)
    }

    async fn copy(&self, from: &str, into: Option<PathBuf>) -> io::Result<Value> {
        let source = Source::parse(from).map_err(io::Error::other)?;
        let name = source.name.clone();
        let first = self.news.send_if_modified(|news| {
            let free = news.copying.is_none();
            if free {
                news.copying = Some((name.clone(), String::new()));
            }
            free
        });
        if !first {
            return Err(io::Error::other(
                "Another copy is being made. Wait, or stop it.",
            ));
        }
        let say = |line: &str| {
            let now = Some((name.clone(), line.to_string()));
            self.news.send_modify(|news| news.copying = now);
        };
        let into = into.unwrap_or_else(projects::shelf);
        let copy = GitHub::default()
            .copy(&source, &into, say, self.stop.notified())
            .await;
        self.news.send_modify(|news| news.copying = None);
        open(&copy?).await
    }

    async fn sign_in(&self) -> io::Result<Value> {
        let sign_in = GitHub::default().sign_in().await?;
        let code = Some(sign_in.code.clone());
        self.news.send_modify(|news| news.code = code.clone());
        let result = sign_in.wait().await;
        // Somebody may have asked for another code since.
        self.news.send_if_modified(|news| {
            let ours = news.code == code;
            if ours {
                news.code = None;
            }
            ours
        });
        self.clone().look_for_account().await;
        result.map(|()| json!({}))
    }
}

fn recent() -> Recent {
    Recent::new(App::new(PathBuf::new()).config_home())
}

/// The project that a folder belongs to, if there is one. It is remembered.
pub async fn around(folder: &Path) -> Option<PathBuf> {
    let project = Project::find(folder).await.ok()?;
    remember(&project.root);
    Some(project.root)
}

// Direct links can bypass projects/open. Record a new goal's actual root
// on creation too, never on background polls or guest reads.
pub(crate) fn remember(root: &Path) {
    let _ = recent().add(root);
}

/// The page asks for this before anything else about a project.
async fn open(path: &Path) -> io::Result<Value> {
    if !path.is_dir() {
        let gone = format!("{} is not here any more", path.display());
        return Err(io::Error::other(gone));
    }
    let project = around(path).await;
    let repository = project.is_some();
    let path = project.unwrap_or_else(|| path.to_path_buf());
    let name = projects::name(&path);
    Ok(json!({"path": path, "name": name, "repository": repository}))
}

fn describe(service: &GoalService, project: &Path, stores: Vec<Store>) -> Value {
    let mut activity = Vec::new();
    let mut running = false;
    let mut needs = 0;
    let mut unreadable = 0;
    for store in &stores {
        let Ok(view) = service.overview.get(service, store) else {
            unreadable += 1;
            continue;
        };
        running |= view.running;
        if !view.accepted {
            // The private reminder can be the only open decision. When a
            // hold or acceptance already shows it, count that group once.
            needs += view.needs.len().max(usize::from(view.check_attention()));
        }
        if view.active() {
            activity.push(view);
        }
    }
    json!({
        "path": project,
        "name": projects::name(project),
        "goals": stores.len(),
        "unreadable": unreadable,
        "activity": activity,
        "running": running,
        "needs": needs,
    })
}
