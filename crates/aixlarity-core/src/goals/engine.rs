//! Runs a goal: hands out tickets, judges the results, integrates them.
//!
//! There is one loop, and only it changes state. Everything slow (agents,
//! checks, git) runs in tasks that report back with a message. The loop writes
//! the event to the journal, then looks for something to start. A crash at any
//! point leaves a journal that says exactly what is finished.
//!
//! ```text
//! queued -> working -> claimed -> (optional review) -> verified -> integrated
//!    ^         |          |           |
//!    +---------+----------+-----------+   not good enough: try again, or ask
//! ```
//!
//! The user can change everything while it runs. That works because nothing here
//! trusts what it knew when a task began: a result counts only if its ticket is
//! still where it was then ([`Job`]), and an agent is stopped before its ticket
//! changes under it.

mod handoff;
mod review;

use crate::oversight::context::{Guard, Reason, Source};

use std::collections::{HashMap, HashSet};
use std::fs;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::activity::{self, Act};
use super::board::{About, Board, Note, Phase, Planning};
use super::brought::{self, remove_tree};
use super::checks::needs::Need;
use super::checks::{describe_failures, see_nothing, CheckRunner};
use super::commands::Command;
use super::disk;
use super::executor::{told_to_stop, End, Executor, Input, Report, Turn};
use super::journal::{
    now_ms, Cause, CheckOutcome, CheckResult, Event, Evidence, Journal, MergeOutcome, Mode, Next,
    PlanOutcome, Step, TurnOutcome,
};
use super::launch::Crew;
use super::mail::{self, Letter};
use super::planner::{self, Bill, Planned};
use super::prompts;
use super::remarks::Remarks;
use super::repo::{beside, failed, Hub, Merge, Pin, Project};
use super::sandbox::{credential_paths, install_programs, Sandbox};
use super::scheduler::{
    after_failure, may_cost_more, next_in_line, turns_to_start, why_stuck, Lesson, Start, Stuck,
};
use super::scope::Scope;
use super::services::Services;
use super::spec::{Check, GoalSpec};
use super::store::{Lock, Store};
use super::throttle::room;
use super::view::{self, GoalView};

/// How long an agent may take to wind up after it was told to stop.
const GRACE: Duration = Duration::from_secs(20);
/// How often the inbox is read.
const POLL: Duration = Duration::from_millis(300);
/// Pause after a usage limit that does not say when it ends.
const DEFAULT_PAUSE_MS: u64 = 5 * 60_000;
const USAGE_LIMIT: &str = "The provider reported a usage limit.";
const RETRY_LIMIT: &str =
    "Rate limit reached. Automatic retries stopped. Check your usage before retrying.";
/// Longest diff handed to the next agent.
const DIFF_FOR_AGENT: usize = 12_000;
/// Why there is no further try.
const NOTHING_NEW: &str = "the agent changed nothing since the last one";

/// Why `run` returned.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Every ticket is integrated.
    Done,
    /// The user stopped it, or it stopped itself; see the mode's reason.
    Paused,
    /// Nothing can go on without the user.
    Waiting(Stuck),
    /// This process was told to end. The goal goes on with the next one.
    Closed,
}

pub struct Engine {
    guard: Guard,
    store: Store,
    journal: Journal,
    board: Board,
    hub: Hub,
    checks: Arc<CheckRunner>,
    crew: Crew,
    free_slots: Vec<usize>,
    turns: HashMap<usize, Run>,
    checking: HashMap<usize, (usize, JoinHandle<()>)>,
    merging: Option<(usize, JoinHandle<()>)>,
    planning: Option<Run>,
    /// Tickets that nobody may start on until a command of the user is obeyed.
    resting: HashSet<usize>,
    /// Something happened since the last view was published.
    changed: bool,
    views: watch::Sender<Option<Arc<GoalView>>>,
    sender: mpsc::UnboundedSender<Message>,
    messages: mpsc::UnboundedReceiver<Message>,
    /// Every task holds a copy. An aborted task may take a moment to end, and
    /// until then nobody else may work with the same directories.
    lock: Arc<Lock>,
}

/// An agent at work.
struct Run {
    /// Tells it to wind up.
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// What a task was started for.
struct Job {
    ticket: usize,
    step: Step,
    visit: usize,
}

enum Message {
    Turn(Job, io::Result<Worked>),
    Checked(Job, io::Result<Checked>),
    Reviewed(Job, Report),
    Merged(Job, io::Result<Merged>),
    Planned(Planned),
}

struct Worked {
    report: Report,
    /// Unfinished changes of a turn that failed, for whoever tries next.
    leftovers: String,
}

enum Checked {
    Withheld(Reason),
    Unreadable(String),
    OutOfScope(Vec<String>, Evidence),
    Nothing(Evidence),
    /// It does not fit what it builds on.
    Conflict {
        files: Vec<String>,
        diff: String,
        evidence: Evidence,
    },
    Failed(Evidence, Option<Moved>),
    Passed {
        commit: String,
        onto: Option<String>,
        evidence: Evidence,
    },
}

/// Work on top of newer integrated work than its agent has seen.
struct Moved {
    onto: String,
    tree: String,
}

enum Merged {
    Withheld(Reason),
    Integrated(String, Vec<CheckResult>),
    Conflict {
        files: Vec<String>,
        diff: String,
    },
    Broken {
        checks: Vec<CheckResult>,
        moved: bool,
        diff: String,
    },
}

/// Set up a goal without starting it. The user first sees what goes into the
/// snapshot, because it will be sent to the agent's vendor. It may have no
/// tickets yet: the user can ask for them in their own words.
pub async fn create(
    state: &std::path::Path,
    project: &Project,
    mut spec: GoalSpec,
) -> io::Result<Store> {
    project.check_git_version().await?;
    let ignored = project.ignored().await?;
    let bring = brought::choose(spec.bring.as_deref(), &spec.checkout, &ignored);
    let bring = bring.map_err(failed)?;
    spec.bring = Some(bring.clone());
    if spec.services.is_none() {
        spec.services = Services::of_project(&project.root).map_err(failed)?;
    }
    clear_cut_off(state, project).await;
    // Choosing the same title from two windows must never reopen a goal.
    let (store, mut lock) = Store::reserve(state, || new_id(&spec.title))?;
    let result = async {
        let mut hub = Hub::create(store.hub(), project, &spec.checkout, bring).await?;
        let snapshot = hub.snapshot(project).await?;
        let belongs = |path: &str| brought::has_a_place(path, &spec.checkout);
        let submodules = hub.keep_submodules(project, &snapshot.links, belongs);
        let submodules = submodules.await?;
        let mut rules = snapshot.rules;
        rules.retain(|path| belongs(path));
        let message = format!("Project before: {}", spec.title);
        let parent = snapshot.parent.as_deref();
        let base = hub.commit(&snapshot.tree, parent, &message).await?;
        let (mut journal, _) = Journal::open(&store.journal())?;
        let record = journal.draft(Event::Created {
            goal: store.id(),
            workspace: project.root.to_string_lossy().into_owned(),
            spec: Box::new(spec),
            base,
            untracked: snapshot.untracked,
            left_out: [snapshot.left_out, submodules.missing].concat(),
            submodules: submodules.paths,
            rules,
        });
        // Reject invalid tickets before touching a reference in the user's
        // repository. If writing the first event fails, undo only our pin.
        Board::new(&record).map_err(failed)?;
        if let Some(parent) = parent {
            hub.pin(project, &store.id(), Pin::Start, parent).await?;
            if let Err(error) = journal.write(&record) {
                let _ = hub.rollback_start(project, &store.id(), parent).await;
                return Err(error);
            }
            Ok(())
        } else {
            journal.write(&record)
        }
    };
    let result = result.await;
    // Keep ownership until the journal is ready or the failed draft is gone.
    // A concurrent cleanup otherwise sees an abandoned folder and may remove it.
    if result.is_err() {
        let _ = lock.discard();
    }
    drop(lock);
    result.map(|()| store)
}

/// A new goal gets copies of the project and its packages. If creating it was cut
/// off, nobody else would ever remove them. A failure here is no reason to refuse
/// the next goal.
async fn clear_cut_off(state: &std::path::Path, project: &Project) {
    for (store, mut lock) in Store::cut_off(state) {
        let hub = Hub::open(store.hub());
        if hub.unpin(project, &store.id()).await.is_err() {
            continue;
        }
        let _ = tokio::task::spawn_blocking(move || lock.discard()).await;
    }
}

/// Run a command the way a check runs: on a clean copy of the project as it is now, in
/// the sandbox, with the project's services. To find out whether it works here before
/// an agent is paid to make it pass.
pub async fn try_check(
    state: &std::path::Path,
    project: &Project,
    sandbox: Sandbox,
    check: &Check,
) -> io::Result<CheckResult> {
    project.check_git_version().await?;
    let ignored = project.ignored().await?;
    let bring = brought::choose(None, &[], &ignored).map_err(failed)?;
    let services = Services::of_project(&project.root).map_err(failed)?;
    let place = Trial(state.join(format!("try-{}", uuid::Uuid::new_v4().simple())));
    fs::create_dir_all(&place.0)?;
    let mut hub = Hub::create(place.0.join("hub.git"), project, &[], bring).await?;
    let snapshot = hub.snapshot(project).await?;
    let links = &snapshot.links;
    hub.keep_submodules(project, links, |_| true).await?;
    let base = hub.commit(&snapshot.tree, None, "try").await?;
    install_programs(&hub.programs())?;
    if let Some(services) = &services {
        services.install(&hub.programs())?;
    }
    let runner = CheckRunner {
        hub,
        sandbox,
        root: place.0.join("checks"),
        cache_dirs: Vec::new(),
        hidden: credential_paths(),
        services,
        running: Store {
            dir: place.0.clone(),
        }
        .running(),
        passed: Default::default(),
        without: Default::default(),
        found: Default::default(),
    };
    let checks = std::slice::from_ref(check);
    let log = place.0.join("try");
    let mut results = runner.run("try", &base, &base, checks, &log).await?;
    Ok(results.remove(0))
}

/// Removed however it ends.
struct Trial(PathBuf);

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `Fix the login page` -> `fix-the-login-page-3f2a`
fn new_id(title: &str) -> String {
    let mut words = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            words.push(c);
        } else if !words.is_empty() && !words.ends_with('-') {
            words.push('-');
        }
        if words.len() >= 32 {
            break;
        }
    }
    let words = words.trim_matches('-');
    let tail = &uuid::Uuid::new_v4().simple().to_string()[..4];
    if words.is_empty() {
        format!("goal-{tail}")
    } else {
        format!("{words}-{tail}")
    }
}

impl Engine {
    /// Take over a goal, new or interrupted. Fails if another process runs it.
    pub async fn open(store: Store, crew: impl Into<Crew>, sandbox: Sandbox) -> io::Result<Self> {
        let lock = store
            .lock_patiently()
            .await?
            .ok_or_else(|| failed("this goal is already running in another process"))?;
        let (mut journal, records) = Journal::open(&store.journal())?;
        let mut board = Board::replay(&records).map_err(failed)?;
        let interrupted_at = board.updated_at;
        let opened = journal.draft(Event::Opened);
        board.apply(&opened).map_err(failed)?;
        journal.write(&opened)?;
        store.running().clear_orphans().await?;
        store.clear_git_locks().await?;

        let hub = Hub::open(store.hub());
        if !hub.has(&board.head).await {
            return Err(failed(format!(
                "the integrated work {} is missing from {}",
                board.head,
                store.hub().display()
            )));
        }
        install_programs(&hub.programs())?;
        if let Some(services) = &board.spec.services {
            services.install(&hub.programs())?;
        }
        let checks = CheckRunner {
            hub: hub.clone(),
            sandbox,
            root: store.checks(),
            cache_dirs: board.spec.cache_dirs.clone(),
            hidden: credential_paths(),
            services: board.spec.services.clone(),
            running: store.running(),
            passed: Default::default(),
            without: Default::default(),
            found: Default::default(),
        };
        let (sender, messages) = mpsc::unbounded_channel();
        let mut engine = Self {
            guard: Guard::load(std::path::Path::new(&board.workspace)),
            free_slots: (0..board.spec.limits.checkers).rev().collect(),
            store,
            journal,
            board,
            hub,
            checks: Arc::new(checks),
            crew: crew.into(),
            turns: HashMap::new(),
            checking: HashMap::new(),
            merging: None,
            planning: None,
            resting: HashSet::new(),
            changed: true,
            views: watch::channel(None).0,
            sender,
            messages,
            lock: Arc::new(lock),
        };
        // Agents that were working when the last run ended are gone.
        engine.close_open_turns(interrupted_at)?;
        Ok(engine)
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    /// The goal as people see it, at most a few times per second however many
    /// agents are at work.
    pub fn views(&self) -> watch::Receiver<Option<Arc<GoalView>>> {
        self.views.subscribe()
    }

    fn publish(&mut self) {
        if std::mem::take(&mut self.changed) {
            let view = view::goal(&self.board, true, now_ms());
            self.views.send_replace(Some(Arc::new(view)));
        }
    }

    /// Work until everything is done or nothing can go on.
    pub async fn run(&mut self) -> io::Result<Outcome> {
        self.run_stage(false).await
    }

    /// The request number is held in the launching process, never in a
    /// project file. Closing a window, cancelling or replacing a request
    /// cannot arm an unrelated draft (including one opened on a later day).
    pub(super) fn can_start_planned(&self, request: u64) -> io::Result<bool> {
        if self.board.mode != Mode::Draft
            || !self.is_idle()
            || self.board.spec.limits.funding.is_none()
            || !self.store.commands()?.is_empty()
            || !self
                .board
                .request
                .as_ref()
                .is_some_and(|r| r.id == request && matches!(r.state, Planning::Adopted { .. }))
        {
            return Ok(false);
        }
        Ok((Command::Mode {
            mode: Mode::Running,
        })
        .fit(&self.board)
        .is_ok())
    }

    pub(super) fn start_planned(&mut self, request: u64) -> io::Result<bool> {
        if !self.can_start_planned(request)? {
            return Ok(false);
        }
        self.record(Event::Mode {
            mode: Mode::Running,
            reason: Some("Automatic start after the first plan".into()),
            command: None,
        })?;
        Ok(true)
    }

    pub(super) async fn run_stage(&mut self, plan_only: bool) -> io::Result<Outcome> {
        let mut poll = tokio::time::interval(POLL);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            self.read_inbox().await?;
            // A second window may have manually started the just-finished
            // plan. Prepare all of its executors before releasing a ticket.
            if plan_only && self.board.mode != Mode::Draft && self.is_idle() {
                self.publish();
                return Ok(Outcome::Paused);
            }
            // A cooldown that expires between dispatch and the idle check
            // must get another pass, even if no agent is left to wake us up.
            let now = now_ms();
            self.start_what_can_start(now)?;
            self.exchange_mail()?;
            if self.is_idle() {
                if let Some(outcome) = self.why_idle(now)? {
                    if outcome == Outcome::Done {
                        self.tidy().await;
                    }
                    self.publish();
                    return Ok(outcome);
                }
            }
            tokio::select! {
                Some(message) = self.messages.recv() => {
                    self.receive(message)?;
                    while let Ok(message) = self.messages.try_recv() {
                        self.receive(message)?;
                    }
                }
                _ = poll.tick() => self.publish(),
            }
        }
    }

    fn is_idle(&self) -> bool {
        self.turns.is_empty()
            && self.checking.is_empty()
            && self.merging.is_none()
            && self.planning.is_none()
    }

    /// Stop all agents and checks at once. The next `open` goes on from here.
    pub async fn close(mut self) -> io::Result<()> {
        self.kill_everything().await
    }

    /// Directories are only needed for work that is not finished.
    async fn tidy(&self) {
        let folders = [self.store.checks(), self.store.trees()];
        let _ = tokio::task::spawn_blocking(move || {
            for folder in folders {
                let _ = fs::remove_dir_all(folder);
            }
        })
        .await;
    }

    /// Check that the event fits, then store it.
    fn record(&mut self, event: Event) -> io::Result<()> {
        let record = self.journal.draft(event);
        self.board.apply(&record).map_err(failed)?;
        self.changed = true;
        self.journal.write(&record)
    }

    fn why_idle(&mut self, now: u64) -> io::Result<Option<Outcome>> {
        if self.board.is_done() {
            return Ok(Some(Outcome::Done));
        }
        match self.board.mode {
            Mode::Running => match why_stuck(&self.board, now) {
                Stuck::UsageLimit(_) => Ok(None),
                stuck => Ok(Some(Outcome::Waiting(stuck))),
            },
            Mode::Draining => {
                self.record(Event::Mode {
                    mode: Mode::Paused,
                    reason: Some("everything that was started is finished".to_string()),
                    command: None,
                })?;
                Ok(Some(Outcome::Paused))
            }
            Mode::Draft | Mode::Paused | Mode::Stopped => Ok(Some(Outcome::Paused)),
        }
    }

    // ---- commands from the user ----

    pub async fn read_inbox(&mut self) -> io::Result<()> {
        let mut line_waits = false;
        self.resting.clear();
        for (id, command) in self.store.commands()? {
            if line_waits && !command.may_overtake() {
                continue;
            }
            // Seen: we crashed between writing the event and removing the file.
            if self.board.has_seen(&id) || self.obey(&id, command).await? {
                self.store.forget(&id)?;
            } else {
                line_waits = true;
            }
        }
        Ok(())
    }

    /// Returns whether the command is settled. If not, agents were told to stop
    /// for it, and it stays in the inbox until all of them have. Those that stop
    /// first must not be sent back to work meanwhile, or they never all rest.
    async fn obey(&mut self, id: &str, command: Command) -> io::Result<bool> {
        let (command, guard) = match command.prepare(&self.store, &self.board) {
            Ok(command) => command,
            Err(why) => {
                let command = id.to_string();
                self.record(Event::Refused { command, why })?;
                return Ok(true);
            }
        };
        let tickets = command.needs_at_rest(&self.board);
        let mut in_the_way: Vec<&Run> = tickets
            .iter()
            .filter_map(|index| self.turns.get(index))
            .collect();
        if command == Command::Dismiss {
            in_the_way.extend(&self.planning);
        }
        if !in_the_way.is_empty() {
            for run in in_the_way {
                let _ = run.stop.send(true);
            }
            self.resting.extend(tickets);
            return Ok(false);
        }

        if let Command::Unsay { note } = command {
            self.withdraw_mail(note)?;
        }

        let mode = match command {
            Command::Mode { mode } => Some(mode),
            _ => None,
        };
        let wanted: Vec<bool> = self.board.tickets.iter().map(|t| t.is_wanted()).collect();
        self.record(command.event(id.to_string()))?;
        drop(guard);
        for (index, _) in wanted.iter().enumerate().filter(|(_, wanted)| **wanted) {
            let ticket = &self.board.tickets[index];
            // While something still reads the directory it stays, until the end.
            if !ticket.is_wanted() && ticket.attempt > 0 && !self.is_judged(index) {
                let name = &self.board.ticket_spec(index).id;
                tokio::spawn(remove_tree(self.store.tree(name, ticket.attempt)));
            }
        }
        match mode {
            Some(Mode::Paused) => self.interrupt_agents(),
            Some(Mode::Stopped) => self.kill_everything().await?,
            _ => {}
        }
        Ok(true)
    }

    /// Ask every agent to save its session and stop.
    fn interrupt_agents(&self) {
        for run in self.turns.values().chain(&self.planning) {
            let _ = run.stop.send(true);
        }
    }

    /// Hand over what the user said to agents at work, and write down what they
    /// have read.
    fn exchange_mail(&mut self) -> io::Result<()> {
        let at_work: Vec<usize> = self.turns.keys().copied().collect();
        for index in at_work {
            // User guidance belongs to the author. Stop a now obsolete review
            // and let the author read the message before the next submission.
            let ticket = &self.board.tickets[index];
            if matches!(ticket.phase, Phase::Review { .. }) {
                if ticket.missed_a_word() {
                    let _ = self.turns[&index].stop.send(true);
                }
                continue;
            }
            self.deliver(index)?;
            self.note_what_was_read(index, false)?;
        }
        Ok(())
    }

    fn deliver(&self, index: usize) -> io::Result<()> {
        let ticket = &self.board.tickets[index];
        let records = self.records(index);
        let mut known = None;
        for note in ticket.notes.iter().filter(|note| !note.heard && !note.sent) {
            let known = known.get_or_insert_with(|| mail::known(&records));
            if !known.contains(&note.id) {
                let letter = Letter {
                    news: note.about == About::News,
                    text: note.text.clone(),
                };
                mail::put(&records, note.id, &letter)?;
            }
        }
        Ok(())
    }

    /// Take words away from agents at work that have not seen them. Those that were
    /// quicker know them, and have to be told that they do not count any more.
    fn withdraw_mail(&mut self, note: u64) -> io::Result<()> {
        let at_work: Vec<usize> = self.turns.keys().copied().collect();
        for index in at_work {
            // User guidance belongs to the author. A reviewer must never mark it
            // as heard, otherwise a new instruction could be lost before merge.
            if self.board.tickets[index].phase != Phase::Working {
                continue;
            }
            let mut notes = self.board.tickets[index].notes.iter();
            let waits = notes.any(|other| other.id == note && !other.heard && !other.sent);
            if waits && !mail::withdraw(&self.records(index), note) {
                let step = self.board.current_step(index);
                let notes = vec![note];
                self.record(Event::Heard { step, notes })?;
            }
        }
        Ok(())
    }

    /// An agent knows what it was told once it has done something since. `sure`:
    /// the way its turn ended shows the same.
    fn note_what_was_read(&mut self, index: usize, sure: bool) -> io::Result<()> {
        let ticket = &self.board.tickets[index];
        if !ticket.has_unread() {
            return Ok(());
        }
        let last = self.last_act(index);
        let began = sure || last.is_some();
        let answered = sure || last.is_some_and(|act| act != Act::Hear);
        let taken = mail::taken(&self.records(index));
        let knows = |note: &&Note| match note.sent {
            true => began,
            false => answered && taken.contains(&note.id),
        };
        let notes: Vec<u64> = ticket
            .notes
            .iter()
            .filter(|note| !note.heard)
            .filter(knows)
            .map(|note| note.id)
            .collect();
        if notes.is_empty() {
            return Ok(());
        }
        let step = self.board.current_step(index);
        self.record(Event::Heard { step, notes })
    }

    /// What the agent did last in its current turn.
    fn last_act(&self, index: usize) -> Option<Act> {
        let turn = self.board.tickets[index].turn;
        activity::last(&self.records(index))
            .filter(|last| last.turn == turn)
            .map(|last| last.act)
    }

    fn records(&self, index: usize) -> PathBuf {
        let name = &self.board.ticket_spec(index).id;
        self.store.records(name, self.board.tickets[index].attempt)
    }

    async fn kill_everything(&mut self) -> io::Result<()> {
        let merging = self.merging.take().map(|(_, task)| task);
        let checking = self.checking.drain().map(|(_, (slot, task))| {
            self.free_slots.push(slot);
            task
        });
        let turns = self.turns.drain().map(|(_, run)| run);
        let tasks: Vec<JoinHandle<()>> = turns
            .chain(self.planning.take())
            .map(|run| run.task)
            .chain(checking)
            .chain(merging)
            .collect();
        for task in tasks {
            task.abort();
            // Returns once the task is gone, and its processes with it.
            let _ = task.await;
        }
        // Work that finished at the last moment is lost on purpose: "stop now"
        // must not integrate anything afterwards.
        while self.messages.try_recv().is_ok() {}
        self.close_open_turns(now_ms())
    }

    /// Turns that were cut off without a report.
    fn close_open_turns(&mut self, end: u64) -> io::Result<()> {
        for index in 0..self.board.tickets.len() {
            if self.board.tickets[index].phase == Phase::Working {
                let next = self.next_after_interruption(index);
                let report = Report::new(End::Interrupted, None);
                let why = String::new();
                self.close_turn(index, &report, TurnOutcome::Interrupted { next, why }, end)?;
            } else if matches!(
                self.board.tickets[index].phase,
                Phase::Review { running: true, .. }
            ) {
                self.review_ended(index, Report::new(End::Interrupted, None), end)?;
            }
        }
        let why = "it was interrupted".to_string();
        self.plan_ended(PlanOutcome::Failed { why }, None, end)
    }

    /// Whether its agent can go on with a session after a break.
    fn survives_restart(&self, index: usize) -> bool {
        self.agent(index).is_some_and(|it| it.survives_restart())
    }

    fn agent(&self, index: usize) -> Option<&Arc<dyn Executor>> {
        self.crew.who_is(self.board.executor_of(index), &self.board)
    }

    fn next_after_interruption(&self, index: usize) -> Next {
        let brief = &self.board.tickets[index].brief;
        if !matches!(brief, Next::Decide { .. }) && self.last_act(index).is_none() {
            // It may never have got to read what it was told, so say it again.
            brief.clone()
        } else if self.survives_restart(index) {
            Next::Continue {
                message: prompts::interrupted(),
                base: None,
                tree: None,
            }
        } else {
            Next::Fresh { hint: None }
        }
    }

    // ---- starting things ----

    fn spawn(&self, work: impl Future<Output = Message> + Send + 'static) -> JoinHandle<()> {
        let sender = self.sender.clone();
        let lock = self.lock.clone();
        tokio::spawn(async move {
            // Fails only if the engine is gone, and then nobody needs to know.
            let _ = sender.send(work.await);
            drop(lock);
        })
    }

    fn start_what_can_start(&mut self, now: u64) -> io::Result<()> {
        self.start_planning()?;
        if !matches!(self.board.mode, Mode::Running | Mode::Draining) {
            return Ok(());
        }
        self.reopen_what_missed_a_message()?;
        // Integrate first: it frees files and unlocks tickets for everyone.
        if self.merging.is_none() {
            let ready = |index: usize, phase: &Phase| {
                matches!(phase, Phase::Verified { .. }) && self.can_be_judged(index)
            };
            if let Some(index) = next_in_line(&self.board, ready) {
                self.start_merge(index);
            }
        }
        while !self.free_slots.is_empty() {
            let ready =
                |index: usize, phase: &Phase| *phase == Phase::Claimed && self.can_be_judged(index);
            let Some(index) = next_in_line(&self.board, ready) else {
                break;
            };
            self.start_checks(index)?;
        }
        let most = self.board.workers.min(self.crew.max_workers());
        let workers = room(&self.board, most).agents;
        for start in turns_to_start(&self.board, workers, now) {
            if self.is_free(start.ticket) {
                if let Some(i) = start.route {
                    let executor = self.board.spec.executors()[i].to_owned();
                    let ticket = self.board.ticket_spec(start.ticket).id.clone();
                    self.record(Event::Routed { ticket, executor })?;
                }
                if matches!(self.board.tickets[start.ticket].phase, Phase::Review { .. }) {
                    self.start_review(start)?;
                } else {
                    self.start_turn(start)?;
                }
            }
        }
        Ok(())
    }

    /// Whether something new may begin on a ticket.
    fn is_free(&self, index: usize) -> bool {
        !self.is_judged(index) && !self.resting.contains(&index)
    }

    /// What it relies on has to be there first.
    fn can_be_judged(&self, index: usize) -> bool {
        self.board.tickets[index].can_be_judged() && self.is_free(index)
    }

    /// Whether a check or a merge reads the ticket's directory right now, perhaps
    /// for a result that nobody wants any more. They are not cut off: git would
    /// leave locks behind, and those cannot be told from the ones in use.
    fn is_judged(&self, index: usize) -> bool {
        let merging = self.merging.as_ref().map(|(ticket, _)| *ticket);
        self.checking.contains_key(&index) || merging == Some(index)
    }

    /// What the user said counts more than work that was handed in without it.
    fn reopen_what_missed_a_message(&mut self) -> io::Result<()> {
        for index in 0..self.board.tickets.len() {
            let ticket = &self.board.tickets[index];
            let handed_in = matches!(
                ticket.phase,
                Phase::Claimed | Phase::Review { running: false, .. } | Phase::Verified { .. }
            );
            if handed_in && ticket.missed_a_word() && self.is_free(index) {
                let step = self.board.current_step(index);
                let message = prompts::reopened();
                self.record(Event::Reopened { step, message })?;
            }
        }
        Ok(())
    }

    /// Planning only reads, so it also happens before a goal starts and while it
    /// is paused.
    fn start_planning(&mut self) -> io::Result<()> {
        let request = self.board.request.clone();
        let Some(request) = request.filter(|request| request.state == Planning::Waiting) else {
            return Ok(());
        };
        let spent = self.board.spent_usd() + self.board.reserved_usd();
        let left = self
            .board
            .budget_usd
            .map_or(f64::INFINITY, |all| all - spent);
        let mut cap_usd = planner::ceiling(&self.board).min(left).max(0.0);
        if let Some(lead) = self.board.allocations(now_ms()).first() {
            if self.board.planning_workers() == 0 {
                return Ok(());
            }
            cap_usd = cap_usd.min(lead.remaining_usd);
            if lead.resting_until.is_some() {
                cap_usd = 0.0;
            }
        }
        let deadline = planner::deadline(&self.board);
        let job = planner::Job::new(
            &self.store,
            self.hub.clone(),
            self.checks.clone(),
            self.crew.usual.clone(),
            &self.board,
            &request,
            cap_usd,
            deadline,
        );
        self.record(Event::PlanStarted {
            session: job.session.clone(),
            deadline,
            reserved_usd: cap_usd,
        })?;
        if cap_usd == 0.0 {
            let why = if self.board.spec.limits.quotas.is_empty() {
                "nothing is left of the limit for this goal"
            } else {
                "The planner has no available budget or is rate limited. Check the allocation and retry."
            }.to_string();
            return self.plan_ended(PlanOutcome::Failed { why }, Some(Bill::default()), now_ms());
        }
        let (stop, stopped) = watch::channel(false);
        let task = self.spawn(async move { Message::Planned(job.run(stopped).await) });
        self.planning = Some(Run { stop, task });
        Ok(())
    }

    fn job(&self, index: usize) -> Job {
        Job {
            ticket: index,
            step: self.board.current_step(index),
            visit: self.board.visit(index),
        }
    }

    fn start_turn(&mut self, start: Start) -> io::Result<()> {
        let index = start.ticket;
        let step = self.board.next_step(index);
        let ticket = &self.board.tickets[index];
        let spec = self.board.ticket_spec(index);
        let Phase::Queued(next) = &ticket.phase else {
            return Err(failed("only queued tickets can start"));
        };
        let fresh = matches!(next, Next::Fresh { .. });
        if self.is_judged(index) && !fresh {
            return Ok(());
        }
        let Some(executor) = self.agent(index).cloned() else {
            // The user has just given it to another kind of agent. Whether that one is
            // here, and whether its cage holds, is found out before work begins.
            let name = self.board.executor_of(index);
            return self.pause_because(format!(
                "'{}' is for {name}, which was not part of this goal when it started. Resume, \
                 and it is made ready first",
                spec.id
            ));
        };
        let files = match next {
            Next::Fresh { .. } => Files::New(self.board.head.clone()),
            Next::Continue {
                base: Some(base),
                tree: Some(tree),
                ..
            } => Files::Move {
                tree: tree.clone(),
                onto: base.clone(),
            },
            _ => Files::Keep,
        };
        let (base, session, input) = match next {
            Next::Fresh { hint } => (
                self.board.head.clone(),
                uuid::Uuid::new_v4().to_string(),
                Input::Start(prompts::start(&self.board, index, hint.as_deref())),
            ),
            Next::Continue { message, base, .. } => (
                base.clone().unwrap_or_else(|| ticket.base.clone()),
                ticket.session.clone(),
                Input::Continue(prompts::go_on(&self.board, index, message)),
            ),
            Next::Decide {
                call,
                allowed,
                note,
            } => (
                ticket.base.clone(),
                ticket.session.clone(),
                Input::Decide {
                    call: call.clone(),
                    allowed: *allowed,
                    note: note.clone(),
                },
            ),
        };
        // An answer continues the same try, so the time already used counts. A
        // minute is left in any case, or the answer would come for nothing.
        let limit = self.board.spec.ticket_timeout_ms(spec);
        let used = match input {
            Input::Decide { .. } => ticket.worked_ms,
            _ => 0,
        };
        let deadline = now_ms() + limit.saturating_sub(used).max(limit.min(60_000));
        let records = self.store.records(&step.ticket, step.attempt);
        mail::clear(&records);

        let dir = self.store.tree(&step.ticket, step.attempt);
        let turn = Turn {
            step: step.clone(),
            round: ticket.failures + 1,
            dir: dir.clone(),
            session: session.clone(),
            input,
            instructions: spec.instructions.clone(),
            model: self.board.spec.model_of(spec),
            mandate: spec.mandate.clone(),
            protected: self.board.spec.protected.clone(),
            local_ports: self.board.spec.agents_use_ports(),
            own_ports: spec.opens_ports(),
            cap_usd: start.cap_usd,
            deadline,
            records,
            running: self.store.running(),
            environment: self.hub.environment(&dir),
            schema: None,
        };
        let old = (fresh && step.attempt > 1 && !self.is_judged(index))
            .then(|| self.store.tree(&step.ticket, step.attempt - 1));
        let (stop, stopped) = watch::channel(false);
        let work = work(
            self.guard.clone(),
            self.hub.clone(),
            self.checks.clone(),
            // Whoever goes on has had its work judged already.
            match fresh {
                true => [self.board.needs(index), self.board.needs_of_services()].concat(),
                false => Vec::new(),
            },
            executor,
            turn,
            files,
            base.clone(),
            self.board.scope(index).clone(),
            stopped,
        );
        self.record(Event::TurnStarted {
            step,
            base,
            session,
            deadline,
            reserved_usd: start.cap_usd,
        })?;
        let job = self.job(index);
        let task = self.spawn(async move {
            if let Some(old) = old {
                remove_tree(old).await;
            }
            Message::Turn(job, work.await)
        });
        self.turns.insert(index, Run { stop, task });
        Ok(())
    }

    fn start_checks(&mut self, index: usize) -> io::Result<()> {
        let Some(slot) = self.free_slots.pop() else {
            return Ok(());
        };
        let job = self.job(index);
        let step = &job.step;
        let spec = self.board.ticket_spec(index);
        let check = CheckJob {
            supervise: self.board.spec.supervise,
            hub: self.hub.clone(),
            runner: self.checks.clone(),
            dir: self.store.tree(&step.ticket, step.attempt),
            base: self.board.tickets[index].base.clone(),
            onto: (!self.board.began_without(index).is_empty()).then(|| self.board.head.clone()),
            scope: self.board.scope(index).clone(),
            checks: spec.checks.clone(),
            allow_no_changes: spec.allow_no_changes,
            slot: format!("slot-{slot}"),
            log: beside(
                &self.store.records(&step.ticket, step.attempt),
                &format!("{}.check", step.turn),
            ),
            message: commit_message(&self.board, index, step),
        };
        let guard = self.guard.clone();
        let task_context = self.board.ticket_spec(index).instructions.clone();
        let task = self.spawn(async move {
            let mut result = check.run().await;
            if let Ok(value) = &mut result {
                if let Err(reason) = handoff::checked(&guard, &task_context, value).await {
                    *value = Checked::Withheld(reason);
                }
            }
            Message::Checked(job, result)
        });
        self.checking.insert(index, (slot, task));
        Ok(())
    }

    fn start_merge(&mut self, index: usize) {
        let ticket = &self.board.tickets[index];
        let Phase::Verified { commit, onto } = ticket.phase.clone() else {
            return;
        };
        let job = self.job(index);
        let step = &job.step;
        let merge = MergeJob {
            supervise: self.board.spec.supervise,
            hub: self.hub.clone(),
            runner: self.checks.clone(),
            dir: self.store.tree(&step.ticket, step.attempt),
            base: onto.unwrap_or(ticket.base.clone()),
            head: self.board.head.clone(),
            commit,
            checks: self
                .board
                .spec
                .merged_checks(self.board.ticket_spec(index))
                .to_vec(),
            log: beside(
                &self.store.records(&step.ticket, step.attempt),
                &format!("{}.merge", step.turn),
            ),
            message: commit_message(&self.board, index, step),
        };
        let guard = self.guard.clone();
        let task_context = self.board.ticket_spec(index).instructions.clone();
        let task = self.spawn(async move {
            let mut result = merge.run().await;
            if let Ok(value) = &mut result {
                if let Err(reason) = handoff::merged(&guard, &task_context, value).await {
                    *value = Merged::Withheld(reason);
                }
            }
            Message::Merged(job, result)
        });
        self.merging = Some((index, task));
    }

    // ---- results ----

    /// What a task used is free again in any case. Its result counts only if the
    /// ticket is still where it was: a lease that was taken back stays taken back,
    /// whatever arrives later.
    fn receive(&mut self, message: Message) -> io::Result<()> {
        let counts = |board: &Board, job: &Job| board.visit(job.ticket) == job.visit;
        match message {
            Message::Turn(job, result) => {
                self.turns.remove(&job.ticket);
                match counts(&self.board, &job) {
                    true => self.turn_ended(job.ticket, result),
                    false => Ok(()),
                }
            }
            Message::Reviewed(job, report) => {
                self.turns.remove(&job.ticket);
                if !counts(&self.board, &job) {
                    return Err(failed("ticket changed while a review was running"));
                }
                self.review_ended(job.ticket, report, now_ms())
            }
            Message::Checked(job, result) => {
                if let Some((slot, _)) = self.checking.remove(&job.ticket) {
                    self.free_slots.push(slot);
                }
                match counts(&self.board, &job) {
                    true => self.checks_ended(job.ticket, job.step, result),
                    false => Ok(()),
                }
            }
            Message::Merged(job, result) => {
                self.merging = None;
                match counts(&self.board, &job) {
                    true => self.merge_ended(job.ticket, job.step, result),
                    false => Ok(()),
                }
            }
            Message::Planned(planned) => {
                self.planning = None;
                self.plan_ended(planned.outcome, Some(planned.bill), now_ms())
            }
        }
    }

    /// Use the ticket's existing try limit for interrupted runs too. Only
    /// a new refusal stops automatic retries, never a user pause or restart.
    fn last_interruption(&self, index: usize) -> bool {
        self.board.tickets[index].interruptions.saturating_add(1) >= self.board.spec.limits.tries
    }

    fn note_report(&mut self, index: usize, report: &Report) -> io::Result<()> {
        let limited = match &report.end {
            End::RateLimited { until, detail } => Some((*until, detail.as_str())),
            _ => None,
        };
        self.note_window(
            self.board.next_executor(index).to_owned(),
            report.window,
            limited,
        )
    }

    /// Explicit service refusals apply to authors and reviewers even in
    /// goals without per-provider quotas. A usage percentage alone is only
    /// considered when the user opted into allocation.
    fn note_window(
        &mut self,
        executor: String,
        window: Option<super::allocation::Window>,
        limited: Option<(Option<u64>, &str)>,
    ) -> io::Result<()> {
        let now = now_ms();
        let window = window.filter(|w| w.until > now && !self.board.spec.limits.quotas.is_empty());
        if let Some(window) = window {
            self.record(Event::Availability {
                executor: executor.clone(),
                window,
            })?;
        }
        let full = window.filter(|w| w.percent_left <= 0.0).map(|w| w.until);
        // An explicit rate limit may omit its reset time or refer to a
        // shorter window than the already exhausted weekly allowance.
        let reset = limited.and_then(|(until, _)| until).filter(|t| *t > now);
        if let Some(until) = reset
            .max(full)
            .or_else(|| limited.map(|_| now + DEFAULT_PAUSE_MS))
        {
            self.record(Event::UsageLimit {
                executor: Some(executor),
                until,
                reason: limited
                    .map(|(_, reason)| reason)
                    .filter(|reason| !reason.trim().is_empty())
                    .unwrap_or(USAGE_LIMIT)
                    .into(),
            })?;
        }
        Ok(())
    }

    /// Does nothing if nobody was planning.
    fn plan_ended(
        &mut self,
        mut outcome: PlanOutcome,
        bill: Option<Bill>,
        end: u64,
    ) -> io::Result<()> {
        let state = self.board.request.as_ref().map(|request| &request.state);
        let Some(&Planning::Busy {
            since,
            deadline,
            reserved_usd,
        }) = state
        else {
            return Ok(());
        };
        if let PlanOutcome::Ready { edit, .. } = &outcome {
            if let Err(why) = self.board.with(edit) {
                let why = format!("the tickets changed while it was planned: {why}");
                outcome = PlanOutcome::Failed { why };
            }
        }
        let bill = bill.unwrap_or_else(|| Bill {
            usd: reserved_usd * share_of_time(since, deadline, end),
            estimated: true,
            ..Bill::default()
        });
        self.note_window(
            self.board.spec.executor.clone(),
            bill.window,
            bill.limited.map(|until| (until, USAGE_LIMIT)),
        )?;
        self.record(Event::PlanEnded {
            outcome,
            session_usd: bill.usd,
            estimated: bill.estimated,
        })
    }

    /// Something of ours is broken, not a ticket. Trying the next ticket would
    /// fail the same way, so stop and say what it is.
    fn pause_because(&mut self, reason: String) -> io::Result<()> {
        if self.board.mode != Mode::Stopped {
            self.record(Event::Mode {
                mode: Mode::Paused,
                reason: Some(reason),
                command: None,
            })?;
            self.interrupt_agents();
        }
        Ok(())
    }

    fn turn_ended(&mut self, index: usize, result: io::Result<Worked>) -> io::Result<()> {
        let now = now_ms();
        let Worked { report, leftovers } = match result {
            Ok(worked) => worked,
            Err(error) => {
                // No directory, no work. Never fall back to the user's project.
                let report = Report::new(End::Interrupted, Some(0.0));
                let next = Next::Fresh { hint: None };
                let why = format!("No working directory: {error}");
                let outcome = TurnOutcome::Interrupted { next, why };
                self.close_turn(index, &report, outcome, now)?;
                return self.pause_because(format!("no working directory: {error}"));
            }
        };
        let mut pause = None;
        let outcome = match &report.end {
            End::Claimed { summary } => {
                let step = self.board.current_step(index);
                let dir = self.store.tree(&step.ticket, step.attempt);
                TurnOutcome::Claimed {
                    summary: summary.clone(),
                    remarks: Remarks::read(summary, &dir),
                }
            }
            End::Asked(ask) => TurnOutcome::Asked { ask: ask.clone() },
            End::Interrupted => TurnOutcome::Interrupted {
                next: self.next_after_interruption(index),
                why: String::new(),
            },
            End::SessionLost => TurnOutcome::Interrupted {
                next: Next::Fresh {
                    hint: Some(prompts::gave_out("its session was lost", &leftovers)),
                },
                why: "Its session was lost, so a new agent takes over.".to_string(),
            },
            End::RateLimited { detail, .. } => TurnOutcome::Interrupted {
                next: self.next_after_interruption(index),
                why: detail.clone(),
            },
            End::NotReady { detail } => {
                pause = Some(detail.clone());
                TurnOutcome::Interrupted {
                    next: Next::Fresh { hint: None },
                    why: detail.clone(),
                }
            }
            End::Failed {
                cause: Cause::ContextBlocked,
                detail,
            } => TurnOutcome::Failed {
                failure: handoff::failure(detail.clone()),
            },
            End::Failed { cause, detail } => {
                let spent =
                    self.board.tickets[index].earlier_usd + self.cost(index, &report, now).0;
                let out_of_money = *cause == Cause::OverBudget;
                // Whoever only ran out of money goes on best where it stopped.
                let cut_off = out_of_money && self.survives_restart(index);
                let lesson = Lesson {
                    cause: *cause,
                    detail: detail.clone(),
                    message: match cut_off {
                        true => prompts::more_money(),
                        false => prompts::gave_out(cause.describe(), &leftovers),
                    },
                    same_session: cut_off,
                    base: None,
                    tree: None,
                    pointless: (*cause == Cause::NoProgram)
                        .then_some("agents cannot install programs"),
                };
                let mut failure = after_failure(&self.board, index, spent, lesson);
                if *cause == Cause::NoProgram {
                    // Nobody has read what the agent was to be told.
                    failure.next.clone_from(&self.board.tickets[index].brief);
                }
                // It had only a share, because the goal has little money left. The
                // ticket itself may cost more, so it did nothing wrong.
                match out_of_money && may_cost_more(&self.board, index, spent) {
                    true => TurnOutcome::Interrupted {
                        next: failure.next,
                        why: "It used up its share of what the goal has left, and goes on as soon \
                              as there is money again."
                            .to_string(),
                    },
                    false => TurnOutcome::Failed { failure },
                }
            }
        };
        self.close_turn(index, &report, outcome, now)?;
        match pause {
            Some(reason) => self.pause_because(reason),
            None => Ok(()),
        }
    }

    /// Session cost after this turn, and whether it is a guess because the agent
    /// was killed before it could report.
    fn cost(&self, index: usize, report: &Report, end: u64) -> (f64, bool) {
        let ticket = &self.board.tickets[index];
        match report.session_usd {
            Some(usd) => (
                usd.max(ticket.session_usd),
                super::vendors::chat::estimated(self.board.executor_of(index)),
            ),
            None => {
                let share = share_of_time(ticket.turn_started, ticket.deadline, end);
                (ticket.session_usd + ticket.reserved_usd * share, true)
            }
        }
    }

    fn close_turn(
        &mut self,
        index: usize,
        report: &Report,
        mut outcome: TurnOutcome,
        end: u64,
    ) -> io::Result<()> {
        self.note_report(index, report)?;
        let (session_usd, estimated) = self.cost(index, report, end);
        let got_through = matches!(
            report.end,
            End::Claimed { .. } | End::Asked(_) | End::Failed { .. }
        );
        self.note_what_was_read(index, got_through)?;
        // A queued ticket without money would wait forever without saying why.
        let spent = self.board.tickets[index].earlier_usd + session_usd;
        let broke = self.board.ticket_ceiling(index) - spent <= 0.0;
        if broke && matches!(outcome, TurnOutcome::Interrupted { .. }) {
            let lesson = Lesson {
                cause: Cause::OverBudget,
                detail: "Interrupted with its budget used up.".to_string(),
                message: prompts::more_money(),
                same_session: self.survives_restart(index),
                base: None,
                tree: None,
                pointless: None,
            };
            outcome = TurnOutcome::Failed {
                failure: after_failure(&self.board, index, spent, lesson),
            };
        } else if matches!(report.end, End::RateLimited { .. }) && self.last_interruption(index) {
            if let TurnOutcome::Interrupted { next, .. } = outcome {
                outcome = TurnOutcome::Failed {
                    failure: super::journal::Failure {
                        cause: Cause::Crashed,
                        detail: format!("{}: {RETRY_LIMIT}", self.board.executor_of(index)),
                        next,
                        gave_up: true,
                    },
                };
            }
        }
        // Do this after accounting, before the claim, tool request or
        // messages can reach the board. A retry starts with a fresh session.
        let models = if self.board.spec.supervise {
            report.models.clone()
        } else {
            Default::default()
        };
        if super::models::ModelCheck::assess(&self.board.spec, index, false, &models)
            .is_some_and(|model| model.mismatch)
        {
            outcome = TurnOutcome::Failed {
                failure: super::journal::Failure {
                    cause: Cause::ModelMismatch,
                    detail: "Check the author's model settings before restarting this ticket."
                        .into(),
                    next: Next::Fresh { hint: None },
                    gave_up: true,
                },
            };
        }
        self.record(Event::TurnEnded {
            step: self.board.current_step(index),
            models,
            outcome,
            session_usd,
            estimated,
        })
    }

    fn checks_ended(
        &mut self,
        index: usize,
        step: Step,
        result: io::Result<Checked>,
    ) -> io::Result<()> {
        let result = match result {
            Ok(result) => result,
            Err(error) => return self.pause_because(format!("could not run checks: {error}")),
        };
        let mut lesson = Lesson {
            cause: Cause::ChecksFailed,
            detail: String::new(),
            message: String::new(),
            same_session: true,
            base: None,
            tree: None,
            pointless: None,
        };
        let evidence = match result {
            Checked::Withheld(reason) => {
                return self.record(Event::Checked {
                    step,
                    outcome: CheckOutcome::Failed {
                        failure: handoff::failure(reason.description(false).into()),
                    },
                    evidence: Evidence::default(),
                })
            }
            Checked::Passed {
                commit,
                onto,
                evidence,
            } => {
                if self.board.spec.reviewer.is_some() && self.board.ticket_money_left(index) <= 0.0
                {
                    lesson.cause = Cause::ReviewIncomplete;
                    lesson.detail = "No ticket budget left to review the checked changes.".into();
                    lesson.message = lesson.detail.clone();
                    evidence
                } else {
                    return self.record(Event::Checked {
                        step,
                        outcome: CheckOutcome::Passed { commit, onto },
                        evidence,
                    });
                }
            }
            Checked::Conflict {
                files,
                diff,
                evidence,
            } => {
                lesson.cause = Cause::Conflict;
                lesson.detail = files.join("\n");
                lesson.message = prompts::conflict(&files, &diff);
                lesson.same_session = false;
                evidence
            }
            Checked::Unreadable(detail) => {
                lesson.cause = Cause::OutOfScope;
                lesson.message = prompts::unreadable(&detail);
                lesson.detail = detail;
                Evidence::default()
            }
            Checked::OutOfScope(files, evidence) => {
                lesson.cause = Cause::OutOfScope;
                lesson.detail = files.join("\n");
                lesson.message = prompts::out_of_scope(&files, &self.board.scope(index).describe());
                evidence
            }
            Checked::Nothing(evidence) => {
                lesson.cause = Cause::NoChanges;
                lesson.message = prompts::no_changes(&evidence.restored);
                // It was asked for the reason the first time.
                let ticket = &self.board.tickets[index];
                let before = ticket.last_failure.as_ref().map(|failure| failure.cause);
                let twice = ticket.failures > 0 && before == Some(Cause::NoChanges);
                lesson.pointless = twice.then_some(NOTHING_NEW);
                evidence
            }
            Checked::Failed(evidence, moved) => {
                let output = describe_failures(&evidence.checks, 8_000);
                lesson.message = match &moved {
                    Some(_) => {
                        let others = self.board.began_without(index);
                        let title = |other: &usize| self.board.ticket_spec(*other).title.as_str();
                        let others: Vec<&str> = others.iter().map(title).collect();
                        prompts::checks_failed_with(&others, &output)
                    }
                    None => prompts::checks_failed(&output, &evidence.restored),
                };
                let ticket = &self.board.tickets[index];
                let blind = see_nothing(&evidence.checks);
                if blind {
                    lesson.message.push_str(prompts::CHECKS_SEE_NOTHING);
                }
                if let Some(Moved { onto, tree }) = moved {
                    (lesson.base, lesson.tree) = (Some(onto), Some(tree));
                }
                lesson.detail = output;
                // The same files fail the same checks. Its agent has said why it
                // changed nothing, and that is worth more to the user than to
                // hear it from the agent once more.
                let same = ticket.evidence.failed == evidence.failed;
                let twice = ticket.failures > 0 && see_nothing(&ticket.evidence.checks);
                lesson.pointless = match (same, blind && twice) {
                    (true, _) => Some(NOTHING_NEW),
                    (_, true) => Some(
                        "the checks said word for word the same as without its change, twice \
                         now. Perhaps they cannot work here",
                    ),
                    _ => None,
                };
                evidence
            }
        };
        let spent = self.board.tickets[index].spent_usd();
        self.record(Event::Checked {
            step,
            outcome: CheckOutcome::Failed {
                failure: after_failure(&self.board, index, spent, lesson),
            },
            evidence,
        })
    }

    fn merge_ended(
        &mut self,
        index: usize,
        step: Step,
        result: io::Result<Merged>,
    ) -> io::Result<()> {
        let result = match result {
            Ok(result) => result,
            Err(error) => return self.pause_because(format!("could not integrate: {error}")),
        };
        let (lesson, checks) = match result {
            Merged::Withheld(reason) => {
                return self.record(Event::Merged {
                    step,
                    outcome: MergeOutcome::Failed {
                        failure: handoff::failure(reason.description(false).into()),
                    },
                    checks: Vec::new(),
                })
            }
            Merged::Integrated(commit, checks) => {
                let ticket = &self.board.tickets[index];
                if ticket.missed_a_word() || ticket.held {
                    // The user was quicker. Integrating cannot be taken back, so
                    // it waits and is merged anew when it is due.
                    return Ok(());
                }
                let tree = self.store.tree(&step.ticket, step.attempt);
                let outcome = MergeOutcome::Integrated {
                    commit: commit.clone(),
                };
                self.record(Event::Merged {
                    step,
                    outcome,
                    checks,
                })?;
                self.hub.show_integration(&commit)?;
                // The directory is only in the way now.
                tokio::spawn(remove_tree(tree));
                return Ok(());
            }
            Merged::Conflict { files, diff } => (
                Lesson {
                    cause: Cause::Conflict,
                    detail: files.join("\n"),
                    message: prompts::conflict(&files, &diff),
                    same_session: false,
                    base: None,
                    tree: None,
                    pointless: None,
                },
                Vec::new(),
            ),
            Merged::Broken {
                checks,
                moved,
                diff,
            } => {
                let output = describe_failures(&checks, 8_000);
                let message = if moved {
                    prompts::broken_together(&output)
                } else {
                    prompts::gave_out(Cause::BrokenTogether.describe(), &diff)
                };
                (
                    Lesson {
                        cause: Cause::BrokenTogether,
                        detail: output,
                        message,
                        same_session: moved,
                        base: moved.then(|| self.board.head.clone()),
                        tree: None,
                        pointless: None,
                    },
                    checks,
                )
            }
        };
        let spent = self.board.tickets[index].spent_usd();
        self.record(Event::Merged {
            step,
            outcome: MergeOutcome::Failed {
                failure: after_failure(&self.board, index, spent, lesson),
            },
            checks,
        })
    }
}

impl Drop for Engine {
    /// Whoever drops the engine expects its agents to be gone as well.
    fn drop(&mut self) {
        let agents = self.turns.values().chain(&self.planning);
        let checking = self.checking.values().map(|(_, task)| task);
        let merging = self.merging.iter().map(|(_, task)| task);
        for task in agents.map(|run| &run.task).chain(checking).chain(merging) {
            task.abort();
        }
    }
}

/// Costs grow with time, so an agent that cannot say what it cost is assumed to
/// have used as much of its ceiling as of its time.
pub(super) fn share_of_time(start: u64, deadline: u64, end: u64) -> f64 {
    let used = end.saturating_sub(start) as f64;
    let all = deadline.saturating_sub(start).max(1) as f64;
    (used / all).clamp(0.0, 1.0)
}

fn commit_message(board: &Board, index: usize, step: &Step) -> String {
    format!(
        "{}\n\nAixlarity-Goal: {}\nAixlarity-Ticket: {}\nAixlarity-Attempt: {}.{}\n",
        board.ticket_spec(index).title,
        board.goal,
        step.ticket,
        step.attempt,
        step.turn
    )
}

/// What an agent's directory needs before the turn begins.
enum Files {
    Keep,
    /// A new one that holds this commit.
    New(String),
    /// The agent's work so far, on top of newer integrated work. It happens now
    /// and not when that is decided: until the turn is in the journal, the files
    /// have to be what the journal says they are.
    Move {
        tree: String,
        onto: String,
    },
}

/// Prepare the directory if needed, let the agent work, and keep the time. An
/// agent does not even begin if one of `needs` is not here.
#[allow(clippy::too_many_arguments)]
async fn work(
    guard: Guard,
    hub: Hub,
    runner: Arc<CheckRunner>,
    needs: Vec<(String, Need)>,
    executor: Arc<dyn Executor>,
    turn: Turn,
    files: Files,
    base: String,
    scope: Scope,
    mut stop: watch::Receiver<bool>,
) -> io::Result<Worked> {
    match files {
        Files::Keep => {}
        Files::New(commit) => {
            let trees = turn.dir.parent().unwrap_or(&turn.dir);
            fs::create_dir_all(trees)?;
            disk::has_room(trees).await?;
            hub.make_tree(&turn.dir, &commit).await?;
        }
        Files::Move { tree, onto } => {
            hub.fill_tree(&turn.dir, &tree, &onto).await?;
            hub.clean_tree(&turn.dir, &[], false).await?;
        }
    }
    if let Some(folder) = turn.records.parent() {
        fs::create_dir_all(folder)?;
    }
    let dir = turn.dir.clone();
    let missing = runner.what_is_missing(&dir, &needs).await;
    if !missing.is_empty() {
        let end = End::Failed {
            cause: Cause::NoProgram,
            detail: format!(
                "{}\nNo agent was started. Install it, or change the check.",
                missing.join("\n")
            ),
        };
        let report = Report::new(end, Some(0.0));
        return Ok(with_leftovers(&hub, &dir, &base, &scope, report).await);
    }
    let report = run_in_time(&guard, Source::Worker, executor.as_ref(), turn, &mut stop).await;
    Ok(with_leftovers(&hub, &dir, &base, &scope, report).await)
}

/// Let an agent work until it is done, its time is over, or `stop` says so.
pub(super) async fn run_in_time(
    guard: &Guard,
    source: Source,
    executor: &dyn Executor,
    turn: Turn,
    stop: &mut watch::Receiver<bool>,
) -> Report {
    let time = Duration::from_millis(turn.deadline.saturating_sub(now_ms()));
    let (tell, told) = watch::channel(false);
    let instructions = turn.instructions.clone();
    let mut running = executor.run_turn(turn, told);
    let end = tokio::select! {
        report = &mut running => return handoff::screen(guard, source, &instructions, report).await,
        _ = tokio::time::sleep(time) => End::Failed {
            cause: Cause::TimedOut,
            detail: String::new(),
        },
        // An error means the engine is gone; stopping is right then, too.
        _ = told_to_stop(stop) => End::Interrupted,
    };
    // Its time is over, so the answer no longer counts. Its cost still does.
    let _ = tell.send(true);
    let session_usd = tokio::time::timeout(GRACE, &mut running)
        .await
        .ok()
        .and_then(|report| report.session_usd);
    Report::new(end, session_usd)
}

async fn with_leftovers(
    hub: &Hub,
    dir: &std::path::Path,
    base: &str,
    scope: &Scope,
    report: Report,
) -> Worked {
    let useful = matches!(report.end, End::Failed { .. } | End::SessionLost)
        && !matches!(
            report.end,
            End::Failed {
                cause: Cause::ContextBlocked,
                ..
            }
        );
    let mut leftovers = String::new();
    if useful {
        if let Ok(proposal) = hub.collect(dir, base, scope).await {
            leftovers = hub
                .diff(base, &proposal.tree, DIFF_FOR_AGENT)
                .await
                .unwrap_or_default();
        }
    }
    if let Err(reason) = crate::oversight::context::scan(&leftovers) {
        return Worked {
            report: Report {
                end: End::withheld(reason),
                ..report
            },
            leftovers: String::new(),
        };
    }
    Worked { report, leftovers }
}

struct CheckJob {
    supervise: bool,
    hub: Hub,
    runner: Arc<CheckRunner>,
    dir: PathBuf,
    base: String,
    /// The newest integrated work, if the files lack something the ticket relies
    /// on. Alone it could not pass.
    onto: Option<String>,
    scope: Scope,
    checks: Vec<Check>,
    allow_no_changes: bool,
    slot: String,
    log: PathBuf,
    message: String,
}

impl CheckJob {
    async fn run(self) -> io::Result<Checked> {
        let proposal = match self.hub.collect(&self.dir, &self.base, &self.scope).await {
            Ok(proposal) => proposal,
            Err(error) if is_our_fault(&error) => return Err(error),
            Err(error) => return Ok(Checked::Unreadable(error.to_string())),
        };
        let mut evidence = Evidence {
            audit: None,
            files: proposal.files,
            restored: proposal.restored,
            ignored: proposal.ignored,
            checks: Vec::new(),
            failed: None,
        };
        if !proposal.out_of_scope.is_empty() {
            let mut undo = proposal.out_of_scope.clone();
            undo.extend(evidence.restored.iter().cloned());
            self.hub.put_back(&self.dir, &self.base, &undo).await?;
            return Ok(Checked::OutOfScope(proposal.out_of_scope, evidence));
        }
        if evidence.files.is_empty() && !self.allow_no_changes {
            let restored = &evidence.restored;
            self.hub.put_back(&self.dir, &self.base, restored).await?;
            return Ok(Checked::Nothing(evidence));
        }
        let mut tree = proposal.tree;
        let mut commit = self
            .hub
            .commit(&tree, Some(&self.base), &self.message)
            .await?;
        if let Some(onto) = &self.onto {
            tree = match self.hub.merge(&self.base, onto, &commit).await? {
                Merge::Clean { tree } => tree,
                Merge::Conflict { files } => {
                    let diff = self.hub.diff(&self.base, &commit, DIFF_FOR_AGENT);
                    return Ok(Checked::Conflict {
                        files,
                        diff: diff.await?,
                        evidence,
                    });
                }
            };
            commit = self.hub.commit(&tree, Some(onto), &self.message).await?;
        }
        let base = self.onto.as_ref().unwrap_or(&self.base);
        if !evidence.files.is_empty() {
            if let Some(reason) = handoff::additions(&self.hub, base, &commit).await? {
                return Ok(Checked::Withheld(reason));
            }
        }
        if self.supervise {
            evidence.audit = Some(
                crate::oversight::project::candidate(&self.hub, base, &commit, &evidence.restored)
                    .await?,
            );
        }
        evidence.checks = self
            .runner
            .run(&self.slot, &tree, &commit, &self.checks, &self.log)
            .await?;
        if evidence.checks.iter().all(|check| check.passed) {
            return Ok(Checked::Passed {
                commit,
                onto: self.onto,
                evidence,
            });
        }
        evidence.failed = Some(tree.clone());
        let without = self.onto.as_ref().unwrap_or(&self.base);
        let compared = self.runner.compare(
            &self.slot,
            without,
            &self.checks,
            &mut evidence.checks,
            &self.log,
        );
        compared.await?;
        let moved = self.onto.map(|onto| Moved { onto, tree });
        if moved.is_none() {
            let restored = &evidence.restored;
            self.hub.put_back(&self.dir, &self.base, restored).await?;
        }
        Ok(Checked::Failed(evidence, moved))
    }
}

/// Reading an agent's files can fail because of what it left there, or because
/// something is wrong with this computer. Only the first is a failed try.
fn is_our_fault(error: &io::Error) -> bool {
    let text = error.to_string();
    [
        ".lock'",
        "No space left",
        "Disk quota",
        "Too many open files",
        "Cannot allocate memory",
        "unable to write",
    ]
    .iter()
    .any(|sign| text.contains(sign))
}

struct MergeJob {
    supervise: bool,
    hub: Hub,
    runner: Arc<CheckRunner>,
    dir: PathBuf,
    base: String,
    head: String,
    commit: String,
    checks: Vec<Check>,
    log: PathBuf,
    message: String,
}

impl MergeJob {
    async fn run(self) -> io::Result<Merged> {
        let merge = self.hub.merge(&self.base, &self.head, &self.commit);
        let tree = match merge.await? {
            Merge::Clean { tree } => tree,
            Merge::Conflict { files } => {
                let diff = self.hub.diff(&self.base, &self.commit, DIFF_FOR_AGENT);
                return Ok(Merged::Conflict {
                    files,
                    diff: diff.await?,
                });
            }
        };
        if self.supervise && self.base != self.head {
            // A textual merge can succeed while producing a third version
            // of a file. Consent covered both endpoints of the inspected
            // change. Disjoint work is fine, changed endpoints need review.
            let files = crate::oversight::project::changed_since_review(
                &self.hub,
                &self.base,
                &self.commit,
                &self.head,
                &tree,
            )
            .await?;
            if !files.is_empty() {
                let diff = self
                    .hub
                    .diff(&self.base, &self.commit, DIFF_FOR_AGENT)
                    .await?;
                return Ok(Merged::Conflict { files, diff });
            }
        }
        // A clean three-way merge can produce different bytes from the
        // proposal. Supervised merges already compare exact blob identities.
        if !self.supervise && self.base != self.head {
            if let Some(reason) = handoff::additions(&self.hub, &self.head, &tree).await? {
                return Ok(Merged::Withheld(reason));
            }
        }
        let commit = self
            .hub
            .commit(&tree, Some(&self.head), &self.message)
            .await?;
        let checks = self
            .runner
            .run("merge", &tree, &commit, &self.checks, &self.log)
            .await?;
        if checks.iter().all(|check| check.passed) {
            return Ok(Merged::Integrated(commit, checks));
        }
        // Give the author the newest code with its change in it.
        let move_files = async {
            self.hub.fill_tree(&self.dir, &tree, &self.head).await?;
            self.hub.clean_tree(&self.dir, &[], false).await
        };
        let moved = move_files.await.is_ok();
        let diff = self.hub.diff(&self.base, &self.commit, DIFF_FOR_AGENT);
        Ok(Merged::Broken {
            checks,
            moved,
            diff: diff.await?,
        })
    }
}

#[cfg(test)]
mod change_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod together_tests;
#[cfg(test)]
mod waste_tests;
