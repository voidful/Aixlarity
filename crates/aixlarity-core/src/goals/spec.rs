//! The goal: what the user wants, cut into tickets, and how far each ticket may
//! go.
//!
//! It comes from a file, or from a planner that turns the user's words into
//! tickets ([`super::planner`]), and it can change while agents work ([`Edit`]).
//! Whoever wrote it, everything a run could get wrong is checked here, before any
//! agent starts and any money is spent.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::launch::EXECUTORS;
use super::scope::Scope;
use super::services::Services;

/// Hard ceiling on agents working at once. Beyond this no public result shows a
/// benefit on a shared codebase (docs/research/large-scale-agents.md).
pub const MAX_WORKERS: usize = 100;
const MAX_CHECKERS: usize = 32;
pub(super) const MAX_TICKETS: usize = 5_000;

pub(super) fn valid_ticket_id(id: &str) -> bool {
    id.len() <= 60
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalSpec {
    pub title: String,
    /// What all of it is for, in the words of whoever wants it. Everybody who works on
    /// one of `tickets` gets to see it, as with a plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wish: Option<String>,
    /// Which agent does the work, such as `claude` or `codex`, or `fake` for offline
    /// runs. A ticket may name another one.
    #[serde(default = "default_executor")]
    pub executor: String,
    /// Additional agents the user selected for newly planned tickets. The
    /// planner cannot add a provider by naming it in its answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team: Vec<String>,
    /// Model name passed to the agent. Empty means the agent's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Model that cuts the user's words into tickets. Empty means `model`. Worth
    /// a better one: every other agent builds on what it writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planning_model: Option<String>,
    /// Opt in before launch. The second agent also sees the project and costs money.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<Reviewer>,
    /// Opt in to a different provider plus an independent, local integrity
    /// check. Old plans retain their original review and spending policy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supervise: bool,
    #[serde(default)]
    pub limits: Limits,
    /// Folders to put in each working directory. Empty means the whole project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checkout: Vec<String>,
    /// Folders that git ignores and that agents and checks need nevertheless.
    /// Empty: none. Not given: installed packages, such as `node_modules`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bring: Option<Vec<String>>,
    /// Files no ticket may change unless it lists them in `unlock`, on top of
    /// the built-in list (agent instructions, hooks, CI).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected: Vec<String>,
    /// Folders kept between checks, such as `target`, so builds stay
    /// incremental. The cost: one ticket's test run can influence the next.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cache_dirs: Vec<String>,
    /// Let tickets whose `write` paths overlap run at the same time. Faster when
    /// they rarely meet; a ticket that clashes is done again on the newer code.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_overlap: bool,
    /// Run on the merged result. Empty means: run the ticket's own checks again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub integration_checks: Vec<Check>,
    /// Checks run code that agents wrote, so they need a sandbox. Set this only
    /// where none is available and every ticket is trusted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_unsandboxed_checks: bool,
    /// What runs next to every check, such as a database. Not given: what the
    /// project says in `.aixlarity/services.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services: Option<Services>,
    pub tickets: Vec<TicketSpec>,
}

/// The other half of a pair. Either side may own a ticket.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reviewer {
    pub executor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl std::fmt::Display for Reviewer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.executor)?;
        if let Some(model) = &self.model {
            write!(f, " ({model})")?;
        }
        Ok(())
    }
}

/// Pin the source, not a credential. Older files without a source still
/// use the program's own configuration and retain the original manual flow.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Funding {
    Client,
    Api,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub funding: Option<Funding>,
    /// Empty retains explicit assignments and round-robin planning.
    #[serde(skip_serializing_if = "Quotas::is_empty")]
    pub quotas: Quotas,
    /// Most agents working at the same time. A goal begins with a few and adds
    /// more as long as the results hold up, see [`super::throttle`].
    pub workers: usize,
    /// Always as many as `workers`, however it goes. For comparisons.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exactly: bool,
    /// Checks running at the same time. Separate from `workers` because a test
    /// run needs ten times the memory of a waiting agent.
    pub checkers: usize,
    /// The whole goal starts no work that could exceed this.
    pub budget_usd: Option<f64>,
    /// Default ceiling for one ticket, over all its tries.
    pub ticket_budget_usd: f64,
    /// Working time for one try. Waiting for the user does not count.
    pub timeout_seconds: u64,
    /// Failed tries before a ticket is put in front of the user.
    pub tries: u32,
    /// Agents that look around at the same time before a plan is made. Not given:
    /// none in a small project, up to 4 in a large one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explorers: Option<usize>,
}

pub type Quotas = std::collections::BTreeMap<String, Quota>;

/// A spending ceiling for this goal, independent of any subscription price.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quota {
    pub usd: f64,
    pub workers: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            funding: None,
            quotas: Quotas::new(),
            workers: 4,
            exactly: false,
            checkers: 2,
            budget_usd: None,
            ticket_budget_usd: 2.0,
            timeout_seconds: 30 * 60,
            tries: 3,
            explorers: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketSpec {
    /// Short name, also used for folders: lower case letters, digits, `-` `_` `.`
    pub id: String,
    pub title: String,
    pub instructions: String,
    /// Which agent does it, if not the goal's. Agents of several makers can work on
    /// one goal: they get the same rules, and the same checks judge what they did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
    /// Tickets whose files it needs to begin.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// Tickets whose promise is enough to begin. It is worked on at the same time
    /// as they are, and judged and integrated after them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relies_on: Vec<String>,
    /// What others may rely on before this ticket is done: names, signatures,
    /// formats, paths. It has one owner, this ticket, so that nobody has to
    /// negotiate about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promise: Option<String>,
    /// A model for this ticket only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub mandate: Mandate,
    /// Commands that decide whether the ticket is done. At least one: without
    /// a check, "done" would only be the agent's word.
    pub checks: Vec<Check>,
    /// What no command can judge, such as how a page looks. The user is reminded
    /// of it before the result goes into the project: passed checks make people
    /// look less closely, also at what the checks say nothing about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub look_at: Vec<String>,
    /// A consequential choice made during planning, for whoever reviews the goal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<DesignDecision>,
    /// Accept a proposal that changes no file. Off by default, because an empty
    /// proposal usually means the agent gave up politely.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_no_changes: bool,
}

/// Inspired by mattpocock/skills#1622. Keeping the choice on its ticket lets
/// the owner find the plan and its execution evidence at the same time.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignDecision {
    pub choice: String,
    pub alternative: String,
    pub reason: String,
    pub impact: String,
    pub reversibility: Reversibility,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reversibility {
    Reversible,
    HardToReverse,
    Irreversible,
    Unknown,
}

impl DesignDecision {
    fn validate(&self) -> Result<(), &'static str> {
        for text in [&self.choice, &self.alternative, &self.reason, &self.impact] {
            if text.trim().is_empty()
                || text.chars().count() > 280
                || text.chars().any(char::is_control)
            {
                return Err("decision needs a choice, alternative, reason and impact, each on one line of up to 280 characters");
            }
        }
        if self.choice.trim() == self.alternative.trim() {
            return Err("the choice and its alternative in a decision must differ");
        }
        Ok(())
    }
}

/// How far one ticket may go. Only the user can change it, never an agent, and an
/// agent that is at work is stopped first and told. The idea comes from DeepSeek's
/// dsh-superagent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Mandate {
    /// Paths the ticket may change.
    pub write: Vec<String>,
    /// Protected files this ticket may change after all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlock: Vec<String>,
    /// Hosts its commands may reach. Empty means no network.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network: Vec<String>,
    #[serde(default)]
    pub high_risk: HighRisk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
}

/// What happens to a high-impact command inside the mandate. There is no
/// "always allow": high impact asks in every mode (see AGENTS.md).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HighRisk {
    #[default]
    Ask,
    Deny,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub name: String,
    /// Shell command, run in a clean copy of the project. Exit code 0 passes.
    pub run: String,
    #[serde(default = "default_check_timeout")]
    pub timeout_seconds: u64,
    /// Allow ports on this computer, for tests that start a server. Programs of the
    /// user that already listen there stay out of reach, but only those that are
    /// running when the check begins, so the user has to agree to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub localhost: bool,
}

/// A change of the ticket list, made as a whole or not at all: half of a plan
/// would leave tickets that wait for others nobody added.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<TicketSpec>,
    /// Only a checked owner request can set this. Journal the hold with the
    /// new ticket, so an interruption cannot result in an unheld assignment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up_of: Option<String>,
    /// How the tickets with these ids look from now on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub change: Vec<TicketSpec>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
}

fn default_executor() -> String {
    "claude".to_string()
}

fn default_check_timeout() -> u64 {
    600
}

impl GoalSpec {
    pub fn parse(json: &str) -> Result<Self, String> {
        let spec: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;
        spec.validate()?;
        Ok(spec)
    }

    pub fn ticket_budget(&self, ticket: &TicketSpec) -> f64 {
        ticket
            .mandate
            .budget_usd
            .unwrap_or(self.limits.ticket_budget_usd)
    }

    pub fn ticket_timeout_ms(&self, ticket: &TicketSpec) -> u64 {
        ticket
            .mandate
            .timeout_seconds
            .unwrap_or(self.limits.timeout_seconds)
            .saturating_mul(1000)
    }

    pub fn scope(&self, ticket: &TicketSpec) -> Result<Scope, String> {
        Scope::new(
            &ticket.mandate.write,
            &ticket.mandate.unlock,
            &self.protected,
        )
    }

    pub fn agents_use_ports(&self) -> bool {
        self.services.as_ref().is_some_and(|it| it.agents_too)
    }

    /// Checks for the merged result of `ticket`.
    pub fn merged_checks<'a>(&'a self, ticket: &'a TicketSpec) -> &'a [Check] {
        if self.integration_checks.is_empty() {
            &ticket.checks
        } else {
            &self.integration_checks
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.tickets.is_empty() {
            return Err("the goal has no tickets".to_string());
        }
        self.validate_frame()?;
        let mut ids = HashSet::new();
        for ticket in &self.tickets {
            self.validate_ticket(ticket)?;
            if !ids.insert(ticket.id.as_str()) {
                return Err(format!("two tickets are called '{}'", ticket.id));
            }
        }
        links(&self.tickets, |_| true)?;
        Ok(())
    }

    /// Everything but the tickets. A goal made from the user's words has none
    /// until its plan is ready.
    pub fn validate_frame(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("the goal needs a title".to_string());
        }
        if !self.team.is_empty() {
            let mut named = HashSet::new();
            for name in std::iter::once(&self.executor).chain(&self.team) {
                if name == "fake" || !EXECUTORS.contains(&name.as_str()) {
                    return Err(format!("'{name}' cannot join a team of local agents"));
                }
                if !named.insert(name) {
                    return Err(format!("'{name}' is already on the team"));
                }
            }
        }
        if self.supervise && self.reviewer.is_none() {
            return Err("mutual supervision requires a reviewer".into());
        }
        if let Some(peer) = &self.reviewer {
            for name in [&self.executor, &peer.executor] {
                if !EXECUTORS.contains(&name.as_str()) || name == "fake" {
                    return Err(format!("peer review needs a real agent, got '{name}'"));
                }
            }
            independent(&self.executor, self.model.as_deref(), peer, self.supervise)?;
            // A team member can take over an unstarted ticket after a quota
            // change. Check those pairings before accepting a new plan.
            if self.supervise {
                for author in &self.team {
                    let reverse = self.review_executor(author) == Some(&self.executor);
                    let lead = Reviewer {
                        executor: self.executor.clone(),
                        model: self.model.clone(),
                    };
                    let model = (author == &peer.executor)
                        .then_some(peer.model.as_deref())
                        .flatten();
                    independent(author, model, if reverse { &lead } else { peer }, true)?;
                }
            }
        }
        if let Some(source) = self.limits.funding {
            for name in self.executors() {
                super::launch::supports(name, source)?;
            }
        }
        if self.limits.funding.is_none()
            && self
                .executors()
                .iter()
                .any(|id| super::vendors::chat::source(id).is_some())
        {
            return Err("Choose the quota source before using a model service.".into());
        }
        self.validate_limits()?;
        if !self.limits.quotas.is_empty() {
            self.validate_quotas(&self.limits.quotas)?;
        }
        if self.tickets.len() > MAX_TICKETS {
            return Err(format!("at most {MAX_TICKETS} tickets per goal"));
        }
        let bring = self.bring.iter().flatten();
        for folder in self.checkout.iter().chain(&self.cache_dirs).chain(bring) {
            let plain = !folder.is_empty()
                && !folder.starts_with('/')
                && !folder.contains(['*', '\\', '\n'])
                && folder.split('/').all(|part| part != "..");
            if !plain {
                return Err(format!(
                    "'{folder}' must be a plain folder inside the project"
                ));
            }
        }
        for check in &self.integration_checks {
            validate_check(check, "integration_checks")?;
        }
        if let Some(services) = &self.services {
            services.validate()?;
        }
        Ok(())
    }

    /// A place that the ticket may change and that nobody has. What an agent writes
    /// there would be collected, but the checks could never see it.
    fn not_checked_out<'a>(&self, ticket: &'a TicketSpec) -> Option<&'a String> {
        if self.checkout.is_empty() {
            return None;
        }
        let is_here = |path: &&String| {
            // Files at the top are always there.
            let is_at_the_top = !path.trim_start_matches("./").contains('/');
            let one = std::slice::from_ref(*path);
            is_at_the_top
                || Scope::new(one, &[], &[]).is_ok_and(|scope| {
                    let mut folders = self.checkout.iter();
                    folders.any(|folder| scope.reaches(folder.trim_matches('/')))
                })
        };
        ticket.mandate.write.iter().find(|path| !is_here(path))
    }

    /// Who does this ticket.
    pub fn executor_of<'a>(&'a self, ticket: &'a TicketSpec) -> &'a str {
        ticket.executor.as_deref().unwrap_or(&self.executor)
    }

    /// Everybody who works on this goal, the goal's own first: it also plans.
    pub fn executors(&self) -> Vec<&str> {
        let mut names = vec![self.executor.as_str()];
        names.extend(self.team.iter().map(String::as_str));
        if let Some(peer) = &self.reviewer {
            if !names.contains(&peer.executor.as_str()) {
                names.push(&peer.executor);
            }
        }
        for name in self.tickets.iter().filter_map(|it| it.executor.as_deref()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// Model names belong to one executor. Both sides of a review pair keep
    /// their configured model when trading roles, unless the ticket names one.
    pub fn model_of(&self, ticket: &TicketSpec) -> Option<String> {
        let executor = self.executor_of(ticket);
        let common = if executor == self.executor {
            self.model.as_ref()
        } else {
            self.reviewer
                .as_ref()
                .filter(|peer| peer.executor == executor)
                .and_then(|peer| peer.model.as_ref())
        };
        ticket.model.as_ref().or(common).cloned()
    }

    /// A newly assigned author may be the designated reviewer. The lead
    /// reviews those tickets instead, including in a hypothetical schedule.
    pub(crate) fn review_executor(&self, author: &str) -> Option<&str> {
        let peer = self.reviewer.as_ref()?;
        Some(
            if author == peer.executor
                || (self.supervise && service(author) == service(&peer.executor))
            {
                &self.executor
            } else {
                &peer.executor
            },
        )
    }

    /// For two models of one executor the explicit names distinguish the roles.
    pub fn reviewer_for(&self, ticket: &TicketSpec) -> Option<Reviewer> {
        let peer = self.reviewer.as_ref()?;
        let author = self.executor_of(ticket);
        let reverse = if self.supervise {
            self.review_executor(author)? == self.executor
        } else {
            author == peer.executor
                && (self.executor != peer.executor
                    || same_model(self.model_of(ticket).as_deref(), peer.model.as_deref()))
        };
        Some(Reviewer {
            executor: self.review_executor(author)?.to_owned(),
            model: if reverse {
                self.model.clone()
            } else {
                peer.model.clone()
            },
        })
    }

    pub fn validate_quotas(&self, quotas: &Quotas) -> Result<(), String> {
        // Changing an allocation must never grant a new program access to the project.
        let allowed: HashSet<_> = std::iter::once(&self.executor)
            .chain(&self.team)
            .chain(self.reviewer.iter().map(|peer| &peer.executor))
            .collect();
        if self.limits.budget_usd.is_none() || quotas.keys().collect::<HashSet<_>>() != allowed {
            return Err("Set a total budget and limits for exactly the selected agents.".into());
        }
        for quota in quotas.values() {
            if !(1..=MAX_WORKERS).contains(&quota.workers)
                || !quota.usd.is_finite()
                || quota.usd < 0.0
            {
                return Err("Use a non-negative budget and 1 to 100 agents per provider.".into());
            }
        }
        Ok(())
    }

    fn validate_limits(&self) -> Result<(), String> {
        let limits = &self.limits;
        if !(1..=MAX_WORKERS).contains(&limits.workers) {
            return Err(format!("limits.workers must be 1 to {MAX_WORKERS}"));
        }
        if !(1..=MAX_CHECKERS).contains(&limits.checkers) {
            return Err(format!("limits.checkers must be 1 to {MAX_CHECKERS}"));
        }
        if limits.tries == 0 || limits.timeout_seconds == 0 {
            return Err("limits.tries and limits.timeout_seconds must be at least 1".to_string());
        }
        positive(limits.ticket_budget_usd, "limits.ticket_budget_usd")?;
        match limits.budget_usd {
            Some(budget) => positive(budget, "limits.budget_usd"),
            // No default on purpose. How much to spend is the user's decision,
            // and dozens of agents can spend it quickly.
            None if self.executors().iter().any(|name| *name != "fake") => {
                Err("set limits.budget_usd: the most this goal may cost, in US dollars".to_string())
            }
            None => Ok(()),
        }
    }

    pub(super) fn validate_ticket(&self, ticket: &TicketSpec) -> Result<(), String> {
        let id = &ticket.id;
        let fail = |problem: &str| Err(format!("ticket '{id}': {problem}"));
        if !valid_ticket_id(id) {
            return fail("ids are at most 60 lower case letters, digits, '-', '_' or '.'");
        }
        if ticket.title.trim().is_empty() || ticket.instructions.trim().is_empty() {
            return fail("needs a title and instructions");
        }
        if !self.limits.quotas.is_empty()
            && self.executor_of(ticket) != self.executor
            && !self
                .team
                .iter()
                .any(|name| name == self.executor_of(ticket))
        {
            return fail("only selected workers may write tickets in goal mode");
        }
        if let Some(name) = ticket.executor.as_deref() {
            if !EXECUTORS.contains(&name) {
                return fail(&format!(
                    "'{name}' cannot work on tickets; available: {}",
                    EXECUTORS.join(", ")
                ));
            }
        }
        if let Some(peer) = self.reviewer_for(ticket) {
            independent(
                self.executor_of(ticket),
                self.model_of(ticket).as_deref(),
                &peer,
                self.supervise,
            )
            .map_err(|why| format!("ticket '{id}': {why}"))?;
        }
        if ticket.checks.is_empty() {
            return fail("needs at least one check, or nothing can prove it is done");
        }
        for check in &ticket.checks {
            validate_check(check, id)?;
        }
        if ticket
            .promise
            .as_ref()
            .is_some_and(|text| text.trim().is_empty())
        {
            return fail("a promise must say something");
        }
        if ticket.look_at.iter().any(|text| text.trim().is_empty()) {
            return fail("look_at must not have empty lines");
        }
        if let Some(decision) = &ticket.decision {
            decision
                .validate()
                .map_err(|why| format!("ticket '{id}': {why}"))?;
        }
        if ticket.mandate.write.is_empty() {
            return fail("mandate.write must list what it may change");
        }
        self.scope(ticket)
            .map_err(|error| format!("ticket '{id}': {error}"))?;
        if let Some(path) = self.not_checked_out(ticket) {
            return fail(&format!(
                "it may change '{path}', but agents get only these folders: {}",
                self.checkout.join(", ")
            ));
        }
        for host in &ticket.mandate.network {
            let plain = !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '*'));
            if !plain || host == "*" {
                return fail(&format!(
                    "'{host}' in mandate.network must be a host name such as registry.npmjs.org"
                ));
            }
        }
        if let Some(budget) = ticket.mandate.budget_usd {
            positive(budget, "mandate.budget_usd")
                .map_err(|error| format!("ticket '{id}': {error}"))?;
        }
        if ticket.mandate.timeout_seconds == Some(0) {
            return fail("mandate.timeout_seconds must be at least 1");
        }
        Ok(())
    }
}

fn same_model(a: Option<&str>, b: Option<&str>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.trim().eq_ignore_ascii_case(b.trim()))
}

pub(super) fn service(executor: &str) -> &str {
    match executor {
        "claude" => "anthropic",
        "codex" | "groq" | "openrouter" => "openai",
        "grok" => "xai",
        "ollama" | "lmstudio" | "vllm" | "llamacpp" => "local",
        "gemini" | "antigravity" => "google",
        _ => executor,
    }
}

fn independent(
    executor: &str,
    model: Option<&str>,
    peer: &Reviewer,
    strict: bool,
) -> Result<(), String> {
    let other = peer.model.as_deref();
    if executor == "fake"
        || [model, other]
            .into_iter()
            .flatten()
            .any(|name| name.trim().is_empty())
    {
        return Err("peer review requires real agents and nonempty model names".into());
    }
    if strict {
        // A gateway can serve the same family as the other agent. Where
        // the executor has no default maker, require an identifiable choice.
        let providers = |name: &str, model: Option<&str>| -> Result<_, String> {
            let family = model.and_then(crate::oversight::model_family);
            if service(name) == "local" && family.is_none() {
                return Err("Mutual supervision requires an identifiable local model.".into());
            }
            if name == "copilot" && family.is_none() {
                return Err(
                    "mutual supervision with Copilot needs an explicit model from a known provider"
                        .into(),
                );
            }
            Ok([
                service(name).to_owned(),
                family.unwrap_or(service(name)).to_owned(),
            ])
        };
        let author = providers(executor, model)?;
        let reviewer = providers(&peer.executor, other)?;
        if reviewer.iter().any(|item| author.contains(item)) {
            return Err("choose different providers for mutual supervision".into());
        }
    }
    if same_model(model, other)
        || (executor == peer.executor && (model.is_none() || other.is_none()))
    {
        return Err("choose two different models or a different executor for peer review".into());
    }
    Ok(())
}

impl TicketSpec {
    /// Whether a check starts a server, so that its agent has to try that too.
    pub fn opens_ports(&self) -> bool {
        self.checks.iter().any(|check| check.localhost)
    }

    /// Everything that has to be integrated before it.
    pub fn after(&self) -> impl Iterator<Item = &String> {
        self.depends_on.iter().chain(&self.relies_on)
    }
}

/// For every ticket, the positions of the tickets that wait for it, be it to begin
/// or to be judged. Fails on unknown names and on circles, which would wait
/// forever. Tickets that are not `live` were removed; nothing may wait for them,
/// and they wait for nothing.
pub(super) fn links(
    tickets: &[TicketSpec],
    live: impl Fn(usize) -> bool,
) -> Result<Vec<Vec<usize>>, String> {
    let positions: HashMap<&str, usize> = tickets
        .iter()
        .enumerate()
        .map(|(index, ticket)| (ticket.id.as_str(), index))
        .collect();
    let mut dependents = vec![Vec::new(); tickets.len()];
    let mut waiting = vec![0usize; tickets.len()];
    for (index, ticket) in tickets.iter().enumerate().filter(|(index, _)| live(*index)) {
        let mut seen = HashSet::new();
        for (place, name) in ticket.after().enumerate() {
            let relies = place >= ticket.depends_on.len();
            let problem = match positions.get(name.as_str()) {
                Some(&target) if live(target) && relies && tickets[target].promise.is_none() => {
                    "promises nothing"
                }
                Some(&target) if live(target) => {
                    if seen.insert(target) {
                        dependents[target].push(index);
                        waiting[index] += 1;
                    }
                    continue;
                }
                Some(_) => "was removed",
                None => "does not exist",
            };
            return Err(format!(
                "ticket '{}' {} '{name}', which {problem}",
                ticket.id,
                if relies { "relies on" } else { "depends on" },
            ));
        }
    }

    let mut open: VecDeque<usize> = (0..waiting.len()).filter(|&i| waiting[i] == 0).collect();
    let mut reached = 0;
    while let Some(index) = open.pop_front() {
        reached += 1;
        for &next in &dependents[index] {
            waiting[next] -= 1;
            if waiting[next] == 0 {
                open.push_back(next);
            }
        }
    }
    if reached < tickets.len() {
        let stuck: Vec<&str> = (0..waiting.len())
            .filter(|&i| waiting[i] > 0)
            .take(5)
            .map(|i| tickets[i].id.as_str())
            .collect();
        return Err(format!(
            "these tickets wait for each other in a circle: {}",
            stuck.join(", ")
        ));
    }
    Ok(dependents)
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(format!("{name} must be a positive number"))
    }
}

fn validate_check(check: &Check, owner: &str) -> Result<(), String> {
    if check.name.trim().is_empty() || check.run.trim().is_empty() || check.timeout_seconds == 0 {
        return Err(format!(
            "'{owner}': every check needs a name, a command and a timeout"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn goal(tickets: serde_json::Value) -> Result<GoalSpec, String> {
        GoalSpec::parse(&json!({"title": "t", "executor": "fake", "tickets": tickets}).to_string())
    }

    fn ticket(id: &str, depends_on: &[&str]) -> serde_json::Value {
        json!({
            "id": id, "title": id, "instructions": "do it", "depends_on": depends_on,
            "mandate": {"write": ["src"]},
            "checks": [{"name": "ok", "run": "true"}],
        })
    }

    #[test]
    fn accepts_a_small_goal_and_fills_in_defaults() {
        let spec = goal(json!([ticket("a", &[]), ticket("b", &["a"])])).unwrap();
        assert_eq!(spec.limits.workers, 4);
        assert_eq!(spec.tickets[0].mandate.high_risk, HighRisk::Ask);
        assert_eq!(links(&spec.tickets, |_| true).unwrap(), [vec![1], vec![]]);
        let error = links(&spec.tickets, |index| index != 0).unwrap_err();
        assert!(error.contains("was removed"), "{error}");
        assert_eq!(spec.merged_checks(&spec.tickets[0])[0].name, "ok");
    }

    #[test]
    fn a_decision_never_takes_the_place_of_a_check() {
        let mut raw = ticket("a", &[]);
        let legacy = goal(json!([raw.clone()])).unwrap();
        assert!(serde_json::to_value(&legacy.tickets[0])
            .unwrap()
            .get("decision")
            .is_none());

        raw["decision"] = json!({
            "choice": "Store reservations separately",
            "alternative": "Overwrite the existing seat status",
            "reason": "The previous reservations remain available",
            "impact": "Existing reports read the same seat status",
            "reversibility": "reversible",
        });
        for reversibility in ["reversible", "hard_to_reverse", "irreversible", "unknown"] {
            raw["decision"]["reversibility"] = json!(reversibility);
            assert!(goal(json!([raw.clone()])).is_ok());
            let mut missing_check = raw.clone();
            missing_check["checks"] = json!([]);
            assert!(goal(json!([missing_check]))
                .unwrap_err()
                .contains("needs at least one check"));
        }
        raw["decision"]["alternative"] = raw["decision"]["choice"].clone();
        assert!(goal(json!([raw.clone()]))
            .unwrap_err()
            .contains("must differ"));
        raw["decision"]["alternative"] = json!("one line\nwith a second line");
        assert!(goal(json!([raw])).unwrap_err().contains("each on one line"));
    }

    #[test]
    fn peer_review_is_explicit_and_cannot_be_assigned_to_the_author() {
        let mut raw = json!({"title":"t","executor":"claude","model":"A",
            "limits":{"budget_usd":3}, "tickets":[ticket("a",&[])]});
        let parse = |value: &serde_json::Value| GoalSpec::parse(&value.to_string());
        assert!(parse(&raw).unwrap().reviewer.is_none());
        for invalid in [
            json!({"executor":"claude"}),
            json!({"executor":"claude","model":" a "}),
            json!({"executor":"codex","model":"A"}),
            json!({"executor":"fake"}),
            json!({"executor":"unknown"}),
            json!({"executor":"codex","model":" "}),
        ] {
            raw["reviewer"] = invalid;
            assert!(parse(&raw).is_err(), "{raw}");
        }
        raw["reviewer"] = json!({"executor":"claude","model":"B"});
        let spec = parse(&raw).unwrap();
        assert_eq!(spec.executors(), ["claude"]);
        assert_eq!(
            spec.reviewer_for(&spec.tickets[0])
                .unwrap()
                .model
                .as_deref(),
            Some("B")
        );
        raw["tickets"][0]["model"] = json!("B");
        let spec = parse(&raw).unwrap();
        assert_eq!(
            spec.reviewer_for(&spec.tickets[0])
                .unwrap()
                .model
                .as_deref(),
            Some("A")
        );
        raw["reviewer"]["executor"] = json!("codex");
        assert!(
            parse(&raw).is_err(),
            "author and peer have the same explicit model"
        );
        raw["tickets"][0]["executor"] = json!("codex");
        let spec = parse(&raw).unwrap();
        assert_eq!(spec.executors(), ["claude", "codex"]);
        assert_eq!(
            spec.reviewer_for(&spec.tickets[0]).unwrap().executor,
            "claude"
        );
    }

    #[test]
    fn supervision_checks_providers_after_handoffs_and_model_overrides() {
        let mut raw = json!({"title":"t","executor":"claude","supervise":true,
            "limits":{"budget_usd":3}, "tickets":[ticket("a",&[])]});
        let parse = |value: &serde_json::Value| GoalSpec::parse(&value.to_string());
        assert!(parse(&raw).is_err());
        raw["reviewer"] = json!({"executor":"gemini","model":"gemini-pro"});
        raw["team"] = json!(["antigravity", "gemini"]);
        for writer in ["antigravity", "gemini"] {
            raw["tickets"][0]["executor"] = json!(writer);
            let spec = parse(&raw).unwrap();
            let peer = spec.reviewer_for(&spec.tickets[0]).unwrap();
            assert_eq!(peer.executor, "claude");
            assert_eq!(peer.model, None);
        }
        raw["tickets"][0]["model"] = json!("anthropic/claude-sonnet");
        assert!(parse(&raw).is_err());
        raw["tickets"][0] = ticket("a", &[]);
        raw["team"] = json!([]);
        raw["executor"] = json!("antigravity");
        assert!(parse(&raw).is_err());
        raw["executor"] = json!("copilot");
        assert!(parse(&raw).is_err());
        raw["model"] = json!("google/gemini-2");
        assert!(parse(&raw).is_err());
        raw["model"] = json!("openai/gpt-4");
        assert!(parse(&raw).is_ok());
    }

    #[test]
    fn a_goal_that_spends_money_needs_a_budget() {
        let text = |limits: serde_json::Value| {
            json!({"title": "t", "limits": limits, "tickets": [ticket("a", &[])]}).to_string()
        };
        let error = GoalSpec::parse(&text(json!({}))).unwrap_err();
        assert!(error.contains("limits.budget_usd"), "{error}");
        assert!(GoalSpec::parse(&text(json!({"budget_usd": 5}))).is_ok());
        assert!(GoalSpec::parse(&text(json!({"budget_usd": -1}))).is_err());
    }

    #[test]
    fn rejects_graphs_that_can_never_finish() {
        let circle = goal(json!([ticket("a", &["b"]), ticket("b", &["a"])])).unwrap_err();
        assert!(circle.contains("circle"), "{circle}");
        let unknown = goal(json!([ticket("a", &["ghost"])])).unwrap_err();
        assert!(unknown.contains("ghost"), "{unknown}");
        assert!(goal(json!([ticket("a", &["a"])])).is_err());
        assert!(goal(json!([ticket("a", &[]), ticket("a", &[])])).is_err());
    }

    #[test]
    fn a_promise_needs_an_author_and_makes_no_circles() {
        let with = |mut ticket: serde_json::Value, key: &str, value: serde_json::Value| {
            ticket[key] = value;
            ticket
        };
        let maker = || with(ticket("a", &[]), "promise", json!("load() -> Store"));
        let user = |on: &str| with(ticket("b", &[]), "relies_on", json!([on]));
        assert!(goal(json!([maker(), user("a")])).is_ok());
        for (tickets, problem) in [
            (
                json!([ticket("a", &[]), user("a")]),
                "relies on 'a', which promises nothing",
            ),
            (json!([maker(), user("c")]), "relies on 'c', which"),
            (
                json!([with(ticket("a", &[]), "promise", json!(" "))]),
                "must say something",
            ),
            (
                json!([with(maker(), "depends_on", json!(["b"])), user("a")]),
                "wait",
            ),
        ] {
            let error = goal(tickets).unwrap_err();
            assert!(error.contains(problem), "{error}");
        }
    }

    #[test]
    fn rejects_tickets_that_nothing_can_judge_or_contain() {
        let broken = |key: &str, value: serde_json::Value| {
            let mut ticket = ticket("a", &[]);
            ticket[key] = value;
            goal(json!([ticket])).unwrap_err()
        };
        assert!(broken("checks", json!([])).contains("check"));
        assert!(broken("look_at", json!(["the colors", " "])).contains("look_at"));
        assert!(broken("mandate", json!({"write": []})).contains("write"));
        assert!(broken("mandate", json!({"write": ["../x"]})).contains("leave"));
        assert!(broken("mandate", json!({"write": ["a"], "network": ["*"]})).contains("host"));
        // Ids become folder names, so they must not be able to climb out.
        assert!(broken("id", json!("../a")).contains("ids are"));
        // A misspelled field must not be ignored: it may be a limit.
        assert!(broken("mandate", json!({"write": ["a"], "budget": 1})).contains("budget"));
    }
}
