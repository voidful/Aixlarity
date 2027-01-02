//! Are many agents faster than one, for the same money?
//!
//! That cannot be answered by thinking, and most published numbers compare a team
//! with a cheaper single agent (docs/research/large-scale-agents.md, section 8). So
//! this does the same tasks with a single agent and with teams of different sizes:
//!
//! - Everybody may spend the same. What a team's planner costs is part of that, and
//!   so is the time it takes.
//! - Results are judged by tests that no agent has seen.
//! - Within one round all teams get the same plan, so that they differ in nothing
//!   but their size.
//! - Nobody answers questions. They are refused, and counted.
//! - What failed or was cut off is a result like any other.
//!
//! Every run is one line in `results.jsonl`, so an experiment can be cut off and go
//! on later. [`report`] reads nothing but these lines.

mod report;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::board::{Board, Planning};
use super::checks::CheckRunner;
use super::commands::Command;
use super::engine::Outcome;
use super::journal::{now_ms, Cause, CheckOutcome, Event, MergeOutcome, Mode, Record, TurnOutcome};
use super::launch::{most_workers, Kit};
use super::repo::{failed, Hub, Project};
use super::sandbox::Sandbox;
use super::scope::Scope;
use super::spec::{Check, GoalSpec, Limits, Mandate, TicketSpec, MAX_WORKERS};
use super::store::Store;
use super::view::{GoalView, NeedKind};
use super::{Goals, Start, Wish};
use crate::trust::TrustState;

pub use report::{report, report_tw};

const RESULTS: &str = "results.jsonl";
const CONDITIONS: &str = "conditions.json";
/// A result that is kept for whoever wants to know why a part of it is wrong.
const LONGEST_RESULT: usize = 4 << 20;

/// Agents that get no answer would ask again and again.
const NO_ANSWER: &str = "Nobody is there to answer questions. Find a way that needs no permission.";

fn three() -> usize {
    3
}

/// What to compare, as its author writes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Experiment {
    pub title: String,
    pub executor: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub planning_model: Option<String>,
    /// Sizes of the teams. The single agent without a plan is always there.
    pub agents: Vec<usize>,
    #[serde(default = "three")]
    pub rounds: usize,
    /// One run costs no more than this, whoever does it.
    pub run_usd: f64,
    /// All runs together.
    pub total_usd: f64,
    /// The most one ticket of a team may cost. Everybody at work has a part of it set
    /// aside, so if it is too much, the budget is not enough for the largest team.
    /// Not given: what the largest team can afford.
    #[serde(default)]
    pub ticket_usd: Option<f64>,
    /// One run takes no longer than this.
    pub run_minutes: f64,
    pub tasks: Vec<Task>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    /// Folder with the project as the agents find it, beside the experiment's file.
    pub project: PathBuf,
    /// What the planner is told, and the single agent as well.
    pub wish: String,
    /// What a pretended agent does when it is alone.
    #[serde(default)]
    pub alone: Option<String>,
    /// Instead of a plan. Nobody waits for it and it costs nothing.
    #[serde(default)]
    pub tickets: Vec<TicketSpec>,
    /// Decides for the single agent and for the merged work of a team whether to go
    /// on. Agents can run it themselves.
    pub check: Check,
    /// Folder with files that are added to the result before `judge` runs.
    pub hidden: PathBuf,
    /// Each stands for one part of the work.
    pub judge: Vec<Check>,
}

/// Who does it: one agent that gets the whole task, or a team with a plan.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    Alone,
    Team(usize),
}

impl std::fmt::Display for Arm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Alone => write!(f, "alone"),
            Self::Team(size) => write!(f, "team-{size}"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    Plan(Plan),
    Run(Run),
}

impl Line {
    pub fn is_run(&self) -> bool {
        matches!(self, Self::Run(_))
    }
}

/// Made once a round, for all teams.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Plan {
    pub task: String,
    pub round: usize,
    pub ms: u64,
    pub usd: f64,
    pub tickets: Vec<TicketSpec>,
    /// Why there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// Whoever did it says so, and the check that everybody can see passes.
    Done,
    /// Some tickets ran out of tries or money.
    Unfinished,
    OutOfTime,
    /// There was no plan to work on.
    NoPlan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    pub task: String,
    pub round: usize,
    pub arm: Arm,
    pub at: u64,
    /// From the wish to the last result, with the time for the plan.
    pub ms: u64,
    /// With the plan, although all teams of a round share one.
    pub usd: f64,
    /// Some agent was cut off before it could report its cost.
    #[serde(default)]
    pub estimated: bool,
    pub end: End,
    pub tickets: usize,
    pub integrated: usize,
    /// Of the hidden checks, which part of the work is fine.
    pub passed: Vec<String>,
    pub missed: Vec<String>,
    /// Commands that a person would have had to decide about.
    pub questions: usize,
    /// Tries that came to nothing, by reason.
    pub lost: BTreeMap<Cause, usize>,
    /// Waited for a limit of the service, so the time says nothing about the team.
    #[serde(default)]
    pub limited: bool,
    /// An agent came across the hidden tests, so its result proves nothing.
    #[serde(default)]
    pub peeked: bool,
}

impl Run {
    pub fn is_right(&self) -> bool {
        self.missed.is_empty() && !self.peeked
    }

    /// Between 0 and 1. What was copied from the hidden tests is worth nothing.
    pub fn share_right(&self) -> f64 {
        let all = self.passed.len() + self.missed.len();
        match self.peeked {
            true => 0.0,
            false => self.passed.len() as f64 / all.max(1) as f64,
        }
    }
}

/// An experiment, where it is, and where its results go.
pub struct Lab {
    pub experiment: Experiment,
    /// The folder of the experiment's file.
    pub home: PathBuf,
    /// Whether the user trusts that folder. The copies that agents work in have the
    /// same files, so they are as trusted as it is.
    pub trust: TrustState,
    pub config_home: PathBuf,
    pub out: PathBuf,
    pub kit: Kit,
    pub watched: bool,
}

/// How an experiment ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finish {
    Complete,
    /// The next run could cost more than what is left.
    OutOfMoney,
    Stopped,
}

impl Experiment {
    pub fn parse(json: &str) -> Result<Self, String> {
        let new: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let is_name = |id: &str| {
            let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            !id.is_empty() && id.chars().all(is_plain)
        };
        let mut names = HashSet::new();
        for task in &new.tasks {
            if !is_name(&task.id) || !names.insert(&task.id) {
                return Err(format!("'{}' is no good id for a task", task.id));
            }
            if task.judge.is_empty() {
                return Err(format!("nothing judges the task '{}'", task.id));
            }
        }
        if new.agents.iter().any(|n| !(1..=MAX_WORKERS).contains(n)) || new.rounds == 0 {
            return Err("a team has 1 to 100 agents, and there is at least one round".into());
        }
        // Or it would be a smaller team under a false name. Codex once did only eight
        // at once, and "16 agents" were eight in our first comparison.
        let most = most_workers(&new.executor);
        if let Some(size) = new.agents.iter().find(|&&size| size > most) {
            return Err(format!(
                "at most {most} agents of '{}' work at once, so there is no team of {size}",
                new.executor
            ));
        }
        if !(new.run_usd > 0.0 && new.run_minutes > 0.0) {
            return Err("run_usd and run_minutes must be more than 0".into());
        }
        Ok(new)
    }

    /// What one ticket of a team may cost. An agent begins with at least a quarter of
    /// it, so the largest team has to afford that.
    fn ticket_usd(&self) -> f64 {
        let largest = self.agents.iter().max().copied().unwrap_or(1);
        let affordable = 4.0 * self.run_usd / largest as f64;
        let usual = affordable.min(Limits::default().ticket_budget_usd);
        self.ticket_usd.unwrap_or(usual)
    }

    /// What has to stay as it is for results to be comparable. More rounds, more
    /// teams, and more money for all of them only add to what is there.
    fn conditions(&self) -> Self {
        Self {
            title: String::new(),
            agents: Vec::new(),
            rounds: 1,
            total_usd: 0.0,
            ticket_usd: Some(self.ticket_usd()),
            ..self.clone()
        }
    }

    /// Everything there is to do, in order. Who begins changes with every round, so
    /// that nobody always gets the hour in which the service is slow.
    pub fn runs(&self) -> Vec<(usize, &Task, Arm)> {
        let mut arms = vec![Arm::Alone];
        arms.extend(self.agents.iter().map(|&size| Arm::Team(size)));
        let mut runs = Vec::new();
        for round in 1..=self.rounds {
            let first = (round - 1) * arms.len() / self.rounds;
            for task in &self.tasks {
                let turned = arms[first..].iter().chain(&arms[..first]);
                runs.extend(turned.map(|&arm| (round, task, arm)));
            }
        }
        runs
    }
}

/// What was measured so far. The last line may be cut off.
pub fn results(out: &Path) -> io::Result<Vec<Line>> {
    let text = match fs::read_to_string(out.join(RESULTS)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let whole = text.rsplit_once('\n').map_or("", |(whole, _)| whole);
    let lines = whole.lines().map(serde_json::from_str);
    Ok(lines.collect::<Result<_, _>>()?)
}

/// All that was paid. A plan counts once here, however many teams used it.
pub fn spent(lines: &[Line]) -> f64 {
    let plan = |run: &Run| match run.arm {
        Arm::Alone => 0.0,
        Arm::Team(_) => plan_of(lines, &run.task, run.round).map_or(0.0, |plan| plan.usd),
    };
    let cost = |line: &Line| match line {
        Line::Plan(plan) => plan.usd,
        Line::Run(run) => run.usd - plan(run),
    };
    lines.iter().map(cost).sum()
}

fn plan_of<'a>(lines: &'a [Line], task: &str, round: usize) -> Option<&'a Plan> {
    lines.iter().find_map(|line| match line {
        Line::Plan(plan) if plan.task == task && plan.round == round => Some(plan),
        _ => None,
    })
}

impl Lab {
    /// Do what is missing. `stop` ends it at once; the run at work begins anew next
    /// time.
    pub async fn work(
        &self,
        say: &(dyn Fn(&str) + Sync),
        stop: impl Future<Output = ()>,
    ) -> io::Result<Finish> {
        tokio::pin!(stop);
        fs::create_dir_all(&self.out)?;
        self.compare_conditions()?;
        let work = async {
            let runs = self.experiment.runs();
            for (number, (round, task, arm)) in runs.iter().enumerate() {
                let mut lines = results(&self.out)?;
                let is_there = lines.iter().any(|line| match line {
                    Line::Run(run) => (&run.task, run.round, run.arm) == (&task.id, *round, *arm),
                    Line::Plan(_) => false,
                });
                if is_there {
                    continue;
                }
                if spent(&lines) + self.experiment.run_usd > self.experiment.total_usd {
                    return Ok(Finish::OutOfMoney);
                }
                let what = crate::local_format!("第 {}/{} 次", "{} of {}", number + 1, runs.len());
                if *arm != Arm::Alone && plan_of(&lines, &task.id, *round).is_none() {
                    say(&crate::local_format!(
                        "{what}，規劃 {} 的第 {round} 回合",
                        "{what}: {}, the plan for round {round}",
                        task.id
                    ));
                    let line = Line::Plan(self.plan(task, *round, say).await?);
                    self.write(&line)?;
                    lines.push(line);
                }
                say(&crate::local_format!(
                    "{what}，{}，組別 {arm}，第 {round} 回合",
                    "{what}: {}, {arm}, round {round}",
                    task.id
                ));
                let plan = plan_of(&lines, &task.id, *round);
                let run = self.run(task, *round, *arm, plan, say).await?;
                say(&report::one(&run));
                self.write(&Line::Run(run))?;
            }
            Ok(Finish::Complete)
        };
        let finish = tokio::select! {
            finish = work => finish,
            _ = &mut stop => Ok(Finish::Stopped),
        };
        match fs::remove_dir_all(self.place()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => finish,
        }
    }

    /// Results of another model or another task must not end up in the same table.
    fn compare_conditions(&self) -> io::Result<()> {
        let path = self.out.join(CONDITIONS);
        let now = self.experiment.conditions();
        if results(&self.out)?.is_empty() {
            return fs::write(path, serde_json::to_string_pretty(&now)?);
        }
        let before = fs::read_to_string(&path)
            .ok()
            .and_then(|json| serde_json::from_str::<Experiment>(&json).ok());
        if before.as_ref() == Some(&now) {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "{} has results that were made under other conditions, such as another model, budget, \
             or task. Choose another folder with --out.",
            self.out.display()
        )))
    }

    /// Where agents work: far from the hidden tests, so that nobody comes across them
    /// by looking around. Another experiment has another place.
    fn place(&self) -> PathBuf {
        let mut hash = DefaultHasher::new();
        self.out.hash(&mut hash);
        let name = format!("{:016x}", hash.finish());
        self.config_home.join("measure").join(name)
    }

    fn write(&self, line: &Line) -> io::Result<()> {
        let path = self.out.join(RESULTS);
        let mut file = fs::File::options().create(true).append(true).open(path)?;
        file.write_all((serde_json::to_string(line)? + "\n").as_bytes())?;
        file.sync_data()
    }

    /// A fresh copy of the task's project, and a place for what belongs to it.
    async fn copy(&self, task: &Task, name: &str) -> io::Result<Goals> {
        let source = fs::canonicalize(self.home.join(&task.project))?;
        let place = self.place().join(name);
        if place.exists() {
            fs::remove_dir_all(&place)?;
        }
        let folder = place.join(&task.id);
        copy_folder(&source, &folder)?;
        for line in ["init --quiet", "add --all", "commit --quiet -m Start"] {
            let mut git = tokio::process::Command::new("git");
            git.args([
                "-c",
                "user.name=measure",
                "-c",
                "user.email=measure@localhost",
            ]);
            git.args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath="]);
            let result = git.args(line.split(' ')).current_dir(&folder).output();
            let result = result.await?;
            if !result.status.success() {
                return Err(failed(String::from_utf8_lossy(&result.stderr)));
            }
        }
        Ok(Goals {
            project: Project::find(&folder).await?,
            trust: self.trust.clone(),
            state: fs::canonicalize(&place)?.join("state"),
            config_home: self.config_home.clone(),
        })
    }

    /// Work until it is done or the time is up. Says whether it was done.
    async fn drive(
        &self,
        goals: &Goals,
        store: &Store,
        minutes: f64,
        say: &(dyn Fn(&str) + Sync),
    ) -> io::Result<Outcome> {
        let start = Start {
            kit: self.kit.clone(),
            watched: self.watched,
            say,
        };
        let mut refused = HashSet::new();
        let mut refuse = |view: &GoalView| {
            let asked = view.needs.iter();
            let asked = asked.filter(|need| need.kind == NeedKind::Approve);
            for item in asked.flat_map(|need| &need.items) {
                let Some(call) = &item.call else { continue };
                if refused.insert(call.clone()) {
                    let answer = Command::Answer {
                        ticket: item.ticket.clone(),
                        call: call.clone(),
                        allowed: false,
                        note: Some(NO_ANSWER.into()),
                    };
                    // If it does not get through, the question is still there at the
                    // end and the run counts as unfinished.
                    let _ = store.send(&answer);
                }
            }
        };
        let end = tokio::time::sleep(Duration::from_secs_f64(minutes * 60.0));
        goals.work(store, start, &mut refuse, end).await
    }

    async fn plan(
        &self,
        task: &Task,
        round: usize,
        say: &(dyn Fn(&str) + Sync),
    ) -> io::Result<Plan> {
        let mut plan = Plan {
            task: task.id.clone(),
            round,
            tickets: task.tickets.clone(),
            ..Plan::default()
        };
        if !plan.tickets.is_empty() {
            return Ok(plan);
        }
        let name = format!("{}-plan-{round}", task.id);
        let goals = self.copy(task, &name).await?;
        let wish = Wish {
            funding: None,
            quotas: Default::default(),
            text: task.wish.clone(),
            executor: self.experiment.executor.clone(),
            model: self.experiment.model.clone(),
            planning_model: self.experiment.planning_model.clone(),
            team: Vec::new(),
            reviewer: None,
            supervise: false,
            workers: self.experiment.agents.iter().max().copied(),
            budget_usd: Some(self.experiment.run_usd),
            folders: Vec::new(),
            pictures: Vec::new(),
        };
        let store = goals.plan(wish).await?;
        self.drive(&goals, &store, self.experiment.run_minutes, say)
            .await?;
        let records = store.read()?;
        let board = Board::replay(&records).map_err(failed)?;
        let at = |wanted: fn(&Event) -> bool| {
            let mut records = records.iter();
            records.find(|r| wanted(&r.event)).map(|record| record.at)
        };
        let started = at(|event| matches!(event, Event::PlanStarted { .. }));
        let ended = at(|event| matches!(event, Event::PlanEnded { .. }));
        plan.ms = ended.zip(started).map_or(0, |(end, start)| end - start);
        plan.usd = board.spent_usd();
        plan.failed = match board.request.as_ref().map(|request| &request.state) {
            Some(Planning::Adopted { .. }) => None,
            Some(Planning::Failed { why }) => Some(why.clone()),
            _ => Some("it was cut off".to_string()),
        };
        plan.tickets = board.spec.tickets.clone();
        self.keep(&store, &name)?;
        Ok(plan)
    }

    async fn run(
        &self,
        task: &Task,
        round: usize,
        arm: Arm,
        plan: Option<&Plan>,
        say: &(dyn Fn(&str) + Sync),
    ) -> io::Result<Run> {
        let plan = plan.filter(|_| arm != Arm::Alone);
        let mut run = Run {
            task: task.id.clone(),
            round,
            arm,
            at: now_ms(),
            ms: plan.map_or(0, |plan| plan.ms),
            usd: plan.map_or(0.0, |plan| plan.usd),
            estimated: false,
            end: End::NoPlan,
            tickets: 0,
            integrated: 0,
            passed: Vec::new(),
            missed: task.judge.iter().map(|check| check.name.clone()).collect(),
            questions: 0,
            lost: BTreeMap::new(),
            limited: false,
            peeked: false,
        };
        if plan.is_some_and(|plan| plan.failed.is_some()) {
            return Ok(run);
        }
        let name = format!("{}-{arm}-{round}", task.id);
        let goals = self.copy(task, &name).await?;
        let usd = (self.experiment.run_usd - run.usd).max(0.01);
        let store = goals
            .create(&serde_json::to_string(&self.goal(task, arm, plan, usd))?)
            .await?;
        let mode = Mode::Running;
        goals.tell(&store, &Command::Mode { mode }).await?;
        let minutes = self.experiment.run_minutes - run.ms as f64 / 60_000.0;
        let outcome = self.drive(&goals, &store, minutes.max(0.1), say).await?;

        let records = store.read()?;
        let board = Board::replay(&records).map_err(failed)?;
        run.end = match outcome {
            Outcome::Done => End::Done,
            Outcome::Closed => End::OutOfTime,
            Outcome::Paused | Outcome::Waiting(_) => End::Unfinished,
        };
        run.tickets = board.spec.tickets.len();
        run.integrated = board.tickets.iter().filter(|t| t.is_integrated()).count();
        run.usd += board.spent_usd();
        run.estimated = board.tickets.iter().any(|ticket| ticket.estimated);
        self.read_story(&records, &mut run);
        if run.end == End::OutOfTime {
            run.ms = (self.experiment.run_minutes * 60_000.0) as u64;
        }
        let why = self.judge(task, &store, &board, &mut run).await?;
        run.peeked = has_seen(&store.dir.join("attempts"), &self.home.join(&task.hidden))?;
        let hub = Hub::open(store.hub());
        let result = hub.diff(&board.base, &board.head, LONGEST_RESULT).await?;
        self.keep(&store, &name)?;
        let kept = self.out.join("journals");
        fs::write(kept.join(format!("{name}.patch")), result)?;
        if !why.is_empty() {
            fs::write(kept.join(format!("{name}.missed.txt")), why)?;
        }
        Ok(run)
    }

    /// The same frame for everybody. Only who does the work differs.
    fn goal(&self, task: &Task, arm: Arm, plan: Option<&Plan>, usd: f64) -> GoalSpec {
        let (workers, tickets) = match (arm, plan) {
            (Arm::Team(size), Some(plan)) => (size, plan.tickets.clone()),
            _ => {
                let ticket = TicketSpec {
                    executor: None,
                    id: "all".into(),
                    title: task.title.clone(),
                    instructions: task.alone.as_ref().unwrap_or(&task.wish).clone(),
                    depends_on: Vec::new(),
                    relies_on: Vec::new(),
                    promise: None,
                    model: None,
                    mandate: Mandate {
                        write: vec!["**".into()],
                        budget_usd: Some(usd),
                        ..Mandate::default()
                    },
                    checks: vec![task.check.clone()],
                    look_at: Vec::new(),
                    decision: None,
                    allow_no_changes: false,
                };
                (1, vec![ticket])
            }
        };
        let limits = Limits {
            workers,
            exactly: true,
            // Checks must not be what holds up the larger teams.
            checkers: workers.clamp(2, 8),
            budget_usd: Some(usd),
            ticket_budget_usd: self.experiment.ticket_usd().min(usd),
            timeout_seconds: (self.experiment.run_minutes * 60.0).ceil() as u64,
            ..Limits::default()
        };
        GoalSpec {
            title: task.title.clone(),
            // The single agent has it as its ticket.
            wish: (arm != Arm::Alone).then(|| task.wish.clone()),
            executor: self.experiment.executor.clone(),
            model: self.experiment.model.clone(),
            planning_model: None,
            team: Vec::new(),
            reviewer: None,
            supervise: false,
            limits,
            checkout: Vec::new(),
            bring: None,
            protected: Vec::new(),
            cache_dirs: Vec::new(),
            allow_overlap: false,
            integration_checks: vec![task.check.clone()],
            allow_unsandboxed_checks: self.experiment.executor == "fake",
            services: None,
            tickets,
        }
    }

    fn read_story(&self, records: &[Record], run: &mut Run) {
        let started = |record: &&Record| matches!(record.event, Event::TurnStarted { .. });
        let first = records.iter().find(started).map_or(0, |record| record.at);
        let mut last = first;
        for record in records {
            let failure = match &record.event {
                Event::TurnEnded { outcome, .. } => {
                    last = record.at;
                    match outcome {
                        TurnOutcome::Failed { failure } => Some(failure),
                        TurnOutcome::Asked { .. } => {
                            run.questions += 1;
                            None
                        }
                        _ => None,
                    }
                }
                Event::Checked {
                    outcome: CheckOutcome::Failed { failure },
                    ..
                } => Some(failure),
                Event::Merged { outcome, .. } => {
                    last = record.at;
                    match outcome {
                        MergeOutcome::Failed { failure } => Some(failure),
                        MergeOutcome::Integrated { .. } => None,
                    }
                }
                Event::UsageLimit { .. } => {
                    run.limited = true;
                    None
                }
                _ => None,
            };
            if let Some(failure) = failure {
                *run.lost.entry(failure.cause).or_default() += 1;
            }
        }
        run.ms += last - first;
    }

    /// Run the hidden tests on the result, also on half of one. Returns what those
    /// that failed have said.
    async fn judge(
        &self,
        task: &Task,
        store: &Store,
        board: &Board,
        run: &mut Run,
    ) -> io::Result<String> {
        let hub = Hub::open(store.hub());
        let dir = store.dir.join("judged");
        hub.make_tree(&dir, &board.head).await?;
        copy_folder(&self.home.join(&task.hidden), &dir)?;
        let everything = Scope::new(&["**".to_string()], &[], &[]).map_err(failed)?;
        let tree = hub.collect(&dir, &board.head, &everything).await?.tree;
        let sandbox = match Sandbox::detect() {
            Some(sandbox) => sandbox,
            None if board.spec.allow_unsandboxed_checks => Sandbox::Off,
            None => return Err(failed(Sandbox::cure())),
        };
        let runner = CheckRunner {
            hub,
            sandbox,
            root: store.checks(),
            cache_dirs: Vec::new(),
            hidden: Vec::new(),
            services: board.spec.services.clone(),
            running: store.running(),
            passed: Default::default(),
            without: Default::default(),
            found: Default::default(),
        };
        let log = store.dir.join("judged.txt");
        let judged = runner.run("judge", &tree, &board.head, &task.judge, &log);
        let judged = judged.await?;
        let (passed, missed): (Vec<_>, Vec<_>) = judged.into_iter().partition(|check| check.passed);
        run.passed = passed.into_iter().map(|check| check.name).collect();
        // Until now all of them counted as missed.
        run.missed.clear();
        let mut why = String::new();
        for check in missed {
            why.push_str(&format!("# {}\n\n{}\n\n", check.name, check.output.trim()));
            run.missed.push(check.name);
        }
        Ok(why)
    }

    /// Whoever doubts a result can read how it came about. All the working
    /// directories would be gigabytes in the end.
    fn keep(&self, store: &Store, name: &str) -> io::Result<()> {
        let kept = self.out.join("journals");
        fs::create_dir_all(&kept)?;
        fs::copy(store.journal(), kept.join(format!("{name}.jsonl")))?;
        fs::remove_dir_all(self.place().join(name))
    }
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Whether an agent's records name the folder with the hidden tests and the solutions.
fn has_seen(records: &Path, hidden: &Path) -> io::Result<bool> {
    let hidden = fs::canonicalize(hidden)?;
    let secrets =
        [hidden.with_file_name("solution"), hidden].map(|path| path.display().to_string());
    let mut folders = vec![records.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else if entry.file_type()?.is_file() {
                let text = fs::read(entry.path())?;
                let text = String::from_utf8_lossy(&text);
                if secrets.iter().any(|secret| text.contains(secret)) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests;
