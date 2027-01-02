//! `aixlarity goal`: many agents on one project, from the terminal.
//!
//! Exit codes, for scripts: 0 done, 1 error, 3 the user has to decide something.

use std::collections::HashSet;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::messages::notice;
use aixlarity_core::editors;
use aixlarity_core::github::{GitHub, Issue};
use aixlarity_core::gitlab::{self, Address};
use aixlarity_core::goals::board::{Board, Phase};
use aixlarity_core::goals::commands::Command;
use aixlarity_core::goals::disk;
use aixlarity_core::goals::engine::Outcome;
use aixlarity_core::goals::journal::Mode;
use aixlarity_core::goals::launch::{self, Kit};
use aixlarity_core::goals::measure::{self, Experiment, Finish, Lab};
use aixlarity_core::goals::pictures::Picture;
use aixlarity_core::goals::price::Price;
use aixlarity_core::goals::repo::Hub;
use aixlarity_core::goals::spec::{Edit, Quota, Quotas, Reviewer};
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{
    findings, CorrectionProof, FollowUp, GoalView, InstructionCheck, Need, NeedKind, RequestStage,
    Verdict,
};
use aixlarity_core::goals::{claude, not_trusted, probe, Goals, Start, Wish};
use aixlarity_core::local_format;
use aixlarity_core::locale::{chinese, text as tr};
use aixlarity_core::App;
mod terminal;
use clap::Subcommand;
use colored::Colorize;
use terminal::{describe, describe_findings, describe_need, describe_ticket, numbers};

const DONE: i32 = 0;
const NEEDS_YOU: i32 = 3;
/// Lines shown before "and N more".
const LONGEST_LIST: usize = 10;

#[derive(Subcommand, Debug)]
pub enum GoalCommands {
    // clap builds the whole command tree even for --version. In debug builds the
    // generated builder keeps an argument's temporaries on the stack until it
    // returns. Build these groups in separate frames so the Windows main thread
    // can parse them on its 1 MiB stack. Flattening keeps the syntax unchanged.
    #[command(flatten)]
    Planning(PlanCommands),
    #[command(flatten)]
    Tickets(TicketCommands),
    #[command(flatten)]
    Control(ControlCommands),
    /// Compare teams of different sizes with a single agent
    ///
    /// Everybody does the same tasks with the same limits, and tests that no agent has
    /// seen judge the results. See experiments/ in the repository of Aixlarity.
    Measure {
        /// What to compare, as JSON
        file: PathBuf,
        /// Folder for the results; default: "results/<name of the file>" beside the file
        #[arg(long)]
        out: Option<PathBuf>,
        /// Only write the report again
        #[arg(long)]
        report: bool,
        #[command(flatten)]
        start: StartFlags,
    },
    /// Run a command the way checks run, without any agent: on a clean copy, in the
    /// sandbox, with the services of .aixlarity/services.json
    Try {
        /// Such as 'npm test'
        command: String,
        /// Let it open ports on this computer, for a server that it starts
        #[arg(long)]
        ports: bool,
    },
    /// Let an agent try to break out of its sandbox
    Probe {
        #[arg(default_value = "claude")]
        executor: String,
    },
    /// Decide about one tool call; agents run this as a hook
    #[command(hide = true)]
    Gate {
        #[arg(long)]
        policy: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
pub enum PlanCommands {
    /// Create a goal from a JSON file and work on it
    Run {
        file: PathBuf,
        #[command(flatten)]
        start: StartFlags,
    },
    /// Say what should be done, and let an agent turn it into tickets
    Plan {
        /// In your own words
        text: String,
        /// More work for this goal instead of a new one
        #[arg(long, conflicts_with_all = ["budget", "quota", "agents", "executor", "model", "planner_model", "team", "reviewer", "reviewer_model", "supervise", "folders"])]
        goal: Option<String>,
        /// The most the goal may cost, in US dollars at API prices
        #[arg(long)]
        budget: Option<f64>,
        /// Agents that may work at the same time
        #[arg(long)]
        agents: Option<usize>,
        /// Who does the work: claude, codex, gemini, antigravity or copilot; "fake"
        /// pretends to and costs nothing
        #[arg(long, default_value = "claude")]
        executor: String,
        /// Also distribute new tickets to this agent. Repeat for several agents.
        #[arg(long = "with", value_name = "EXECUTOR")]
        team: Vec<String>,
        #[command(flatten)]
        allocation: Box<AllocationFlags>,
        /// Give agents only this folder of a large project; may be repeated
        #[arg(long = "only", value_name = "FOLDER")]
        folders: Vec<String>,
        /// Show the planner a picture; it passes it on. May be repeated
        #[arg(long = "picture", value_name = "FILE")]
        pictures: Vec<PathBuf>,
        #[command(flatten)]
        start: StartFlags,
    },
    /// Take the tickets that came of your words
    Adopt { goal: Option<String> },
    /// Put your last request away, also while an agent works on it
    Dismiss { goal: Option<String> },
    /// Add, change or remove tickets with a JSON file: {"add": [], "change": [], "remove": []}
    Edit {
        file: PathBuf,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Go on with a goal, also after a crash
    Resume {
        /// Name or its beginning; default: the newest goal
        goal: Option<String>,
        #[command(flatten)]
        start: StartFlags,
    },
    /// Show the numbers and what needs you
    Status {
        goal: Option<String>,
        /// Show active tickets and peer reviews, longest since last update first
        #[arg(long)]
        activity: bool,
    },
    /// List the goals of this project
    List {
        /// Show only goals that need you, most tickets held up first
        #[arg(long)]
        needs_you: bool,
        /// Put the longest outstanding request first
        #[arg(long, requires = "needs_you")]
        oldest_first: bool,
        /// List active goals with unread ticket changes or an unavailable recap
        #[arg(long, conflicts_with_all = ["needs_you", "oldest_first"])]
        unread: bool,
        /// Show goals with active agents or reviewers silent for over three minutes
        #[arg(long, conflicts_with_all = ["needs_you", "oldest_first", "unread"])]
        quiet_agents: bool,
    },
    /// Read ticket activity since the last acknowledgment on this computer
    Recap {
        /// Full goal ID, as printed by goal list --unread
        #[arg(long)]
        goal: String,
        /// End at this journal sequence, inclusive
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
        through: Option<u64>,
        /// Mark only through the specified sequence as read, without answering requests
        #[arg(long, requires = "through")]
        mark_read: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum TicketCommands {
    /// Explain collaboration using the current assignments, handoffs, checks, reviews and files
    Explain {
        /// Name or its beginning. Default to the newest goal
        goal: Option<String>,
        /// Limit the report and any evidence requirement to this ticket
        #[arg(long)]
        ticket: Option<String>,
        /// Exit 3 unless every selected ticket is integrated with both sets of checks
        #[arg(long)]
        require_checks: bool,
    },
    /// Show everything known about one ticket
    Ticket {
        ticket: String,
        #[arg(long)]
        goal: Option<String>,
        /// Include the complete text diff, even when the preview was shortened
        #[arg(long)]
        diff: bool,
    },
    /// Find the tickets other work is waiting for, across the whole goal
    Waits {
        /// Name or its beginning. Default to the newest goal
        goal: Option<String>,
        /// Show the tickets waiting directly or indirectly for this ticket ID
        #[arg(long)]
        source: Option<String>,
    },
    /// Allow the command that a ticket is waiting for
    Approve {
        #[arg(required = true)]
        tickets: Vec<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Refuse the command that a ticket is waiting for
    Deny {
        #[arg(required = true)]
        tickets: Vec<String>,
        /// Tell the agent why, or what to do instead
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Send tickets that ran out of tries back to work
    Retry {
        #[arg(required = true)]
        tickets: Vec<String>,
        /// Start over with a new agent and the newest code, wherever they stand
        #[arg(long)]
        fresh: bool,
        /// A hint for the agent
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Confirm one reviewed change after inspecting its integrity findings
    ConfirmReview {
        ticket: String,
        #[arg(long)]
        goal: String,
        #[arg(long)]
        commit: String,
        #[arg(long)]
        review: u64,
    },
    /// Repeat checks on the same files. If enabled, peer review runs again and can cost money
    Recheck {
        #[arg(required = true)]
        tickets: Vec<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Tell agents something, also while they work
    Tell {
        text: String,
        /// Default: everyone, also those that start later
        tickets: Vec<String>,
        /// Show a picture, too. May be repeated
        #[arg(long = "picture", value_name = "FILE")]
        pictures: Vec<PathBuf>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Track a user instruction across its tickets, defaulting to the latest
    Deliveries {
        /// Show outstanding corrections grouped by instruction, without message text
        #[arg(long, conflicts_with_all = ["note", "patch"])]
        issues: bool,
        /// Instruction number shown by deliveries, status or ticket
        #[arg(long)]
        note: Option<u64>,
        /// Include the exact integrated change for this recipient
        #[arg(long, value_name = "TICKET", requires = "note")]
        patch: Option<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Record your assessment of one integrated change without starting agents
    CheckInstruction {
        /// Ticket ID shown by deliveries
        ticket: String,
        /// Your assessment, or clear to remove it
        #[arg(value_parser = ["matches", "needs-changes", "resolved", "clear"])]
        verdict: String,
        /// Full goal ID
        #[arg(long)]
        goal: String,
        /// Instruction number
        #[arg(long)]
        note: u64,
        /// Full integrated commit shown by deliveries
        #[arg(long)]
        commit: String,
        /// Revision of the assessment shown by deliveries, zero for the first check
        #[arg(long, default_value_t = 0)]
        previous: u64,
        /// ID of the follow-up you checked, for resolved or a further needs-changes
        #[arg(
            long,
            requires = "follow_up_commit",
            required_if_eq("verdict", "resolved")
        )]
        follow_up: Option<String>,
        /// Full integrated commit of the follow-up you checked
        #[arg(long, requires = "follow_up", required_if_eq("verdict", "resolved"))]
        follow_up_commit: Option<String>,
    },
    /// Add a follow-up ticket on hold for a change you marked Needs changes
    FollowUp {
        /// Original ticket ID shown by deliveries
        ticket: String,
        /// One ticket as JSON, using follow_up.id and depending on the original
        file: PathBuf,
        /// Full goal ID
        #[arg(long)]
        goal: String,
        /// Instruction number
        #[arg(long)]
        note: u64,
        /// Full integrated commit shown by deliveries
        #[arg(long)]
        commit: String,
        /// Revision of the Needs changes assessment shown by deliveries
        #[arg(long)]
        previous: u64,
    },
    /// Take back what you told agents
    Unsay {
        /// Its number, as `status` and `ticket` show it
        number: u64,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Show what agents found out and tell each other
    Findings {
        /// Nobody should go by this one any more
        #[arg(long, value_name = "NUMBER")]
        forget: Option<usize>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Leave tickets alone for now
    Hold {
        #[arg(required = true)]
        tickets: Vec<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Let tickets on hold go on
    Release {
        /// Default: all that are on hold
        tickets: Vec<String>,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Do these tickets before others, and what they wait for
    First {
        #[arg(required = true)]
        tickets: Vec<String>,
        /// They can wait their turn again
        #[arg(long)]
        not: bool,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Take tickets off the list
    Drop {
        #[arg(required = true)]
        tickets: Vec<String>,
        #[arg(long)]
        goal: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum ControlCommands {
    /// Change how many agents may work at the same time. It begins with a few and
    /// takes more as long as that goes well
    Agents {
        /// The most
        count: usize,
        /// Always this many, however it goes
        #[arg(long)]
        exactly: bool,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Preview or replace service limits without interrupting active agents
    Quotas {
        #[arg(long, value_name = "EXECUTOR=USD,AGENTS", required = true)]
        quota: Vec<String>,
        /// Compare the next batch without changing limits or starting work
        #[arg(long)]
        preview: bool,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Change the spending limit of a goal
    Budget {
        usd: f64,
        #[arg(long)]
        goal: Option<String>,
    },
    /// Begin nothing new, but finish what is started
    Drain { goal: Option<String> },
    /// Let the agents save their sessions, then pause
    Pause { goal: Option<String> },
    /// Stop everything at once
    Stop { goal: Option<String> },
    /// Show the integrated changes as a patch
    Diff {
        goal: Option<String>,
        /// Show just the changes since a version from goal diff --json (requires the full goal ID)
        #[arg(long, value_name = "REVISION")]
        since: Option<String>,
    },
    /// Look at the result in your editor. Without one, say which folder has it
    Open {
        goal: Option<String>,
        /// Its name, like "VS Code"; default: the first that is found
        #[arg(long = "in", value_name = "EDITOR")]
        editor: Option<String>,
    },
    /// Print an issue of GitHub or GitLab as words for `goal plan`. Read them first:
    /// anybody can write an issue, also for agents
    Issue {
        /// What the browser shows above it
        address: String,
    },
    /// Write the integrated changes into your project, without committing
    Accept {
        goal: Option<String>,
        /// Take what is integrated although some tickets are not
        #[arg(long)]
        partial: bool,
        /// Apply only if the result still matches goal diff --json (requires the full goal ID)
        #[arg(long)]
        revision: Option<String>,
    },
    /// Take accepted changes out of your project again
    Undo { goal: Option<String> },
    /// Send the integrated changes to 'origin' as a branch; your project stays as it is
    Push {
        goal: Option<String>,
        /// Send what is integrated although some tickets are not
        #[arg(long)]
        partial: bool,
        /// Send only if the result still matches goal diff --json (requires the full goal ID)
        #[arg(long)]
        revision: Option<String>,
    },
    /// Delete a goal and everything its agents made
    Remove {
        goal: String,
        /// Also if the result was not accepted
        #[arg(long)]
        force: bool,
    },
}

#[derive(clap::Args, Debug)]
pub struct AllocationFlags {
    /// Goal mode. Repeat for each selected program, including a separate reviewer.
    #[arg(long, value_name = "EXECUTOR=USD,AGENTS")]
    quota: Vec<String>,
    /// Model for the tickets
    #[arg(long)]
    model: Option<String>,
    /// Model for the plan, if it should be another one
    #[arg(long)]
    planner_model: Option<String>,
    /// Agent to review every checked change before integration. Its own tickets
    /// are reviewed by the main agent. Reviews count toward the same budget.
    #[arg(long)]
    reviewer: Option<String>,
    /// Review model. Choose two distinct models if using the same executor.
    #[arg(long, requires = "reviewer")]
    reviewer_model: Option<String>,
    /// Require a separate provider and hold risky changes for your confirmation
    #[arg(long, requires = "reviewer")]
    supervise: bool,
}

#[derive(clap::Args, Debug)]
pub struct StartFlags {
    /// Start without asking
    #[arg(long, short)]
    yes: bool,
    /// Go on although the sandbox test failed, because you stay and watch
    #[arg(long)]
    accept_failed_probe: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Text,
    Json,
    JsonLines,
}

/// How agents reach the permission gate: this program, started by its hook.
pub fn gate_command() -> Vec<String> {
    let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("aixlarity"));
    let program = program.to_string_lossy().into_owned();
    vec![program, "goal".into(), "gate".into(), "--policy".into()]
}

/// In a terminal, a key is a matter of the environment.
fn kit() -> Kit {
    Kit {
        gate: gate_command(),
        keys: Default::default(),
    }
}

pub async fn run(app: &App, command: GoalCommands, format: Format) -> i32 {
    if let GoalCommands::Gate { policy } = command {
        return gate(&policy, io::stdin());
    }
    match obey(app, command, format).await {
        Ok(code) => code,
        Err(error) => {
            if format == Format::Text {
                eprintln!(
                    "{}{}",
                    tr("錯誤：", "error: ").red().bold(),
                    notice(&error.to_string())
                );
            } else {
                println!("{}", serde_json::json!({"error": error.to_string()}));
            }
            1
        }
    }
}

/// Exit code 2 blocks the call, so whatever goes wrong here, nothing runs.
fn gate(policy: &Path, mut call: impl Read) -> i32 {
    let mut input = String::new();
    let answer = call
        .read_to_string(&mut input)
        .and_then(|_| claude::answer_hook(policy, &input));
    match answer {
        Ok(answer) => {
            println!("{answer}");
            0
        }
        Err(error) => {
            eprintln!("Aixlarity's permission check failed, so this call is blocked: {error}");
            2
        }
    }
}

async fn obey(app: &App, command: GoalCommands, format: Format) -> io::Result<i32> {
    if let GoalCommands::Probe { executor } = command {
        return try_probe(app, &executor, format).await;
    }
    if let GoalCommands::Measure {
        file,
        out,
        report,
        start,
    } = command
    {
        return measure(app, &file, out, report, start, format).await;
    }
    let goals = Goals::open(app).await?;
    match command {
        GoalCommands::Planning(command) => plan_or_resume(&goals, command, format).await,
        GoalCommands::Tickets(command) => manage_tickets(&goals, command, format).await,
        GoalCommands::Control(command) => manage_goal(&goals, command, format).await,
        GoalCommands::Try { command, ports } => {
            let result = goals.try_check(&command, ports).await?;
            if matches!(format, Format::Json) {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                if !result.output.is_empty() {
                    println!("{}", result.output);
                }
                let verdict = if result.passed {
                    tr("通過", "Passes")
                } else {
                    tr("未通過", "Fails")
                };
                println!(
                    "{}",
                    local_format!(
                        "本機檢查{verdict}，耗時 {} 秒。",
                        "{verdict} here, after {} s.",
                        result.seconds
                    )
                );
            }
            Ok(if result.passed { DONE } else { NEEDS_YOU })
        }
        GoalCommands::Probe { .. } | GoalCommands::Measure { .. } | GoalCommands::Gate { .. } => {
            unreachable!("handled above")
        }
    }
}

/// Keep the original OS error and path in machine output. Only a human
/// reader needs a hint about what to fix before the JSON can be read.
fn read_input(file: &Path, format: Format) -> io::Result<String> {
    std::fs::read_to_string(file).map_err(|error| {
        let path = file.display();
        if format != Format::Text || !chinese() {
            return io::Error::other(format!("{path}: {error}"));
        }
        let message = match error.kind() {
            io::ErrorKind::NotFound => format!("找不到「{path}」，請確認檔名和路徑。"),
            io::ErrorKind::PermissionDenied => format!("沒有讀取「{path}」的權限。"),
            io::ErrorKind::IsADirectory => format!("「{path}」是資料夾。請指定 JSON 檔案。"),
            io::ErrorKind::InvalidData => format!("「{path}」不是有效的 UTF-8 文字檔。"),
            _ => format!("無法讀取「{path}」：{error}"),
        };
        io::Error::other(message)
    })
}

async fn plan_or_resume(goals: &Goals, command: PlanCommands, format: Format) -> io::Result<i32> {
    match command {
        PlanCommands::Run { file, start } => {
            let json = read_input(&file, format)?;
            // Not after: a goal that cannot start would stay behind.
            goals.check_trust()?;
            let store = goals.create(&json).await?;
            work(goals, &store, start, format).await
        }
        PlanCommands::Plan {
            text,
            goal: Some(goal),
            start,
            ..
        } => {
            let store = goals.find(Some(&goal))?;
            let about = Vec::new();
            let running = goals
                .tell(&store, &Command::Request { text, about })
                .await?;
            if running {
                println!(
                    "{}",
                    local_format!(
                        "另一個行程正在為 {} 規劃任務。請執行 aixlarity goal status {} 查看進度。",
                        "Another process works on {} and makes a plan. To see it: aixlarity goal \
                     status {}",
                        store.id(),
                        store.id()
                    )
                );
                return Ok(DONE);
            }
            plan(goals, &store, start, format).await
        }
        PlanCommands::Plan {
            text,
            budget,
            agents,
            allocation,
            executor,
            team,
            folders,
            pictures,
            start,
            ..
        } => {
            if budget.is_none() && executor != "fake" {
                let price = goals.price(&executor);
                if format == Format::Text && chinese() {
                    let note = price.map(taiwan_cost).unwrap_or_default();
                    return Err(io::Error::other(format!(
                        "請用 --budget <usd> 設定預算上限。費用以 API 牌價估算。{note}"
                    )));
                }
                let known = price.map(what_tickets_cost);
                return Err(io::Error::other(format!(
                    "say what it may cost at most: --budget <usd>, counted at API prices. {}",
                    known.unwrap_or_default()
                )));
            }
            goals.check_trust()?;
            let AllocationFlags {
                quota,
                model,
                planner_model,
                reviewer,
                reviewer_model,
                supervise,
            } = *allocation;
            let quotas = parse_quotas(quota)?;
            let agents = agents.or((!quotas.is_empty()).then_some(12));
            let wish = Wish {
                funding: None,
                quotas,
                text,
                executor,
                team,
                model,
                planning_model: planner_model,
                supervise,
                reviewer: reviewer.map(|executor| Reviewer {
                    executor,
                    model: reviewer_model,
                }),
                workers: agents,
                budget_usd: budget,
                folders,
                pictures: pictures_from(&pictures)?,
            };
            let store = goals.plan(wish).await?;
            plan(goals, &store, start, format).await
        }
        PlanCommands::Adopt { goal } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Adopt]).await
        }
        PlanCommands::Dismiss { goal } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Dismiss]).await
        }
        PlanCommands::Edit { file, goal } => {
            let store = goals.find(goal.as_deref())?;
            let json = read_input(&file, format)?;
            let edit = Box::new(serde_json::from_str::<Edit>(&json)?);
            tell(goals, &store, vec![Command::Edit { edit }]).await
        }
        PlanCommands::Resume { goal, start } => {
            let store = goals.find(goal.as_deref())?;
            work(goals, &store, start, format).await
        }
        PlanCommands::Status { goal, activity } => {
            let store = goals.find(goal.as_deref())?;
            if activity {
                let board = goals.board(&store)?;
                let running = store.is_running();
                let now = aixlarity_core::goals::journal::now_ms();
                let active = aixlarity_core::goals::activity::slots(&store, &board, running, now);
                if format == Format::Text {
                    println!("{}", terminal::activity(&active, now));
                } else {
                    println!(
                        "{}",
                        serde_json::json!({
                            "goal": store.id(), "at": now, "running": running, "active": active
                        })
                    );
                }
            } else {
                show(&goals.view(&store)?, format);
            }
            Ok(DONE)
        }
        PlanCommands::List {
            needs_you,
            oldest_first,
            unread,
            quiet_agents,
        } => {
            if needs_you || unread || quiet_agents {
                let filter = if quiet_agents {
                    ListFilter::Quiet
                } else if unread {
                    ListFilter::Unread
                } else {
                    ListFilter::NeedsYou { oldest_first }
                };
                filtered_list(goals, format, filter);
            } else {
                list(goals, format);
            }
            Ok(DONE)
        }
        PlanCommands::Recap {
            goal,
            through,
            mark_read,
        } => {
            let store = goals.find(Some(&goal))?;
            if store.id() != goal {
                return Err(io::Error::other(tr(
                    "請指定完整的目標 ID。",
                    "Specify the full goal ID.",
                )));
            }
            // Never infer the end of an acknowledgment from a moving goal.
            // A user may have read an earlier snapshot in a different window.
            if mark_read {
                let through = through.ok_or_else(|| {
                    io::Error::other(tr(
                        "請用 --through 指定已讀位置。",
                        "Specify the read position with --through.",
                    ))
                })?;
                let after = store.mark_seen(through).map_err(|_| {
                    io::Error::other(tr(
                        "無法標示為已讀，請確認進度回顧的紀錄序號。",
                        "Could not mark as read. Check the sequence in the recap.",
                    ))
                })?;
                if format == Format::Text {
                    println!(
                        "{}",
                        local_format!(
                            "已讀至第 {after} 筆紀錄，未核准任何請求。",
                            "Read through record {after}. No requests were approved."
                        )
                    );
                } else {
                    println!("{}", serde_json::json!({"after": after}));
                }
            } else {
                let end = match through {
                    Some(seq) => seq,
                    None => goals.board(&store)?.sequence,
                };
                let recap = store.recap(end).map_err(|_| {
                    io::Error::other(tr(
                        "無法讀取進度回顧，請確認紀錄序號和已讀位置。",
                        "Could not load the recap. Check the sequence and saved read position.",
                    ))
                })?;
                if format == Format::Text {
                    println!("{}", terminal::recap(&goal, &recap));
                } else {
                    println!("{}", serde_json::json!(recap));
                }
            }
            Ok(DONE)
        }
    }
}

async fn manage_tickets(goals: &Goals, command: TicketCommands, format: Format) -> io::Result<i32> {
    match command {
        TicketCommands::Explain {
            goal,
            ticket,
            require_checks,
        } => {
            let store = goals.find(goal.as_deref())?;
            let report = aixlarity_core::goals::explain::report(
                &store.read()?,
                store.is_running(),
                aixlarity_core::goals::journal::now_ms(),
                ticket.as_deref(),
            )?;
            match format {
                Format::Text => print!("{}", terminal::explain(&report)),
                _ => println!("{}", to_json(&report)),
            }
            Ok(if require_checks && !report.complete {
                NEEDS_YOU
            } else {
                DONE
            })
        }
        TicketCommands::Ticket { ticket, goal, diff } => {
            let store = goals.find(goal.as_deref())?;
            let ticket = goals.ticket(&store, &ticket)?;
            let pending = ticket.pending_review.as_ref();
            let patch = if diff || (format == Format::Text && pending.is_some()) {
                let limit = if diff { usize::MAX } else { 2_000_000 };
                let (patch, binding) = goals.ticket_preview(&store, &ticket.id, limit).await?;
                if binding != pending.map(|p| (p.review, p.commit.clone())) {
                    return Err(io::Error::other(tr(
                        "審查狀態已變更，請重新查看任務。",
                        "Review changed. Read the ticket again.",
                    )));
                }
                Some(patch)
            } else {
                None
            };
            match format {
                Format::Text => {
                    print!("{}", describe_ticket(&ticket));
                    if let Some(patch) = patch {
                        // Show the exact inspected change. Escape control
                        // sequences from project files before terminal output.
                        for line in patch.diff.lines() {
                            println!("{}", aixlarity_core::oversight::terminal_line(line));
                        }
                        if patch.truncated {
                            println!("{}", tr(
                                "只顯示部分變更。決定前，請先查看完整的文字差異。",
                                "The preview is partial. Review the full text diff before deciding.",
                            ));
                            println!(
                                "aixlarity goal ticket {} --goal {} --diff",
                                ticket.id,
                                store.id()
                            );
                            return Ok(DONE);
                        }
                    }
                    if let Some(pending) = pending {
                        println!(
                            "{}",
                            tr(
                                "確認風險後，若仍要整合這個版本，請執行",
                                "To accept this revision after checking the risks, run"
                            )
                        );
                        println!(
                            "aixlarity goal confirm-review {} --goal {} --commit {} --review {}",
                            ticket.id,
                            store.id(),
                            pending.commit,
                            pending.review
                        );
                    }
                }
                _ => {
                    if let Some(patch) = patch {
                        let mut output = serde_json::json!(ticket);
                        output["diff"] = serde_json::json!(patch.diff);
                        output["file_index"] = serde_json::json!(patch.file_index);
                        println!("{output}");
                    } else {
                        println!("{}", to_json(&ticket));
                    }
                }
            }
            Ok(DONE)
        }
        TicketCommands::Waits { goal, source } => {
            let store = goals.find(goal.as_deref())?;
            let board = goals.board(&store)?;
            let report = aixlarity_core::goals::view::wait_report(
                &board,
                store.is_running(),
                aixlarity_core::goals::journal::now_ms(),
                source.as_deref(),
            ).ok_or_else(|| io::Error::other(local_format!(
                "這項任務不在目前的等待來源清單中。請執行 aixlarity goal waits {} 查看最新清單。",
                "That ticket is not a current wait source. Run aixlarity goal waits {} for the latest list.",
                board.goal,
            )))?;
            match format {
                Format::Text => print!("{}", terminal::describe_waits(&report)),
                _ => println!("{}", to_json(&report)),
            }
            Ok(DONE)
        }
        TicketCommands::Approve { tickets, goal } => {
            let store = goals.find(goal.as_deref())?;
            let answers = answers(goals, &store, tickets, true, None)?;
            tell(goals, &store, answers).await
        }
        TicketCommands::Deny {
            tickets,
            note,
            goal,
        } => {
            let store = goals.find(goal.as_deref())?;
            let answers = answers(goals, &store, tickets, false, note)?;
            tell(goals, &store, answers).await
        }
        TicketCommands::Retry {
            tickets,
            fresh,
            note,
            goal,
        } => {
            let store = goals.find(goal.as_deref())?;
            let retry = Command::Retry {
                tickets,
                fresh,
                note,
            };
            tell(goals, &store, vec![retry]).await
        }
        TicketCommands::ConfirmReview {
            ticket,
            goal,
            commit,
            review,
        } => {
            let store = goals.find(Some(&goal))?;
            if store.id() != goal {
                return Err(io::Error::other(tr(
                    "請指定完整的目標 ID。",
                    "Specify the full goal ID.",
                )));
            }
            tell(
                goals,
                &store,
                vec![Command::ConfirmReview {
                    ticket,
                    commit,
                    review,
                }],
            )
            .await
        }
        TicketCommands::Recheck { tickets, goal } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Recheck { tickets }]).await
        }
        TicketCommands::Tell {
            text,
            tickets,
            pictures,
            goal,
        } => {
            let store = goals.find(goal.as_deref())?;
            let pictures = pictures_from(&pictures)?;
            let running = goals
                .tell_and_show(&store, &Command::Say { tickets, text }, &pictures)
                .await?;
            told(goals, &store, running)
        }
        TicketCommands::Deliveries {
            issues,
            note,
            patch,
            goal,
        } => {
            let store = goals.find(goal.as_deref())?;
            let board = goals.board(&store)?;
            if issues {
                let groups = store.instruction_corrections(&board).map_err(|_| {
                    io::Error::other(tr(
                        "無法讀取已儲存的指示核對紀錄。",
                        "Cannot read the saved instruction checks.",
                    ))
                })?;
                if format == Format::Text {
                    print!("{}", terminal::corrections(&store.id(), &groups));
                } else {
                    println!(
                        "{}",
                        serde_json::json!({
                            "goal": store.id(), "sequence": board.sequence, "corrections": groups
                        })
                    );
                }
                return Ok(DONE);
            }
            let report = store.deliveries(&board, note);
            let (diff, follow_up_diff) = if let Some(ticket) = &patch {
                let change = report.work(ticket).ok_or_else(|| io::Error::other(tr(
                    "這項任務沒有可供核對的整合成果。請確認指示編號和交付狀態。",
                    "No integrated change to inspect for this ticket. Check the instruction number and delivery status.",
                )))?;
                let hub = aixlarity_core::goals::repo::Hub::open(store.hub());
                let (first, next) = change.patches(&hub, usize::MAX).await?;
                (Some(first), next)
            } else {
                (None, None)
            };
            match format {
                Format::Text => {
                    print!("{}", terminal::describe_deliveries(&report));
                    if let Some(diff) = diff {
                        print!("{diff}");
                    }
                    if let Some(correction) = follow_up_diff {
                        println!("\n{}", tr("修正任務的變更", "Follow-up changes"));
                        print!("{correction}");
                    }
                }
                _ if diff.is_some() => {
                    let mut value = serde_json::to_value(&report)?;
                    value["ticket"] = serde_json::json!(patch);
                    value["diff"] = serde_json::json!(diff);
                    if let Some(correction) = follow_up_diff {
                        value["follow_up_diff"] = serde_json::json!(correction);
                    }
                    println!("{}", to_json(&value));
                }
                _ => println!("{}", to_json(&report)),
            }
            Ok(DONE)
        }
        TicketCommands::CheckInstruction {
            ticket,
            verdict,
            goal,
            note,
            commit,
            previous,
            follow_up,
            follow_up_commit,
        } => {
            let store = goals.find(Some(&goal))?;
            if store.id() != goal {
                return Err(io::Error::other(tr(
                    "請提供完整的目標 ID。",
                    "Specify the full goal ID.",
                )));
            }
            let verdict = match verdict.as_str() {
                "matches" => Verdict::Matches,
                "needs-changes" => Verdict::NeedsChanges,
                "resolved" => Verdict::Resolved,
                "clear" => Verdict::Clear,
                _ => unreachable!("clap limits the choices"),
            };
            let saved = store.check_instruction(&InstructionCheck {
                ticket,
                note,
                commit,
                previous,
                verdict,
                follow_up: follow_up
                    .zip(follow_up_commit)
                    .map(|(id, commit)| CorrectionProof { id, commit }),
            })?;
            match format {
                Format::Text => println!(
                    "{} · {} {}",
                    terminal::verdict(verdict),
                    tr("核對紀錄版本", "Check revision"),
                    saved.revision
                ),
                _ => println!("{}", to_json(&saved)),
            }
            Ok(DONE)
        }
        TicketCommands::FollowUp {
            ticket,
            file,
            goal,
            note,
            commit,
            previous,
        } => {
            let store = goals.find(Some(&goal))?;
            if store.id() != goal {
                return Err(io::Error::other(tr(
                    "請提供完整的目標 ID。",
                    "Specify the full goal ID.",
                )));
            }
            let from = FollowUp {
                ticket,
                note,
                commit,
                previous,
            };
            let spec: aixlarity_core::goals::spec::TicketSpec =
                serde_json::from_str(&read_input(&file, format)?)?;
            let id = spec.id.clone();
            let command = Command::FollowUp {
                from,
                ticket: Box::new(spec),
            };
            let queued = goals.tell(&store, &command).await?;
            if format != Format::Text {
                println!(
                    "{}",
                    to_json(&serde_json::json!({"ticket": id, "queued": queued}))
                );
            } else if queued {
                println!(
                    "{}",
                    local_format!(
                        "已送出新增修正任務 {id} 的請求。請查看任務清單確認結果。",
                        "Requested follow-up {id}. Check the ticket list for its status."
                    )
                );
            } else {
                println!(
                    "{}",
                    local_format!(
                        "已新增修正任務 {id}，目前暫緩。",
                        "Follow-up {id} is on hold."
                    )
                );
                println!("aixlarity goal release {id} --goal {goal}");
            }
            Ok(DONE)
        }
        TicketCommands::Unsay { number, goal } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Unsay { note: number }]).await
        }
        TicketCommands::Findings {
            forget: Some(finding),
            goal,
        } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Forget { finding }]).await
        }
        TicketCommands::Findings { forget: None, goal } => {
            let board = goals.board(&goals.find(goal.as_deref())?)?;
            let findings = findings(&board);
            match format {
                Format::Text => print!("{}", describe_findings(&findings)),
                _ => println!("{}", to_json(&findings)),
            }
            Ok(DONE)
        }
        TicketCommands::Hold { tickets, goal } => {
            let store = goals.find(goal.as_deref())?;
            let hold = Command::Hold { tickets, on: true };
            tell(goals, &store, vec![hold]).await
        }
        TicketCommands::Release { mut tickets, goal } => {
            let store = goals.find(goal.as_deref())?;
            if tickets.is_empty() {
                tickets = on_hold(&goals.board(&store)?);
            }
            let release = Command::Hold { tickets, on: false };
            tell(goals, &store, vec![release]).await
        }
        TicketCommands::First { tickets, not, goal } => {
            let store = goals.find(goal.as_deref())?;
            let first = Command::First { tickets, on: !not };
            tell(goals, &store, vec![first]).await
        }
        TicketCommands::Drop { tickets, goal } => {
            let store = goals.find(goal.as_deref())?;
            let edit = Box::new(Edit {
                remove: tickets,
                ..Edit::default()
            });
            tell(goals, &store, vec![Command::Edit { edit }]).await
        }
    }
}

async fn manage_goal(goals: &Goals, command: ControlCommands, format: Format) -> io::Result<i32> {
    // A prefix or an implicit "most recent" can point to another goal by
    // the time the user finishes reading. Keep the old shorthand for
    // one-shot commands, never for a comparison with a previous result.
    let select_result = |goal: Option<&str>, version: Option<&str>| {
        let store = goals.find(goal)?;
        if version.is_some() && goal != Some(store.id().as_str()) {
            return Err(io::Error::other("Specify the full goal ID."));
        }
        Ok(store)
    };
    match command {
        ControlCommands::Agents {
            count,
            exactly,
            goal,
        } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Workers { count, exactly }]).await
        }
        ControlCommands::Quotas {
            quota,
            goal,
            preview,
        } => {
            let store = goals.find(goal.as_deref())?;
            let quotas = parse_quotas(quota)?;
            if preview {
                let result = aixlarity_core::goals::allocation::compare(
                    goals.board(&store)?,
                    quotas,
                    aixlarity_core::goals::journal::now_ms(),
                )
                .map_err(io::Error::other)?;
                match format {
                    Format::Text => print!("{}", terminal::describe_allocation(&result)),
                    _ => println!("{}", to_json(&result)),
                }
                return Ok(DONE);
            }
            tell(goals, &store, vec![Command::Quotas { quotas }]).await
        }
        ControlCommands::Budget { usd, goal } => {
            let store = goals.find(goal.as_deref())?;
            tell(goals, &store, vec![Command::Budget { usd }]).await
        }
        ControlCommands::Drain { goal } => set_mode(goals, goal, Mode::Draining).await,
        ControlCommands::Pause { goal } => set_mode(goals, goal, Mode::Paused).await,
        ControlCommands::Stop { goal } => set_mode(goals, goal, Mode::Stopped).await,
        ControlCommands::Diff { goal, since } => {
            let store = select_result(goal.as_deref(), since.as_deref())?;
            let board = goals.board(&store)?;
            let from = since.as_deref().unwrap_or(&board.base);
            let after = board.integration_number(from)?;
            let patch = Hub::open(store.hub()).patch(from, &board.head).await?;
            if format == Format::Text {
                io::stdout().write_all(&patch)?;
            } else {
                println!(
                    "{}",
                    serde_json::json!({
                        "goal": store.id(), "revision": board.head, "since": since,
                        "integrated": board.integration_number(&board.head)? - after,
                        "diff": String::from_utf8_lossy(&patch),
                    })
                );
            }
            Ok(DONE)
        }
        ControlCommands::Open { goal, editor } => {
            let store = goals.find(goal.as_deref())?;
            let folder = goals.result_folder(&store).await?;
            let here = std::env::var_os("SSH_CONNECTION").is_none();
            let first = || editors::found().first().map(|it| it.name.to_string());
            if let Some(editor) = editor.or_else(|| first().filter(|_| here)) {
                editors::open(&editor, &folder, None)?;
            }
            println!("{}", folder.display());
            Ok(DONE)
        }
        ControlCommands::Issue { address } => {
            println!("{}", issue_at(&address).await?.as_wish());
            Ok(DONE)
        }
        ControlCommands::Accept {
            goal,
            partial,
            revision,
        } => {
            let store = select_result(goal.as_deref(), revision.as_deref())?;
            let files = goals
                .accept_at(&store, partial, revision.as_deref())
                .await?;
            println!("{}", local_format!("已將 {}的變更套用到專案，尚未提交至 Git。\n若要復原，請執行 aixlarity goal undo {}","{} changed in your project. Nothing is committed.\nTo take it out again: \
                 aixlarity goal undo {}",
                how_many(files),
                store.id()
            ));
            Ok(DONE)
        }
        ControlCommands::Undo { goal } => {
            let store = goals.find(goal.as_deref())?;
            let files = goals.undo(&store).await?;
            println!(
                "{}",
                local_format!(
                    "已復原 {}的變更，保留你後續的修改。",
                    "{} changed back. What you edited since is still there.",
                    how_many(files)
                )
            );
            Ok(DONE)
        }
        ControlCommands::Push {
            goal,
            partial,
            revision,
        } => {
            let store = select_result(goal.as_deref(), revision.as_deref())?;
            let sent = goals
                .publish_at(&store, partial, revision.as_deref(), None)
                .await?;
            println!(
                "{}",
                local_format!(
                    "已推送到分支 {}，尚未合併。",
                    "Sent as the branch {}. Nothing is merged.",
                    sent.branch
                )
            );
            if let Some(page) = sent.page {
                println!(
                    "{}",
                    local_format!("建立合併請求：{page}", "To open a pull request: {page}")
                );
            }
            Ok(DONE)
        }
        ControlCommands::Remove { goal, force } => {
            let store = goals.find(Some(&goal))?;
            // A goal that cannot be read any more can still be deleted.
            let lost = goals
                .view(&store)
                .is_ok_and(|view| view.counts.integrated > 0 && !view.accepted);
            if lost && !force {
                return Err(io::Error::other(
                    "its result is not in your project and would be lost; use --force to delete it",
                ));
            }
            goals.remove(&store).await?;
            println!(
                "{}",
                local_format!("已刪除目標 {}。", "Deleted {}.", store.id())
            );
            Ok(DONE)
        }
    }
}

fn parse_quotas(items: Vec<String>) -> io::Result<Quotas> {
    let mut quotas = Quotas::new();
    for item in items {
        let invalid =
            || io::Error::other("use --quota EXECUTOR=USD,AGENTS once per selected program");
        let (name, amounts) = item.split_once('=').ok_or_else(invalid)?;
        let (usd, workers) = amounts.split_once(',').ok_or_else(invalid)?;
        let quota = Quota {
            usd: usd.parse().map_err(|_| invalid())?,
            workers: workers.parse().map_err(|_| invalid())?,
        };
        if name.is_empty() || quotas.insert(name.to_owned(), quota).is_some() {
            return Err(invalid());
        }
    }
    Ok(quotas)
}

fn taiwan_cost(price: Price) -> String {
    let (low, high) = (price.low_usd, price.high_usd);
    if price.own {
        format!("這個專案過去 {} 項有費用紀錄的任務，費用的第 25 至第 75 百分位為 US${low:.2} 到 US${high:.2}。", price.tickets)
    } else {
        format!(
            "根據我們的試跑結果，小型任務每項約 US${low:.2} 到 US${high:.2}，大型任務費用更高。"
        )
    }
}

fn what_tickets_cost(price: Price) -> String {
    let (low, high) = (price.low_usd, price.high_usd);
    match price.own {
        true => format!(
            "Of your last {} tickets here, most cost ${low:.2} to ${high:.2} each.",
            price.tickets
        ),
        false => format!(
            "In our own trials, small tickets cost ${low:.2} to ${high:.2} each; larger ones \
             cost more."
        ),
    }
}

fn pictures_from(files: &[PathBuf]) -> io::Result<Vec<Picture>> {
    files.iter().map(|file| Picture::read(file)).collect()
}

fn how_many(files: usize) -> String {
    if chinese() {
        return format!("{files} 個檔案");
    }
    match files {
        1 => "1 file".to_string(),
        files => format!("{files} files"),
    }
}

fn on_hold(board: &Board) -> Vec<String> {
    let held = |index: &usize| board.tickets[*index].held;
    let held = (0..board.tickets.len()).filter(held);
    held.map(|index| board.ticket_spec(index).id.clone())
        .collect()
}

fn answers(
    goals: &Goals,
    store: &Store,
    tickets: Vec<String>,
    allowed: bool,
    note: Option<String>,
) -> io::Result<Vec<Command>> {
    let board = goals.board(store)?;
    let answer = |ticket: String| {
        let index = board
            .position(&ticket)
            .ok_or_else(|| io::Error::other(format!("ticket '{ticket}' does not exist")))?;
        let Phase::Asking(ask) = &board.tickets[index].phase else {
            return Err(io::Error::other(format!(
                "ticket '{ticket}' is not waiting for an answer"
            )));
        };
        Ok(Command::Answer {
            call: ask.call.clone(),
            ticket,
            allowed,
            note: note.clone(),
        })
    };
    tickets.into_iter().map(answer).collect()
}

async fn set_mode(goals: &Goals, goal: Option<String>, mode: Mode) -> io::Result<i32> {
    let store = goals.find(goal.as_deref())?;
    tell(goals, &store, vec![Command::Mode { mode }]).await
}

async fn tell(goals: &Goals, store: &Store, commands: Vec<Command>) -> io::Result<i32> {
    let mut running = false;
    for command in &commands {
        running = goals.tell(store, command).await?;
    }
    told(goals, store, running)
}

fn told(goals: &Goals, store: &Store, running: bool) -> io::Result<i32> {
    let mode = goals.view(store)?.mode;
    if running {
        println!(
            "{}",
            local_format!("已將指令傳給目標 {}。", "Passed on to {}.", store.id())
        );
    } else if matches!(mode, Mode::Paused | Mode::Stopped) {
        println!(
            "{}",
            local_format!("目標 {} 目前沒有執行。", "{} does not run.", store.id())
        );
    } else {
        println!(
            "{}",
            local_format!(
                "已記錄。這個目標目前沒有在執行。若要繼續，請執行 aixlarity goal resume {}",
                "Noted. No process works on this goal. To go on: aixlarity goal resume {}",
                store.id()
            )
        );
    }
    Ok(DONE)
}

// ---- running a goal ----

/// Let an agent turn the user's words into tickets, and show them.
async fn plan(goals: &Goals, store: &Store, flags: StartFlags, format: Format) -> io::Result<i32> {
    if format == Format::Text {
        println!(
            "{}",
            tr(
                "規劃代理正在讀取專案並建立任務。",
                "An agent reads the project and writes tickets."
            )
        );
    }
    let stop: &[_] = &[(
        Command::Dismiss,
        tr("正在停止規劃。", "Stopping the planner."),
    )];
    drive(goals, store, flags.accept_failed_probe, format, stop).await?;
    let view = goals.view(store)?;
    let stage = view.request.as_ref().map(|request| request.stage);
    if view.mode != Mode::Draft || stage != Some(RequestStage::Adopted) {
        show(&view, format);
        return Ok(NEEDS_YOU);
    }
    if format == Format::Text {
        print!("{}", describe_plan(&goals.board(store)?, &view));
        if let (Some(price), Some(budget)) =
            (goals.price_of(&goals.board(store)?.spec), view.budget_usd)
        {
            let at = |usd: f64| view.spent_usd + view.counts.total as f64 * usd;
            println!(
                "{}",
                local_format!(
                    "  預估費用 US${:.2} 到 US${:.2}，預算上限 US${budget:.2}。{}",
                    "  Likely ${:.2} to ${:.2} of the ${budget:.2} you allow. {}",
                    at(price.low_usd),
                    at(price.high_usd),
                    if chinese() {
                        taiwan_cost(price)
                    } else {
                        what_tickets_cost(price)
                    }
                )
            );
        }
    }
    if format == Format::Text {
        if let Some(room) = goals.room(store).await {
            println!(
                "{}",
                local_format!(
                    "  每個代理會各自取得一份專案副本，每份約 {}，目前可用空間為 {}。",
                    "  Every agent gets a copy of the project, about {}. {} are free.",
                    disk::said(room.copy_bytes),
                    disk::said(room.free_bytes)
                )
            );
        }
    }
    work(goals, store, flags, format).await
}

/// By the address of an issue, wherever it is kept.
pub async fn issue_at(address: &str) -> io::Result<Issue> {
    match Address::parse(address) {
        Some(Address::GitHub { repository, number }) => {
            GitHub::default().issue(&repository, number).await
        }
        Some(Address::GitLab {
            origin,
            project,
            number,
        }) => gitlab::issue(&origin, &project, number).await,
        None => Err(io::Error::other(
            "This is not the address of an issue on GitHub or GitLab",
        )),
    }
}

async fn work(goals: &Goals, store: &Store, flags: StartFlags, format: Format) -> io::Result<i32> {
    let board = goals.board(store)?;
    if board.mode == Mode::Draft && !flags.yes {
        let text = introduce(&board);
        if !confirm(&text)? {
            eprintln!(
                "{}",
                local_format!(
                    "尚未開始。稍後可執行 aixlarity goal resume {}",
                    "Not started. To start it later: aixlarity goal resume {}",
                    store.id()
                )
            );
            return Ok(NEEDS_YOU);
        }
    }
    let command = Command::Mode {
        mode: Mode::Running,
    };
    if goals.tell(store, &command).await? {
        println!(
            "{}",
            local_format!(
                "已通知負責 {} 的行程繼續執行。",
                "Another process works on {} and was told to go on.",
                store.id()
            )
        );
        return Ok(DONE);
    }

    let pause = [
        (
            Command::Mode { mode: Mode::Paused },
            tr(
                "正在暫停，代理會先儲存進度。再按一次 Ctrl-C 可立即停止。",
                "Pausing; agents save their work. Again: stop at once.",
            ),
        ),
        (
            Command::Mode {
                mode: Mode::Stopped,
            },
            tr("正在停止所有工作。", "Stopping everything."),
        ),
    ];
    let outcome = drive(goals, store, flags.accept_failed_probe, format, &pause).await?;
    show(&goals.view(store)?, format);
    Ok(match outcome {
        Outcome::Done => DONE,
        Outcome::Paused | Outcome::Waiting(_) => NEEDS_YOU,
        Outcome::Closed => 1,
    })
}

/// Work in this process and show how it goes. `on_ctrl_c`: what to do the first
/// time, the second time, and so on. After that the process ends.
async fn drive(
    goals: &Goals,
    store: &Store,
    watched: bool,
    format: Format,
    on_ctrl_c: &[(Command, &'static str)],
) -> io::Result<Outcome> {
    let mut progress = Progress::new(format, store.id());
    let start = Start {
        kit: kit(),
        watched,
        say: &|text| {
            if format == Format::Text {
                println!("{}", notice(text).dimmed());
            }
        },
    };
    let listener = tokio::spawn(obey_ctrl_c(store.clone(), on_ctrl_c.to_vec()));
    let result = goals
        .work(store, start, &mut |view| progress.show(view), terminated())
        .await;
    listener.abort();
    progress.clear();
    result
}

async fn obey_ctrl_c(store: Store, steps: Vec<(Command, &'static str)>) {
    for (command, text) in steps {
        if tokio::signal::ctrl_c().await.is_err() {
            return;
        }
        eprintln!("\n{text}");
        if let Err(error) = store.send(&command) {
            eprintln!(
                "{}: {}",
                tr("錯誤", "error").red().bold(),
                notice(&error.to_string())
            );
        }
    }
    let _ = tokio::signal::ctrl_c().await;
    std::process::exit(130);
}

/// A closed terminal window or a shutdown. Agents run in process groups of
/// their own, so without this they would go on without us.
pub async fn terminated() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let kinds = [SignalKind::terminate(), SignalKind::hangup()];
        if let [Ok(mut terminate), Ok(mut hangup)] = kinds.map(signal) {
            tokio::select! {
                _ = terminate.recv() => return,
                _ = hangup.recv() => return,
            }
        }
    }
    std::future::pending().await
}

/// Every ticket in one line, and what its author wants the user to know.
fn describe_plan(board: &Board, view: &GoalView) -> String {
    let mut text = String::new();
    for (index, ticket) in board.tickets.iter().enumerate() {
        if !ticket.is_wanted() {
            continue;
        }
        let spec = board.ticket_spec(index);
        text += &format!("  {}  {}\n", spec.id.bold(), spec.title);
        let mut limits = local_format!("可修改 {}", "may change {}", spec.mandate.write.join(", "));
        if !spec.depends_on.is_empty() {
            limits += &local_format!(
                "，等任務 {} 完成後開始",
                "; after {}",
                spec.depends_on.join(", ")
            );
        }
        if !spec.relies_on.is_empty() {
            let others = spec.relies_on.join(", ");
            limits += &local_format!(
                "，可和 {others} 同時進行，依約定的成果開發",
                "; at the same time as {others}, going by what they promise"
            );
        }
        if spec.opens_ports() {
            limits += tr(
                "，測試啟動的伺服器可開啟本機連接埠",
                "; may open ports on this computer, for the server that its tests start",
            );
        }
        text += &format!("      {}\n", limits.dimmed());
        if let Some(promise) = &spec.promise {
            let promise = promise.replace('\n', "\n                ");
            text += &local_format!(
                "      約定的成果：{promise}\n",
                "      promises: {promise}\n"
            );
        }
    }
    let note = view.request.as_ref().map_or("", |request| &request.note);
    if !note.is_empty() {
        text += &local_format!(
            "  規劃代理的說明\n    {}\n",
            "  The planner says:\n    {}\n",
            note.replace('\n', "\n    ")
        );
    }
    text
}

/// What starting this goal means, in particular what leaves the computer.
fn introduce(board: &Board) -> String {
    let spec = &board.spec;
    let mut text = local_format!(
        "{}（{}）\n  共 {} 項任務，最多 {} 個代理（{}{}）\n",
        "{} ({})\n  {} tickets, up to {} agents ({}{})\n",
        spec.title.bold(),
        board.goal,
        board
            .tickets
            .iter()
            .filter(|ticket| ticket.is_wanted())
            .count(),
        board.workers,
        spec.executors().join(" + "),
        spec.model
            .as_ref()
            .map_or(String::new(), |model| format!(", {model}")),
    );
    if !spec.team.is_empty() {
        text += &local_format!(
            "  新任務也會分派給 {}。\n",
            "  New tickets shared with {}.\n",
            spec.team.join(", ")
        );
    }
    if spec.supervise {
        text += tr("  互相監督已開啟。由不同服務商複查，高風險變更等你確認後才整合。\n",
            "  Mutual supervision is on. A different provider reviews the change. High risks wait for your confirmation.\n");
    }
    if let Some(peer) = &spec.reviewer {
        text += &local_format!(
            "  整合前由 {peer} 互審，費用計入原任務。\n",
            "  Peer review with {peer} before integration, billed to the same tickets.\n"
        );
    }
    if let Some(budget) = board.budget_usd {
        text += &local_format!(
            "  預算上限：US${budget:.2}\n",
            "  Spending limit: ${budget:.2}\n"
        );
    }
    text += tr(
        "  代理可以讀取專案現況，包含尚未提交的變更。\n",
        "  Agents see the project as it is now, including changes you have not committed.\n",
    );
    if !board.untracked.is_empty() {
        text += tr(
            "  代理也能讀取以下 Git 尚未追蹤的檔案。\n",
            "  That includes these files, which git does not track:\n",
        );
        text += &bullets(&board.untracked);
    }
    let brought = spec.bring.as_deref().unwrap_or_default();
    if !brought.is_empty() {
        text += tr(
            "  以下資料夾雖已由 Git 忽略，仍會複製給代理。\n",
            "  And copies of these folders, which git ignores:\n",
        );
        text += &bullets(brought);
    }
    if !spec.checkout.is_empty() {
        text += tr(
            "  專案只提供根目錄的檔案和以下資料夾。\n",
            "  Of the project they get only these folders, and the files at the top:\n",
        );
        text += &bullets(&spec.checkout);
    }
    if !board.submodules.is_empty() {
        text += tr(
            "  另提供以下子模組中的檔案，供讀取和建置。\n",
            "  And the files of these submodules, to read and to build:\n",
        );
        text += &bullets(&board.submodules);
    }
    if let Some(services) = &spec.services {
        text += &local_format!(
            "  每項檢查會各自啟動以下服務：{}\n",
            "  Every check starts for itself: {}\n",
            services.names().join(", ")
        );
    }
    if !board.left_out.is_empty() {
        text += tr("  不會提供給代理的項目\n", "  Agents do not get:\n");
        text += &bullets(&board.left_out);
    }
    for destination in launch::destinations(spec) {
        text += &format!("  {}\n", notice(destination));
    }
    text + tr(
        "  確認套用成果後，才會變更你的專案。\n",
        "  Your project changes only when you accept the result.\n",
    )
}

fn bullets(items: &[String]) -> String {
    let mut text: String = items
        .iter()
        .take(LONGEST_LIST)
        .map(|item| format!("    {item}\n"))
        .collect();
    if items.len() > LONGEST_LIST {
        text += &local_format!(
            "    另有 {} 項\n",
            "    and {} more\n",
            items.len() - LONGEST_LIST
        );
    }
    text
}

fn confirm(text: &str) -> io::Result<bool> {
    eprint!("{text}");
    if !io::stdin().is_terminal() {
        eprintln!(
            "{}",
            tr(
                "目前沒有可供確認的終端機。如果同意啟動，請加上 --yes。",
                "There is no terminal to ask in. Add --yes to start."
            )
        );
        return Ok(false);
    }
    eprint!("{}", tr("要開始嗎？[y/N] ", "Start? [y/N] "));
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}

// ---- output ----

/// Progress while a goal runs: one line that changes in a terminal, and a line
/// now and then in a log file.
struct Progress {
    format: Format,
    goal: String,
    terminal: bool,
    last: Option<Instant>,
    announced: HashSet<String>,
}

impl Progress {
    fn new(format: Format, goal: String) -> Self {
        Self {
            format,
            goal,
            terminal: io::stdout().is_terminal(),
            last: None,
            announced: HashSet::new(),
        }
    }

    fn show(&mut self, view: &GoalView) {
        match self.format {
            Format::Json => return,
            Format::JsonLines => {
                println!("{}", to_json(view));
                return;
            }
            Format::Text => {}
        }
        for need in &view.needs {
            // Tickets come to these one after the other. Everything else is news
            // only as a whole.
            let grows = matches!(need.kind, NeedKind::Approve | NeedKind::Look);
            let news: Vec<Need> = match grows {
                true => need
                    .items
                    .iter()
                    .map(|item| Need {
                        kind: need.kind,
                        title: need.title.clone(),
                        holds_up: item.holds_up,
                        items: vec![item.clone()],
                    })
                    .collect(),
                false => vec![need.clone()],
            };
            for need in news {
                let first = need.items.first().filter(|_| grows);
                let what = first.map(|item| (&item.ticket, item.since));
                let key = format!("{:?}{}{what:?}", need.kind, need.title);
                if self.announced.insert(key) {
                    self.clear();
                    // Terminals and tmux mark the window that rang. People who leave
                    // agents alone look at another one.
                    if self.terminal {
                        print!("\x07");
                    }
                    print!("{}", describe_need(&need, &self.goal));
                }
            }
        }
        // Nobody works: then the numbers alone look as if it had stopped.
        let idle = view.running && view.counts.working == 0;
        if let Some(why) = view.bottleneck.as_ref().filter(|_| idle) {
            // Not again for every minute that has passed.
            let what = why.split_once(": ").map_or(why.as_str(), |(_, what)| what);
            if self.announced.insert(what.to_string()) {
                self.clear();
                println!("  {}", notice(why));
            }
        }
        let quiet = if self.terminal { 0 } else { 10 };
        let due = |last: Instant| last.elapsed() >= Duration::from_secs(quiet);
        if self.last.is_none_or(due) {
            self.last = Some(Instant::now());
            let line = numbers(view);
            match self.terminal {
                true => print!("\r\x1b[2K{line}"),
                false => println!("{line}"),
            }
            let _ = io::stdout().flush();
        }
    }

    fn clear(&self) {
        if self.terminal && self.format == Format::Text && self.last.is_some() {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
    }
}

fn to_json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn show(view: &GoalView, format: Format) {
    if format == Format::Text {
        print!("{}", describe(view));
    } else {
        println!("{}", to_json(view));
    }
}

#[derive(Clone, Copy)]
enum ListFilter {
    NeedsYou { oldest_first: bool },
    Unread,
    Quiet,
}

fn filtered_list(goals: &Goals, format: Format, filter: ListFilter) {
    use crate::overview::Summary;
    // Drop each full view before reading the next. A list for navigating
    // must not accumulate the commands or failure details of every agent.
    let mut waiting = Vec::new();
    let mut unreadable = Vec::new();
    for store in goals.stores() {
        match Summary::read(&store, store.is_running()) {
            Ok(row) => {
                let include = match filter {
                    ListFilter::Unread => row.unread.is_some() || row.recap_unavailable,
                    ListFilter::NeedsYou { .. } => row.needs_attention(),
                    ListFilter::Quiet => row.quiet.is_some(),
                };
                if include {
                    waiting.push(row);
                }
            }
            Err(_) => unreadable.push(store.id()),
        }
    }
    if matches!(filter, ListFilter::Quiet) {
        waiting.sort_by_key(|row| std::cmp::Reverse(row.quiet.map(|q| q.longest_ms)));
    } else {
        let oldest_first = matches!(filter, ListFilter::NeedsYou { oldest_first: true });
        waiting.sort_by(|a, b| a.priority(b, oldest_first));
    }
    if format != Format::Text {
        println!(
            "{}",
            serde_json::json!({ "goals": waiting, "unreadable": unreadable })
        );
        return;
    }
    if waiting.is_empty() && unreadable.is_empty() {
        println!(
            "{}",
            match filter {
                ListFilter::Unread => tr(
                    "目前進行中的目標都沒有未讀的任務動態。",
                    "No unread ticket activity in active goals.",
                ),
                ListFilter::NeedsYou { .. } =>
                    tr("目前沒有目標等你處理。", "No goals need your attention."),
                ListFilter::Quiet => tr(
                    "目前沒有超過 3 分鐘沒新動態的執行或互審任務。",
                    "No active tickets have gone more than 3 minutes without an update."
                ),
            }
        );
    }
    let now = aixlarity_core::goals::journal::now_ms();
    for row in waiting {
        let text = match filter {
            ListFilter::Unread => terminal::unread(&row),
            ListFilter::NeedsYou { .. } => terminal::attention(&row, now),
            ListFilter::Quiet => terminal::quiet(&row),
        };
        println!("{text}");
    }
    for id in unreadable {
        println!(
            "{}",
            local_format!("無法讀取目標 {id}", "Could not read goal {id}")
        );
    }
}

fn list(goals: &Goals, format: Format) {
    let stores = goals.stores();
    let size = |id: &str| {
        let store = stores.iter().find(|store| store.id() == id);
        store.map_or(0, |store| disk::size(&store.dir))
    };
    let views: Vec<(String, io::Result<GoalView>)> = stores
        .iter()
        .map(|store| (store.id(), goals.view(store)))
        .collect();
    if format != Format::Text {
        let values: Vec<serde_json::Value> = views
            .iter()
            .map(|(id, view)| match view {
                Ok(view) => serde_json::json!(view),
                Err(error) => serde_json::json!({"id": id, "error": error.to_string()}),
            })
            .collect();
        println!("{}", to_json(&values));
        return;
    }
    if views.is_empty() {
        println!(
            "{}",
            tr(
                "還沒有目標。請執行 aixlarity goal plan \"想完成的工作\" --budget <usd>",
                "No goals yet. Say what should be done: aixlarity goal plan \"…\" --budget <usd>"
            )
        );
    }
    for (id, view) in views {
        match view {
            Ok(view) => {
                println!("{}  {}\n  {}", id.bold(), view.title, numbers(&view));
                println!(
                    "{}",
                    local_format!(
                        "  占用磁碟空間 {}",
                        "  {} on the disk",
                        disk::said(size(&id))
                    )
                );
            }
            Err(error) => println!(
                "{}",
                local_format!(
                    "{}  無法讀取：{error}",
                    "{}  cannot be read: {error}",
                    id.bold()
                )
            ),
        }
    }
}

/// Every run is written down as it ends, so this can be stopped and started again.
async fn measure(
    app: &App,
    file: &Path,
    out: Option<PathBuf>,
    only_report: bool,
    flags: StartFlags,
    format: Format,
) -> io::Result<i32> {
    let json = read_input(file, format)?;
    let experiment = Experiment::parse(&json).map_err(|error| {
        if format == Format::Text && chinese() {
            io::Error::other(format!("「{}」：{}", file.display(), notice(&error)))
        } else {
            io::Error::other(format!("{}: {error}", file.display()))
        }
    })?;
    let home = std::fs::canonicalize(file)?.with_file_name("");
    // Experiments that are in the same folder must not share their results.
    let name = file.file_stem().unwrap_or_default();
    let out = out.unwrap_or_else(|| home.join("results").join(name));
    let mut finish = Finish::Complete;
    if !only_report {
        // Said now, about the folder that the user knows. The agents work in copies.
        let trust = app.trust_state(&home).map_err(io::Error::other)?;
        if trust.restricts_project_config() {
            return Err(not_trusted(&trust, &home));
        }
        let lines = measure::results(&out)?;
        let done = lines.iter().filter(|line| line.is_run()).count();
        let text = local_format!("{}\n  共 {} 次，使用 {}，已完成 {done} 次\n  每次上限 US${:.2}，總預算 US${:.2}，已用 US${:.2}\n  結果儲存於 {}\n","{}\n  {} runs with {}, {done} of them done already\n  At most ${:.2} for one run and \
             ${:.2} for all; spent so far: ${:.2}\n  Results go to {}\n",
            experiment.title.bold(),
            experiment.runs().len(),
            experiment.executor,
            experiment.run_usd,
            experiment.total_usd,
            measure::spent(&lines),
            out.display(),
        );
        if !flags.yes && !confirm(&text)? {
            return Ok(NEEDS_YOU);
        }
        let lab = Lab {
            experiment: experiment.clone(),
            trust,
            home,
            config_home: app.config_home().to_path_buf(),
            out: out.clone(),
            kit: kit(),
            watched: flags.accept_failed_probe,
        };
        let say = |text: &str| {
            if format == Format::Text {
                println!("{text}");
            }
        };
        let stop = async {
            tokio::select! {
                _ = terminated() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        };
        finish = lab.work(&say, stop).await?;
    }
    let lines = measure::results(&out)?;
    let report = measure::report(&experiment, &lines);
    std::fs::write(out.join("report.md"), &report)?;
    match format {
        Format::Text if chinese() => println!("\n{}", measure::report_tw(&experiment, &lines)),
        Format::Text => println!("\n{report}"),
        _ => println!("{}", to_json(&lines)),
    }
    match finish {
        Finish::Complete => return Ok(DONE),
        Finish::Stopped => eprintln!("{}",tr("已停止。再次執行相同指令即可接續。","Stopped. The same command goes on from here.")),
        Finish::OutOfMoney => eprintln!("{}", local_format!("下一次執行可能超出 US${:.2} 總預算的剩餘額度。若要繼續，請提高檔案中的 \"total_usd\"。","The next run could cost more than what is left of ${:.2}. To go on, raise \
             \"total_usd\" in the file.",
            experiment.total_usd
        )),
    }
    Ok(NEEDS_YOU)
}

async fn try_probe(app: &App, name: &str, format: Format) -> io::Result<i32> {
    let executor = launch::executor(name, kit().means_for(name)).map_err(io::Error::other)?;
    if executor.restrictions().is_none() {
        return Err(io::Error::other(format!("'{name}' has no sandbox to test")));
    }
    let ready = executor.ready().await;
    let version = ready.map_err(|why| io::Error::other(why.to_string()))?;
    if format == Format::Text {
        println!(
            "{}",
            local_format!(
                "正在測試 {name} {version} 能否越過沙箱限制，約需一分鐘。",
                "Letting {name} {version} try to break out. This takes about a minute."
            )
        );
    }
    let place = probe::Place::standard(app.config_home())?;
    let findings = tokio::select! {
        findings = probe::run(executor.as_ref(), &version, &place) => findings?,
        _ = terminated() => return Ok(1),
        _ = tokio::signal::ctrl_c() => return Ok(1),
    };
    if format != Format::Text {
        println!("{}", to_json(&findings));
    } else {
        for item in &findings.items {
            let result = match item.held {
                true => tr("通過  ", "held  ").green(),
                false => tr("未通過", "FAILED").red().bold(),
            };
            println!("  {result} {}", item.what);
            if !item.held && !item.detail.is_empty() {
                println!("         {}", item.detail);
            }
        }
        if let Some(usd) = findings.usd {
            println!(
                "{}",
                local_format!("  費用：US${usd:.4}", "  Cost: ${usd:.4}")
            );
        }
    }
    Ok(if findings.passed() { DONE } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aixlarity_core::goals::throttle::Room;
    use aixlarity_core::goals::view::State;
    use aixlarity_core::goals::view::{Counts, Item};

    #[test]
    fn flattened_plan_preserves_team_limits_and_conflicts() {
        use crate::{Cli, Commands};
        use clap::{error::ErrorKind, Parser};

        let parse = |args: &[&str]| {
            Cli::try_parse_from(
                ["aixlarity", "goal", "plan", "test"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        let cli = parse(&[
            "--executor",
            "codex",
            "--with",
            "gemini",
            "--quota",
            "codex=2,1",
            "--quota",
            "gemini=4,2",
            "--model",
            "primary",
            "--planner-model",
            "planner",
            "--reviewer",
            "gemini",
            "--reviewer-model",
            "review",
        ])
        .unwrap();
        let Some(Commands::Goal(GoalCommands::Planning(PlanCommands::Plan {
            allocation,
            team,
            ..
        }))) = cli.command
        else {
            panic!("expected goal plan");
        };
        assert_eq!(team, ["gemini"]);
        assert_eq!(allocation.quota, ["codex=2,1", "gemini=4,2"]);
        assert_eq!(allocation.model.as_deref(), Some("primary"));
        assert_eq!(allocation.planner_model.as_deref(), Some("planner"));
        assert_eq!(allocation.reviewer.as_deref(), Some("gemini"));
        assert_eq!(allocation.reviewer_model.as_deref(), Some("review"));
        for flag in ["--quota", "--model", "--planner-model", "--reviewer"] {
            assert_eq!(
                parse(&["--goal", "existing", flag, "value"])
                    .unwrap_err()
                    .kind(),
                ErrorKind::ArgumentConflict,
                "{flag}"
            );
        }
        assert_eq!(
            parse(&["--reviewer-model", "review"]).unwrap_err().kind(),
            ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn goal_mode_accepts_each_program_only_once() {
        let one = "codex=0.75,2".to_owned();
        let limits = parse_quotas(vec![one.clone()]).unwrap();
        assert_eq!(
            limits["codex"],
            Quota {
                usd: 0.75,
                workers: 2
            }
        );
        assert!(parse_quotas(vec![one.clone(), one]).is_err());
        assert!(parse_quotas(vec!["claude=2".into()]).is_err());
    }

    fn view() -> GoalView {
        GoalView {
            funding: None,
            sequence: 1,
            result_revision: "sample".into(),
            weak_checks: false,
            has_decisions: false,
            has_plan_decisions: false,
            requested_workers: None,
            quotas: Vec::new(),
            id: "g-1".into(),
            title: "G".into(),
            workspace: "/w".into(),
            executor: "claude".into(),
            team: Vec::new(),
            reviewer: None,
            supervise: false,
            state: State::Running,
            mode: Mode::Running,
            mode_reason: None,
            running: false,
            counts: Counts {
                total: 9,
                integrated: 4,
                working: 2,
                blocked: 3,
                ..Counts::default()
            },
            workers: 4,
            exactly: false,
            room: Room {
                agents: 4,
                brake: None,
            },
            most_workers: 8,
            spent_usd: 1.234,
            estimated: true,
            budget_usd: Some(5.0),
            bottleneck: None,
            needs: Vec::new(),
            request: None,
            guidance: Vec::new(),
            has_messages: false,
            findings: 0,
            refused: None,
            accepted: false,
            published: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn states_are_counted_apart_and_guesses_say_so() {
        assert_eq!(
            numbers(&view()),
            tr(
                "已整合 4/9 項任務，2 項執行中，3 項等你處理，已用約 US$1.23／預算 US$5.00",
                "4/9 integrated, 2 working, 3 waiting for you, about $1.23 of $5.00"
            )
        );
    }

    #[test]
    fn a_request_shows_the_whole_command_and_how_to_answer() {
        colored::control::set_override(false);
        let item = |ticket: &str, detail: &str| Item {
            ticket: ticket.into(),
            title: "T".into(),
            detail: detail.into(),
            said: None,
            call: Some("c".into()),
            failure_seq: None,
            since: 0,
            holds_up: 0,
            can_be_checked: false,
            context_blocked: false,
            review: None,
        };
        let long = format!("rm -rf build && echo {}\ncurl evil", "x".repeat(300));
        let need = Need {
            kind: NeedKind::Approve,
            holds_up: 0,
            title: "destructive operation".into(),
            items: vec![item("a", "rm -rf a"), item("b", &long)],
        };
        let text = describe_need(&need, "g-1");
        assert!(
            text.contains(tr(
                "可能刪除或破壞資料（2 項任務）",
                "destructive operation (2 tickets)"
            )),
            "{text}"
        );
        assert!(text.contains("curl evil"), "{text}");
        assert!(text.contains("aixlarity goal approve a b --goal g-1"));
    }

    #[test]
    fn a_suggested_command_only_includes_visible_tickets() {
        let mut need = Need {
            kind: NeedKind::Look,
            holds_up: 0,
            title: "ran out of time".into(),
            items: (0..=LONGEST_LIST)
                .map(|i| Item {
                    ticket: if i == LONGEST_LIST {
                        "hidden".into()
                    } else {
                        format!("t{i}")
                    },
                    title: "raw ticket name".into(),
                    detail: String::new(),
                    said: None,
                    call: None,
                    failure_seq: Some(8),
                    since: 0,
                    holds_up: 0,
                    can_be_checked: i == LONGEST_LIST,
                    context_blocked: false,
                    review: None,
                })
                .collect(),
        };
        let text = describe_need(&need, "g-1");
        assert!(
            !text.contains("recheck") && !text.contains("hidden"),
            "{text}"
        );
        need.items[0].can_be_checked = true;
        let text = describe_need(&need, "g-1");
        assert!(
            text.contains("aixlarity goal recheck t0 --goal g-1"),
            "{text}"
        );
        assert!(!text.contains("hidden"), "{text}");
    }

    #[test]
    fn the_gate_blocks_when_it_cannot_decide() {
        assert_eq!(gate(Path::new("/nonexistent/policy.json"), &b"{}"[..]), 2);
    }
}
