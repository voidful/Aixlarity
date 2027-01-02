//! Many agents on one project: dispatch, checks, and continuous integration.
//!
//! A goal is a list of tickets. Agents work on them in directories of their
//! own; the system, not the agent, decides what is done. [`Goals`] is the way
//! in for the CLI and the collaboration page. Behind it:
//!
//! - `spec` is what the user writes, `journal` what happened, and `board` the
//!   state that follows from both.
//! - `planner` turns the user's words into tickets, `commands` is everything else
//!   the user can say, and `mail` takes their words to agents at work.
//! - `engine` hands out tickets as `scheduler` says, to as many agents as
//!   `throttle` finds sensible, has the results judged by `scope` and `checks`,
//!   optionally asks a second model in `engine/review` to check intent, and
//!   integrates them with `repo`. `brought` gives everybody the packages that the
//!   user has installed.
//! - `executor` is what an agent program has to offer; `claude` and `fake` do.
//! - `help` installs such a program or signs the user in, with its maker's command.
//! - `gate`, `sandbox` and `probe` keep agents within their mandate.
//! - `view` is what people see in numbers. `timeline` is every ticket as the main
//!   screen shows it, `forecast` when the rest could be done, and `picture` where
//!   all of that goes. `follow` keeps a screen up to date. `recap` counts what
//!   changed between the user's last acknowledgment and a specific view.
//!   `explain` links a single replay to the files, assignments and evidence
//!   behind each integration, independently of read receipts.
//! - `accept` puts the result into the project, `publish` sends it to GitHub.
//! - `awake` keeps the computer from falling asleep while agents work.
//! - `measure` compares teams of different sizes with a single agent.

pub mod accept;
pub mod activity;
pub mod allocation;
mod awake;
pub mod board;
mod brought;
pub mod checks;
pub mod claude;
pub mod commands;
pub mod disk;
pub mod engine;
pub mod executor;
pub mod explain;
pub mod fake;
pub mod follow;
pub mod forecast;
pub mod gate;
pub mod help;
pub mod journal;
pub mod launch;
mod mail;
pub mod measure;
pub mod models;
pub mod picture;
pub mod pictures;
mod planner;
pub mod price;
pub mod probe;
pub mod process;
mod prompts;
mod publish;
pub mod readiness;
pub mod recap;
pub mod remarks;
pub mod repo;
pub mod sandbox;
pub mod scheduler;
pub mod scope;
pub mod services;
pub mod spec;
pub mod store;
pub mod throttle;
pub mod timeline;
mod vendors;
pub mod view;

use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};

use crate::github::GitHub;
use crate::session::history::HistoryStore;
use crate::trust::TrustState;
use crate::workspace::Workspace;
use crate::App;

use activity::Activity;
use awake::Awake;
use board::{Board, Phase, Request};
use commands::Command;
use disk::Room;
use engine::{Engine, Outcome};
use journal::{now_ms, Published};
use launch::{Kit, Launch, Means};
use pictures::Picture;
use price::Price;
use repo::{failed, Hub, Project};
use sandbox::Sandbox;
use spec::{GoalSpec, TicketSpec};
use store::Store;
use timeline::Entry;
use view::{GoalView, TicketView};

/// Why nothing starts there, and how the user can change that.
pub fn not_trusted(trust: &TrustState, folder: &Path) -> io::Error {
    failed(format!(
        "This project is not trusted (status: {}). Agents would load its settings and the \
         checks run its code. If you trust it: aixlarity trust set trusted {}",
        trust.status_label(),
        crate::programs::quoted(&folder.to_string_lossy())
    ))
}

fn unknown(ticket: &str) -> io::Error {
    failed(format!("there is no ticket '{ticket}'"))
}

/// Outside the project, where agents cannot reach it.
fn local_data_dir(root: &Path) -> PathBuf {
    let workspace = Workspace {
        root: root.to_path_buf(),
        current_dir: root.to_path_buf(),
        detected_by: ".git".to_string(),
    };
    workspace.local_data_dir()
}

/// The goals of one project.
#[derive(Clone)]
pub struct Goals {
    pub project: Project,
    trust: TrustState,
    state: PathBuf,
    config_home: PathBuf,
}

/// What the user wants, in their own words, and what it may take.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Wish {
    #[serde(default)]
    pub funding: Option<spec::Funding>,
    #[serde(default)]
    pub quotas: spec::Quotas,
    pub text: String,
    pub executor: String,
    #[serde(default)]
    pub team: Vec<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub planning_model: Option<String>,
    #[serde(default)]
    pub reviewer: Option<spec::Reviewer>,
    #[serde(default)]
    pub supervise: bool,
    #[serde(default)]
    pub workers: Option<usize>,
    /// Required for agents that cost money. There is no default on purpose.
    #[serde(default)]
    pub budget_usd: Option<f64>,
    /// Agents get only these folders of a large project, and the files at the top.
    /// Empty: all of it.
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub pictures: Vec<Picture>,
}

/// How to start agents.
pub struct Start<'a> {
    pub kit: Kit,
    /// Go on although the sandbox test failed, because the user watches.
    pub watched: bool,
    /// Tells the user about steps that take a while.
    pub say: &'a (dyn Fn(&str) + Sync),
}

/// One ticket, with everything that was said and done.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Dossier {
    pub ticket: TicketView,
    /// What the agent was told, and how the result is judged.
    pub spec: TicketSpec,
    /// How that would read if the user says yes to a suggestion.
    pub suggested: Option<TicketSpec>,
    pub story: Vec<Entry>,
    /// Per attempt.
    pub activities: Vec<Vec<Activity>>,
}

impl Goals {
    pub async fn open(app: &App) -> io::Result<Self> {
        let project = Project::find(app.current_dir()).await?;
        let trust = app
            .trust_state(&project.root)
            .map_err(|error| failed(error.to_string()))?;
        Ok(Self {
            state: local_data_dir(&project.root),
            config_home: app.config_home().to_path_buf(),
            project,
            trust,
        })
    }

    /// Whether agents may load the project's settings and checks run its code.
    pub fn is_trusted(&self) -> bool {
        !self.trust.restricts_project_config()
    }

    /// Take a snapshot of the project and store the goal. Nothing starts, and
    /// nothing is sent anywhere, before the user has seen what it contains.
    pub async fn create(&self, json: &str) -> io::Result<Store> {
        let spec = GoalSpec::parse(json).map_err(failed)?;
        engine::create(&self.state, &self.project, spec).await
    }

    /// The same for words instead of tickets. An agent writes the tickets as soon
    /// as somebody works on the goal; it stays a draft until the user starts it.
    pub async fn plan(&self, wish: Wish) -> io::Result<Store> {
        let text = commands::checked(&wish.text).map_err(failed)?;
        let mut spec: GoalSpec = serde_json::from_value(serde_json::json!({
            "title": repo::headline(&text),
            "executor": wish.executor,
            "team": wish.team,
            "model": wish.model,
            "planning_model": wish.planning_model,
            "reviewer": wish.reviewer,
            "supervise": wish.supervise,
            // The pretend planner's checks only look whether a file is there.
            "allow_unsandboxed_checks": wish.executor == "fake",
            "checkout": self.folders(&wish.folders)?,
            "tickets": [],
        }))?;
        let limits = &mut spec.limits;
        limits.funding = wish.funding;
        limits.quotas = wish.quotas;
        if limits
            .quotas
            .get(&spec.executor)
            .is_some_and(|q| q.usd == 0.0)
        {
            return Err(failed("The planner needs a positive budget."));
        }
        limits.workers = wish.workers.unwrap_or(limits.workers);
        limits.budget_usd = wish.budget_usd;
        if let Some(budget) = wish.budget_usd {
            limits.ticket_budget_usd = limits.ticket_budget_usd.min(budget);
        }
        if !wish.pictures.is_empty()
            && spec
                .executors()
                .iter()
                .any(|name| vendors::chat::source(name).is_some())
        {
            return Err(failed(
                "This tool accepts text only. Remove the pictures or choose a different tool.",
            ));
        }
        launch::executor(&spec.executor, Means::default()).map_err(failed)?;
        spec.validate_frame().map_err(failed)?;
        let store = engine::create(&self.state, &self.project, spec).await?;
        let text = match pictures::attach(&store.pictures(), &text, &wish.pictures) {
            Ok(text) => text,
            Err(error) => {
                self.remove(&store).await?;
                return Err(error);
            }
        };
        let about = Vec::new();
        self.tell(&store, &Command::Request { text, about }).await?;
        Ok(store)
    }

    /// As the goal keeps them. A name with a slip in it would leave agents with an
    /// almost empty directory, and them wondering where the project is.
    fn folders(&self, names: &[String]) -> io::Result<Vec<String>> {
        let clean = |name: &String| {
            let name = name.trim().trim_start_matches("./").trim_matches('/');
            let is_inside = name.split('/').all(|part| !matches!(part, "" | "." | ".."));
            match is_inside && self.project.root.join(name).is_dir() {
                true => Ok(name.to_string()),
                false => Err(failed(format!("'{name}' is not a folder of this project"))),
            }
        };
        names.iter().map(clean).collect()
    }

    /// Whether a check works here, before an agent is paid to make it pass.
    /// `ports`: it starts a server.
    pub async fn try_check(&self, run: &str, ports: bool) -> io::Result<journal::CheckResult> {
        self.check_trust()?;
        let sandbox = Sandbox::detect().ok_or_else(|| failed(Sandbox::cure()))?;
        let check: spec::Check = serde_json::from_value(
            serde_json::json!({"name": "try", "run": run, "localhost": ports}),
        )?;
        engine::try_check(&self.state, &self.project, sandbox, &check).await
    }

    /// Newest first.
    pub fn stores(&self) -> Vec<Store> {
        Store::list(&self.state)
    }

    /// The same for a project that is not open: without asking git, so that it is
    /// quick enough for a list of projects.
    pub fn stores_of(root: &Path) -> Vec<Store> {
        Store::list(&local_data_dir(root))
    }

    /// One of them, as far as one can tell from outside.
    pub fn look(store: &Store, running: bool) -> io::Result<GoalView> {
        let board = Board::replay(&store.read()?).map_err(failed)?;
        Ok(view::goal(&board, running, now_ms()))
    }

    /// By name or the beginning of it; without one, the newest.
    pub fn find(&self, name: Option<&str>) -> io::Result<Store> {
        let mut stores = self.stores();
        let Some(name) = name else {
            return match stores.is_empty() {
                true => Err(failed("this project has no goals yet")),
                false => Ok(stores.swap_remove(0)),
            };
        };
        if let Some(exact) = stores.iter().find(|store| store.id() == name) {
            return Ok(exact.clone());
        }
        stores.retain(|store| store.id().starts_with(name));
        match stores.len() {
            0 => Err(failed(format!("there is no goal '{name}'"))),
            1 => Ok(stores.swap_remove(0)),
            _ => Err(failed(format!("several goals begin with '{name}'"))),
        }
    }

    /// What tickets have cost in this project so far, for one agent.
    pub fn price(&self, executor: &str) -> Option<Price> {
        // A goal that cannot be read any more has nothing to say here.
        let boards = self.stores().into_iter().map(|store| self.board(&store));
        let boards: Vec<Board> = boards.filter_map(Result::ok).collect();
        price::price(executor, &boards)
    }

    /// The same for the tickets of a goal. Nobody knows it for several makers at once.
    pub fn price_of(&self, spec: &GoalSpec) -> Option<Price> {
        match spec.executors()[..] {
            [only] => self.price(only),
            _ => None,
        }
    }

    /// How much the copies for the agents will take, and what the disk has.
    pub async fn room(&self, store: &Store) -> Option<Room> {
        let board = self.board(store).ok()?;
        let hub = Hub::open(store.hub());
        Room::look(&hub, &board.base, &board.spec.checkout, &store.dir).await
    }

    pub fn board(&self, store: &Store) -> io::Result<Board> {
        Board::replay(&store.read()?).map_err(failed)
    }

    pub fn view(&self, store: &Store) -> io::Result<GoalView> {
        self.view_if(store, store.is_running())
    }

    /// For a process that knows better: an engine that is still getting ready
    /// has not locked the goal yet.
    pub fn view_if(&self, store: &Store, running: bool) -> io::Result<GoalView> {
        Self::look(store, running)
    }

    pub fn ticket(&self, store: &Store, ticket: &str) -> io::Result<TicketView> {
        let board = self.board(store)?;
        let mut value = view::ticket(&board, store, ticket).ok_or_else(|| unknown(ticket))?;
        if let Some(index) = board.position(ticket) {
            value.dispatch = view::dispatch(&board, index, journal::now_ms());
        }
        Ok(value)
    }

    /// The whole text of tickets, also of those that were removed: they can come
    /// back.
    pub fn specs(&self, store: &Store, tickets: &[String]) -> io::Result<Vec<TicketSpec>> {
        self.versioned_specs(store, tickets).map(|(specs, _)| specs)
    }

    /// The text and its version must be from one replay. Reading twice can
    /// associate yesterday's assignment with today's permission to replace it.
    pub fn versioned_specs(
        &self,
        store: &Store,
        tickets: &[String],
    ) -> io::Result<(Vec<TicketSpec>, Vec<commands::TicketVersion>)> {
        let board = self.board(store)?;
        let spec = |name: &String| {
            let index = board.position(name).ok_or_else(|| unknown(name))?;
            Ok((board.ticket_spec(index).clone(), board.version(index)))
        };
        tickets
            .iter()
            .map(spec)
            .collect::<io::Result<Vec<_>>>()
            .map(|pairs| pairs.into_iter().unzip())
    }

    pub fn dossier(&self, store: &Store, ticket: &str) -> io::Result<Dossier> {
        let records = store.read()?;
        let mut board = Board::replay(&records).map_err(failed)?;
        let request = board.request.as_ref();
        let suggestion = request.and_then(Request::suggestion).cloned();
        let suggestion = suggestion.unwrap_or_default();
        if board.position(ticket).is_none() {
            // A ticket that is only suggested looks as it would on the list.
            board = board.with(&suggestion).map_err(failed)?;
        }
        let named = |new: &&TicketSpec| new.id == ticket;
        let suggested = suggestion.change.iter().find(named).cloned();
        let view = view::ticket(&board, store, ticket).ok_or_else(|| unknown(ticket))?;
        let index = board.position(ticket).unwrap_or_default();
        Ok(Dossier {
            spec: board.ticket_spec(index).clone(),
            suggested,
            story: timeline::story(&records, ticket),
            activities: (1..=view.attempt)
                .map(|attempt| activity::all(&store.records(ticket, attempt)))
                .collect(),
            ticket: view,
        })
    }

    /// What one ticket changed, or has changed so far, cut at `limit` bytes.
    pub async fn ticket_diff(
        &self,
        store: &Store,
        ticket: &str,
        limit: usize,
    ) -> io::Result<String> {
        self.ticket_patch(store, ticket, limit)
            .await
            .map(|(diff, _)| diff)
    }

    /// A dossier and its patch can arrive in either order. A viewer must
    /// know whether the patch is for the same decision as its button.
    pub async fn ticket_patch(
        &self,
        store: &Store,
        ticket: &str,
        limit: usize,
    ) -> io::Result<(String, Option<(u64, String)>)> {
        let (preview, binding) = self.ticket_preview(store, ticket, limit).await?;
        let mut diff = preview.diff;
        if preview.truncated {
            diff.push_str("\n[... partial preview ...]\n");
        }
        Ok((diff, binding))
    }

    /// The page needs the exact paths and counts even if some hunks do not fit.
    pub async fn ticket_preview(
        &self,
        store: &Store,
        ticket: &str,
        limit: usize,
    ) -> io::Result<(repo::Preview, Option<(u64, String)>)> {
        let board = self.board(store)?;
        let index = board.position(ticket).ok_or_else(|| unknown(ticket))?;
        let hub = Hub::open(store.hub());
        let state = &board.tickets[index];
        if let Some(pending) = &state.pending_review {
            // Compare exactly what the user can confirm, even if an author
            // (or a local editor) changed the scratch directory afterwards.
            let base = pending.onto.as_ref().unwrap_or(&state.base);
            return Ok((
                hub.preview(base, &pending.commit, limit).await?,
                Some((pending.review, pending.commit.clone())),
            ));
        }
        let diff = match &state.phase {
            Phase::Integrated { commit } => hub.preview(&format!("{commit}^"), commit, limit).await,
            Phase::Verified { commit, onto } | Phase::Review { commit, onto, .. } => {
                let base = onto.as_ref().unwrap_or(&state.base);
                hub.preview(base, commit, limit).await
            }
            _ => {
                let dir = store.tree(ticket, state.attempt);
                if state.attempt == 0 || !repo::is_set_up(&dir) {
                    return Ok((repo::Preview::default(), None));
                }
                match hub.peek(&dir, &state.base, board.scope(index)).await {
                    Ok(changes) => hub.preview(&state.base, &changes.tree, limit).await,
                    // It was cleared away while we looked: the ticket starts over.
                    Err(_) if !repo::is_set_up(&dir) => Ok(repo::Preview::default()),
                    Err(error) => Err(error),
                }
            }
        }?;
        Ok((diff, None))
    }

    /// Everything integrated so far, as a patch.
    pub async fn patch(&self, store: &Store) -> io::Result<Vec<u8>> {
        let board = self.board(store)?;
        let hub = Hub::open(store.hub());
        hub.patch(&board.base, &board.head).await
    }

    /// The files of that patch, each with the positions of the tickets that
    /// changed it. A reader who wonders why asks the ticket, not the file.
    pub fn authors(&self, store: &Store) -> io::Result<BTreeMap<String, Vec<usize>>> {
        Ok(self.board(store)?.authors_after(0))
    }

    /// Pass a command on. Returns whether a process is at work on this goal. If
    /// none is, the command is entered here, and nothing starts from it. An error
    /// says why it makes no sense.
    pub async fn tell(&self, store: &Store, command: &Command) -> io::Result<bool> {
        self.tell_and_show(store, command, &[]).await
    }

    /// The same with pictures, which only words can have.
    pub async fn tell_and_show(
        &self,
        store: &Store,
        command: &Command,
        pictures: &[Picture],
    ) -> io::Result<bool> {
        self.tell_with_receipt(store, command, pictures)
            .await
            .map(|(running, _)| running)
    }

    /// A queued command still has to be checked when the worker stops. Keep
    /// its receipt so the editor can distinguish a rejection from a save.
    pub async fn tell_with_receipt(
        &self,
        store: &Store,
        command: &Command,
        pictures: &[Picture],
    ) -> io::Result<(bool, String)> {
        self.tell_checked(store, command, pictures, |_| Ok(()))
            .await
    }

    /// A client can require that the session it inspected is still current.
    /// Use the same board that prepares the command. Run the gate before
    /// writing attachments or touching the inbox, including on a retry.
    pub async fn tell_checked(
        &self,
        store: &Store,
        command: &Command,
        pictures: &[Picture],
        check: impl FnOnce(&GoalSpec) -> io::Result<()>,
    ) -> io::Result<(bool, String)> {
        let board = self.board(store)?;
        check(&board.spec)?;
        let mut command = command.clone();
        if let Command::Request { text, .. } | Command::Say { text, .. } = &mut command {
            commands::checked(text).map_err(failed)?;
            *text = pictures::attach(&store.pictures(), text, pictures)?;
        }
        let command = &command;
        let receipt = {
            let (_, _guard) = command.clone().prepare(store, &board).map_err(failed)?;
            store.enqueue(command)?
        };
        if store.is_running() {
            return Ok((true, receipt));
        }
        let executor = launch::executor(&board.spec.executor, Means::default()).map_err(failed)?;
        match Engine::open(store.clone(), executor, Sandbox::Off).await {
            Ok(mut engine) => {
                engine.read_inbox().await?;
                if matches!(
                    command,
                    Command::FollowUp { .. }
                        | Command::ResolveFailures { .. }
                        | Command::Revise { .. }
                        | Command::Selected { .. }
                ) {
                    // A withdrawal or a second owner's edit might have
                    // arrived first. Only our own record proves success.
                    if !store.change_recorded(&receipt)? {
                        return Err(io::Error::other(
                            "Check the ticket list before trying again.",
                        ));
                    }
                }
                Ok((false, receipt))
            }
            // Someone started it at this very moment and reads the inbox.
            Err(_) if store.is_running() => Ok((true, receipt)),
            Err(error) => Err(error),
        }
    }

    /// Work on a goal in this process until it is done, needs the user, or
    /// `close` completes.
    pub async fn work(
        &self,
        store: &Store,
        start: Start<'_>,
        show: &mut (dyn FnMut(&GoalView) + Send),
        close: impl Future<Output = ()>,
    ) -> io::Result<Outcome> {
        self.work_with_plan(store, start, None, show, close).await
    }

    /// Only the request that was just submitted may continue automatically.
    /// Normal resume, imported files and CLI planning always use `work`.
    pub async fn work_with_plan(
        &self,
        store: &Store,
        start: Start<'_>,
        mut first: Option<u64>,
        show: &mut (dyn FnMut(&GoalView) + Send),
        close: impl Future<Output = ()>,
    ) -> io::Result<Outcome> {
        tokio::pin!(close);
        let (mut launch, mut plan_only) = tokio::select! {
            launch = self.prepare(store, &start) => launch?,
            _ = &mut close => return Ok(Outcome::Closed),
        };
        // Pretend agents are done before any computer falls asleep.
        let _awake = launch.crew.is_real().then(Awake::keep);
        loop {
            let (crew, sandbox) = (launch.crew.clone(), launch.sandbox);
            let mut engine = Engine::open(store.clone(), crew, sandbox).await?;
            let mut views = engine.views();
            let outcome = {
                let run = engine.run_stage(plan_only);
                tokio::pin!(run);
                loop {
                    tokio::select! {
                        outcome = &mut run => break Some(outcome?),
                        Ok(()) = views.changed() => {
                            let view = views.borrow_and_update().clone();
                            if let Some(view) = view {
                                show(&view);
                            }
                        }
                        _ = &mut close => break None,
                    }
                }
            };
            let Some(outcome) = outcome else {
                engine.close().await?;
                return Ok(Outcome::Closed);
            };
            // How it ended is news, too. Whoever answers for the user has to see
            // the last question before this is over.
            if views.has_changed().unwrap_or(false) {
                let view = views.borrow_and_update().clone();
                if let Some(view) = view {
                    show(&view);
                }
            }
            // An automatic start is a one-shot decision at the end of the
            // first pass. It uses the same journal and checks as manual Start.
            if plan_only && outcome == Outcome::Paused {
                let request = first.take();
                let manual = engine.board().mode == journal::Mode::Running;
                let automatic = request
                    .map(|id| engine.can_start_planned(id))
                    .transpose()?
                    .unwrap_or(false);
                if manual || automatic {
                    // Hold the journal lock during the second preflight. Keep
                    // the draft intact if a collaborator is no longer ready.
                    let prepared = tokio::select! {
                        launch = self.prepare(store, &start) => launch?,
                        _ = &mut close => return Ok(Outcome::Closed),
                    };
                    if manual || engine.start_planned(request.expect("verified request"))? {
                        (launch, plan_only) = prepared;
                        continue;
                    }
                }
            }
            drop(engine);
            // A command that came while it was ending found the goal running,
            // so nobody else will look at it.
            if store.commands()?.is_empty() {
                return Ok(outcome);
            }
        }
    }

    /// An error if agents may not work here, with what to do if they should.
    pub fn check_trust(&self) -> io::Result<()> {
        match self.is_trusted() {
            true => Ok(()),
            false => Err(not_trusted(&self.trust, &self.project.root)),
        }
    }

    async fn prepare(&self, store: &Store, start: &Start<'_>) -> io::Result<(Launch, bool)> {
        self.check_trust()?;
        let board = self.board(store)?;
        let first = board.first_plan();
        let mut spec = board.spec;
        if first {
            // Sandbox checks themselves can use quota. Only the planner is
            // needed yet. Never change the authorized team stored in the goal.
            spec.team.clear();
            spec.reviewer = None;
        }
        let launch = launch::prepare(
            &spec,
            &start.kit,
            &self.config_home,
            start.watched,
            start.say,
        )
        .await
        .map_err(failed)?;
        Ok((launch, first))
    }

    /// Put the result into the project, uncommitted. Returns the files changed.
    pub async fn accept(&self, store: &Store, partial: bool) -> io::Result<usize> {
        self.accept_at(store, partial, None).await
    }

    /// Check the version the owner chose under the same lock as the write.
    pub async fn accept_at(
        &self,
        store: &Store,
        partial: bool,
        revision: Option<&str>,
    ) -> io::Result<usize> {
        let history = HistoryStore::new(&self.project.root);
        let remember = |path: &Path| history.snapshot_before("goal accept", path).map(drop);
        accept::accept_at(store, &self.project, partial, revision, &remember).await
    }

    /// Take the result out again and keep what the user changed since.
    pub async fn undo(&self, store: &Store) -> io::Result<usize> {
        let history = HistoryStore::new(&self.project.root);
        let remember = |path: &Path| history.snapshot_before("goal undo", path).map(drop);
        accept::undo(store, &self.project, &remember).await
    }

    /// Send the result to the project's `origin` as a branch. The project stays as
    /// it is.
    pub async fn publish(&self, store: &Store, partial: bool) -> io::Result<Published> {
        self.publish_at(store, partial, None, None).await
    }

    /// Browser actions carry both the result and the destination on screen.
    /// The destination includes the visible name and a process-local version.
    pub async fn publish_at(
        &self,
        store: &Store,
        partial: bool,
        revision: Option<&str>,
        destination: Option<(&str, &str)>,
    ) -> io::Result<Published> {
        publish::publish(
            store,
            &self.project,
            &GitHub::default(),
            partial,
            revision,
            destination,
        )
        .await
    }

    /// Where the user's editor finds the result: in the project once it is there, and
    /// before that in a copy, whose `git status` shows what is different from the
    /// project as the agents got it.
    pub async fn result_folder(&self, store: &Store) -> io::Result<PathBuf> {
        let board = self.board(store)?;
        if board.accepted.is_some() {
            return Ok(self.project.root.clone());
        }
        // Each result has a folder of its own, so nothing is taken away from under an
        // open editor.
        let name = board.head.get(..12).unwrap_or(&board.head);
        let dir = store.dir.join("results").join(name);
        if !dir.is_dir() {
            let hub = Hub::open(store.hub());
            hub.make_tree(&dir, &board.base).await?;
            hub.fill_tree(&dir, &board.head, &board.base).await?;
        }
        Ok(dir)
    }

    /// Delete a goal with everything its agents made. What was accepted stays in
    /// the project, but can no longer be undone.
    pub async fn remove(&self, store: &Store) -> io::Result<()> {
        let Some(mut lock) = store.lock_patiently().await? else {
            return Err(failed("the goal is still running; stop it first"));
        };
        Hub::open(store.hub())
            .unpin(&self.project, &store.id())
            .await?;
        // Copies of installed packages are many files.
        tokio::task::spawn_blocking(move || lock.discard())
            .await
            .map_err(io::Error::other)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use journal::Mode;
    use repo::tests::{sample, user_git, Sample};
    use serde_json::json;
    use std::fs;
    use view::NeedKind;

    /// Local History always lives in the real home folder.
    struct LocalHistory(PathBuf);

    impl Drop for LocalHistory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    async fn goals() -> (Sample, Goals) {
        let sample = sample().await;
        let goals = Goals {
            project: sample.project.clone(),
            trust: TrustState {
                kind: None,
                matched_path: None,
                trust_enabled: false,
            },
            state: sample.root.join("state"),
            config_home: sample.root.join("home"),
        };
        (sample, goals)
    }

    fn goal(instructions: &str) -> String {
        json!({
            "title": "Say hello", "executor": "fake", "allow_unsandboxed_checks": true,
            "tickets": [{
                "id": "a", "title": "A", "instructions": instructions,
                "mandate": {"write": ["**"]},
                "checks": [{"name": "ok", "run": "true"}],
            }],
        })
        .to_string()
    }

    async fn work(goals: &Goals, store: &Store) -> Outcome {
        let start = Start {
            kit: Kit::default(),
            watched: false,
            say: &|_| {},
        };
        let forever = std::future::pending();
        goals
            .work(store, start, &mut |_| {}, forever)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn commands_count_whether_or_not_someone_is_at_work() {
        let (sample, goals) = goals().await;
        let _history = LocalHistory(local_data_dir(&sample.project.root));
        let store = goals
            .create(&goal("ask rm -rf build\nwrite hello.txt hi"))
            .await
            .unwrap();
        assert_eq!(goals.find(Some("say-hello")).unwrap().id(), store.id());
        // A draft does nothing until the user says so.
        assert_eq!(work(&goals, &store).await, Outcome::Paused);
        assert_eq!(goals.view(&store).unwrap().counts.waiting, 1);

        let mode = |mode| Command::Mode { mode };
        assert!(!goals.tell(&store, &mode(Mode::Running)).await.unwrap());
        assert!(matches!(work(&goals, &store).await, Outcome::Waiting(_)));
        let view = goals.view(&store).unwrap();
        assert!(!view.running);
        assert_eq!(view.needs[0].kind, NeedKind::Approve);

        // Somebody may look while the directory is set up or cleared away.
        let index = repo::beside(&store.tree("a", 1), "index");
        fs::remove_file(&index).unwrap();
        assert_eq!(goals.ticket_diff(&store, "a", 1000).await.unwrap(), "");
        fs::copy(store.tree("a", 1).join(".git/index"), &index).unwrap();
        assert_eq!(goals.ticket_diff(&store, "a", 1000).await.unwrap(), "");

        let answer = Command::Answer {
            ticket: "a".into(),
            call: view.needs[0].items[0].call.clone().unwrap(),
            allowed: true,
            note: None,
        };
        assert!(!goals.tell(&store, &answer).await.unwrap());
        assert_eq!(goals.view(&store).unwrap().counts.waiting, 1);

        assert_eq!(work(&goals, &store).await, Outcome::Done);
        let patch = goals.patch(&store).await.unwrap();
        assert!(patch.ends_with(b"+hi\n"));
        let board = goals.board(&store).unwrap();
        let hub = Hub::open(store.hub());
        for (name, expected) in [
            ("hello.txt", Some("hi\n")),
            (".git/config", None),
            ("../hello.txt", None),
            ("HEAD:hello.txt", None),
        ] {
            assert_eq!(
                hub.changed_text(&board.base, &board.head, name)
                    .await
                    .unwrap()
                    .as_deref(),
                expected
            );
        }
        assert_eq!(goals.accept(&store, false).await.unwrap(), 1);
        assert!(sample.project.root.join("hello.txt").exists());
        assert_eq!(goals.undo(&store).await.unwrap(), 1);
        assert!(!sample.project.root.join("hello.txt").exists());

        assert_ne!(
            user_git(&sample.project.root, &["for-each-ref", "refs/aixlarity"]),
            ""
        );
        goals.remove(&store).await.unwrap();
        assert_eq!(
            user_git(&sample.project.root, &["for-each-ref", "refs/aixlarity"]),
            ""
        );
        assert!(goals.find(None).is_err());
    }

    mod follow_up;

    #[tokio::test]
    async fn instruction_checks_follow_one_change_without_commanding_agents() {
        use view::{InstructionCheck, Verdict};
        let (sample, goals) = goals().await;
        let _history = LocalHistory(local_data_dir(&sample.project.root));
        let store = goals.create(&goal("write hello.txt hi")).await.unwrap();
        let say = |text: &str| Command::Say {
            text: text.into(),
            tickets: vec![],
        };
        goals.tell(&store, &say("private direction")).await.unwrap();
        let before = goals.board(&store).unwrap();
        let note = before.guidance[0].id;
        let mut check = InstructionCheck {
            ticket: "a".into(),
            note,
            commit: before.head.clone(),
            previous: 0,
            verdict: Verdict::Matches,
            follow_up: None,
        };
        assert!(store.check_instruction(&check).is_err());
        goals
            .tell(
                &store,
                &Command::Mode {
                    mode: Mode::Running,
                },
            )
            .await
            .unwrap();
        assert_eq!(work(&goals, &store).await, Outcome::Done);
        goals
            .tell(&store, &say("only for later work"))
            .await
            .unwrap();
        let board = goals.board(&store).unwrap();
        let later = board.guidance[1].id;
        assert_eq!(goals.ticket(&store, "a").unwrap().guidance_ids, vec![note]);
        let original = store.deliveries(&board, Some(note));
        let change = original.work("a").unwrap();
        assert_eq!(change.commit, board.head);
        assert_eq!((change.files, change.passed), (1, 1));
        assert!(change.assessment.is_none());
        assert!(store.deliveries(&board, Some(later)).recipients.is_empty());
        let journal = fs::read(store.journal()).unwrap();
        // Exact commit and note. A matching ticket ID alone never suffices.
        assert!(store.check_instruction(&check).is_err());
        check.commit.clone_from(&board.head);
        check.note = later;
        assert!(store.check_instruction(&check).is_err());
        check.note = note;
        let saved = store.check_instruction(&check).unwrap();
        assert_eq!(saved.revision, 1);
        let reopened = goals.find(Some(&store.id())).unwrap();
        let fresh = goals.board(&reopened).unwrap();
        assert_eq!(
            reopened
                .deliveries(&fresh, Some(note))
                .work("a")
                .unwrap()
                .assessment,
            Some(saved)
        );
        check.verdict = Verdict::NeedsChanges;
        assert!(reopened.check_instruction(&check).is_err());
        check.previous = 1;
        assert_eq!(reopened.check_instruction(&check).unwrap().revision, 2);
        assert_eq!(
            reopened.instruction_issues(&fresh).unwrap().get(&note),
            Some(&1)
        );
        // A copied assessment of an earlier instruction cannot produce a
        // reminder for the same ticket under a later broadcast.
        let mut copied: serde_json::Value = serde_json::from_slice(
            &fs::read(store.dir.join(format!("instruction-{note}.json"))).unwrap(),
        )
        .unwrap();
        copied["note"] = later.into();
        let wrong = store.dir.join(format!("instruction-{later}.json"));
        fs::write(&wrong, copied.to_string()).unwrap();
        assert!(store.deliveries(&fresh, Some(later)).checks_unavailable);
        assert!(store.instruction_issues(&fresh).is_err());
        fs::remove_file(wrong).unwrap();
        check.previous = 2;
        check.verdict = Verdict::Clear;
        assert_eq!(store.check_instruction(&check).unwrap().revision, 3);
        assert!(store.instruction_issues(&fresh).unwrap().is_empty());
        check.previous = 0;
        check.verdict = Verdict::Matches;
        assert!(store.check_instruction(&check).is_err());
        assert_eq!(fs::read(store.journal()).unwrap(), journal);
        assert_eq!(store.last_seen(), Some(0));
        assert!(!sample.project.root.join("hello.txt").exists());
        let path = store.dir.join(format!("instruction-{note}.json"));
        let original = fs::read_to_string(&path).unwrap();
        assert!(!original.contains("private direction"));
        fs::write(&path, "{").unwrap();
        let broken = store.deliveries(&board, Some(note));
        assert!(broken.checks_unavailable && broken.work("a").is_some());
        assert!(store.check_instruction(&check).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{");
        fs::write(path, original).unwrap();
        check.previous = 3;
        check.verdict = Verdict::NeedsChanges;
        store.check_instruction(&check).unwrap();
        goals.tell(&store, &Command::Unsay { note }).await.unwrap();
        let after = goals.board(&store).unwrap();
        assert!(store.instruction_issues(&after).unwrap().is_empty());
        assert!(store.deliveries(&after, Some(note)).selected.is_none());
        check.previous = 4;
        check.verdict = Verdict::Matches;
        assert!(store.check_instruction(&check).is_err());
        goals.remove(&store).await.unwrap();
    }

    #[tokio::test]
    async fn a_project_can_begin_with_nothing() {
        let (sample, mut goals) = goals().await;
        let folder = sample.root.join("empty");
        std::fs::create_dir(&folder).unwrap();
        crate::projects::begin(&folder).await.unwrap();
        goals.project = Project::find(&folder).await.unwrap();
        let _history = LocalHistory(local_data_dir(&goals.project.root));

        let store = goals.create(&goal("write src/hello.txt hi")).await.unwrap();
        let mode = Mode::Running;
        goals.tell(&store, &Command::Mode { mode }).await.unwrap();
        assert_eq!(work(&goals, &store).await, Outcome::Done);
        let error = goals.publish(&store, false).await.unwrap_err();
        assert!(error.to_string().contains("'origin'"), "{error}");
        assert_eq!(goals.accept(&store, false).await.unwrap(), 1);
        let text = std::fs::read_to_string(folder.join("src/hello.txt")).unwrap();
        assert_eq!(text, "hi\n");
        assert_eq!(goals.undo(&store).await.unwrap(), 1);
        assert!(!folder.join("src").exists());
    }

    #[tokio::test]
    async fn words_are_enough_to_begin_with() {
        let (_sample, goals) = goals().await;
        let wish = |text: &str, executor: &str, budget_usd| Wish {
            funding: None,
            quotas: Default::default(),
            text: text.into(),
            executor: executor.into(),
            model: None,
            planning_model: None,
            team: Vec::new(),
            reviewer: None,
            supervise: false,
            workers: Some(7),
            budget_usd,
            folders: Vec::new(),
            pictures: Vec::new(),
        };
        let error = goals.plan(wish("Do it", "claude", None)).await;
        assert!(error.unwrap_err().to_string().contains("budget_usd"));
        assert!(goals.plan(wish(" \n", "fake", None)).await.is_err());
        assert!(goals.stores().is_empty(), "nothing is left of a mistake");

        let store = goals
            .plan(wish("Say hello\nSay goodbye", "fake", Some(1.0)))
            .await
            .unwrap();
        let board = goals.board(&store).unwrap();
        assert_eq!(board.spec.title, "Say hello");
        assert_eq!(
            (board.workers, board.spec.limits.ticket_budget_usd),
            (7, 1.0)
        );
        assert!(board.wants_a_process() && board.mode == Mode::Draft);
        let need = |view: GoalView| view.needs.first().map(|need| need.kind);
        assert_eq!(need(goals.view(&store).unwrap()), Some(NeedKind::NoPlan));

        assert_eq!(work(&goals, &store).await, Outcome::Paused);
        let board = goals.board(&store).unwrap();
        assert_eq!(board.tickets.len(), 2);
        assert!(!board.wants_a_process());

        // Once it runs, words lead to suggestions. They can be read like tickets.
        let running = Command::Mode {
            mode: Mode::Running,
        };
        goals.tell(&store, &running).await.unwrap();
        assert_eq!(work(&goals, &store).await, Outcome::Done);
        let more = Command::Request {
            text: "Say it louder".into(),
            about: Vec::new(),
        };
        goals.tell(&store, &more).await.unwrap();
        work(&goals, &store).await;
        let new = goals.view(&store).unwrap().request.unwrap().add;
        let dossier = goals.dossier(&store, &new[0]).unwrap();
        assert_eq!(dossier.spec.title, "Say it louder");
        assert_eq!(dossier.ticket.state, "waiting");
        assert!(goals.specs(&store, &new).is_err(), "not on the list yet");
        let known = goals.specs(&store, &[board.ticket_spec(0).id.clone()]);
        assert_eq!(known.unwrap()[0].title, "Say hello");

        // The mistake is told at once, and nothing comes of it.
        let events = store.read().unwrap().len();
        let draft = Command::Mode { mode: Mode::Draft };
        assert!(goals.tell(&store, &draft).await.is_err());
        let nobody = Command::Hold {
            tickets: vec!["nobody".into()],
            on: true,
        };
        let error = goals.tell(&store, &nobody).await.unwrap_err();
        assert!(error.to_string().contains("nobody"), "{error}");
        assert_eq!(store.read().unwrap().len(), events);
    }

    #[tokio::test]
    async fn pictures_go_along_with_words() {
        let (_sample, goals) = goals().await;
        let picture = |name: &str, data: &[u8]| Picture {
            name: name.into(),
            data: data.to_vec(),
        };
        let wish = |pictures: Vec<Picture>| Wish {
            funding: None,
            quotas: Default::default(),
            text: "The button is cut off".into(),
            executor: "fake".into(),
            model: None,
            planning_model: None,
            team: Vec::new(),
            reviewer: None,
            supervise: false,
            workers: None,
            budget_usd: None,
            folders: Vec::new(),
            pictures,
        };
        let error = goals.plan(wish(vec![picture("a.png", b"text")])).await;
        assert!(error.unwrap_err().to_string().contains("not a picture"));
        assert!(goals.stores().is_empty(), "nothing is left of a mistake");

        let png = b"\x89PNG and so on";
        let store = goals.plan(wish(vec![picture("a.png", png)])).await.unwrap();
        work(&goals, &store).await;
        // The picture is no line of the wish, but every ticket could be about it.
        let board = goals.board(&store).unwrap();
        assert_eq!(board.tickets.len(), 1);
        let said = &board.ticket_spec(0).instructions;
        let (_, file) = said.split_once(pictures::MARK).unwrap();
        let file = Path::new(file.split(']').next().unwrap());
        assert_eq!(fs::read(file).unwrap(), png);

        // Also later, to the agents themselves.
        let text = "Like this".to_string();
        let tickets = Vec::new();
        let command = Command::Say { tickets, text };
        let shown = [picture("b.gif", b"GIF89a")];
        goals.tell_and_show(&store, &command, &shown).await.unwrap();
        let guidance = &goals.board(&store).unwrap().guidance[0].text;
        assert!(guidance.contains("2-b.gif]"), "{guidance}");
        goals.remove(&store).await.unwrap();
        assert!(!file.exists());
    }

    #[tokio::test]
    async fn agents_can_get_a_part_of_a_large_project() {
        let (sample, goals) = goals().await;
        let wish = |folders: &[&str]| Wish {
            funding: None,
            quotas: Default::default(),
            text: "Tidy up".into(),
            executor: "fake".into(),
            model: None,
            planning_model: None,
            team: Vec::new(),
            reviewer: None,
            supervise: false,
            workers: None,
            budget_usd: None,
            pictures: Vec::new(),
            folders: folders.iter().map(|name| name.to_string()).collect(),
        };
        for wrong in ["srcs", "../user", "/", "src/a.txt"] {
            let error = goals.plan(wish(&[wrong])).await.unwrap_err().to_string();
            assert!(error.contains("is not a folder of this project"), "{error}");
        }

        let store = goals.plan(wish(&["./src/"])).await.unwrap();
        work(&goals, &store).await;
        let board = goals.board(&store).unwrap();
        assert_eq!(board.spec.checkout, ["src"]);
        let mut ticket = board.ticket_spec(0).clone();
        assert!(ticket.mandate.write[0].starts_with("src/notes/"));

        // Nobody has `tests`, so no check could ever see what is written there.
        ticket.mandate.write = vec!["tests/new.txt".into()];
        let edit = Box::new(spec::Edit {
            change: vec![ticket],
            ..Default::default()
        });
        let error = goals.tell(&store, &Command::Edit { edit }).await;
        let error = error.unwrap_err().to_string();
        assert!(
            error.contains("agents get only these folders: src"),
            "{error}"
        );

        let running = Command::Mode {
            mode: Mode::Running,
        };
        goals.tell(&store, &running).await.unwrap();
        assert_eq!(work(&goals, &store).await, Outcome::Done);
        goals.accept(&store, false).await.unwrap();
        let notes = std::fs::read_dir(sample.project.root.join("src/notes"));
        assert_eq!(notes.unwrap().count(), 1);
        assert!(sample.project.root.join("tests/t.txt").exists());
    }

    #[tokio::test]
    async fn closing_keeps_the_goal_going_for_the_next_time() {
        let (_sample, goals) = goals().await;
        let store = goals.create(&goal("[1] hang\nwrite a 1")).await.unwrap();
        let running = Command::Mode {
            mode: Mode::Running,
        };
        goals.tell(&store, &running).await.unwrap();
        let start = Start {
            kit: Kit::default(),
            watched: false,
            say: &|_| {},
        };
        let mut seen = 0;
        let mut show = |view: &GoalView| seen += view.counts.working;
        let soon = tokio::time::sleep(std::time::Duration::from_secs(2));
        let outcome = goals.work(&store, start, &mut show, soon).await.unwrap();
        assert_eq!(outcome, Outcome::Closed);
        assert!(seen > 0);
        let view = goals.view(&store).unwrap();
        assert_eq!((view.mode, view.counts.waiting), (Mode::Running, 1));
        assert!(!view.running);
    }

    #[tokio::test]
    async fn agents_do_not_start_in_a_project_the_user_does_not_trust() {
        let (_sample, mut goals) = goals().await;
        goals.trust.trust_enabled = true;
        let store = goals.create(&goal("write a 1")).await.unwrap();
        let start = Start {
            kit: Kit::default(),
            watched: true,
            say: &|_| {},
        };
        let forever = std::future::pending();
        let result = goals.work(&store, start, &mut |_| {}, forever).await;
        assert!(result.unwrap_err().to_string().contains("not trusted"));
    }
}
