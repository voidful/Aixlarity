mod codespace;
mod desktop;
mod door;
mod feedback;
mod goal;
mod goal_service;
mod help;
mod http;
mod messages;
mod mobile;
mod oversight;
mod overview;
mod project_service;
mod share;
mod ui;
mod usage;

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process;

use aixlarity_core::agent::PermissionLevel;
use aixlarity_core::config::SandboxPolicy;
use aixlarity_core::locale::{chinese, text as tr};
use aixlarity_core::providers::ProviderScope;
use aixlarity_core::trust::TrustRuleKind;
use aixlarity_core::{App, AppCommand, ExecOptions};
use clap::{Parser, Subcommand};
use colored::Colorize;

/// Aixlarity — coordinate multiple AI agents on one project
#[derive(Parser, Debug)]
#[command(name = "aixlarity", version, about, long_about = None)]
struct Cli {
    /// Return output in JSON format
    #[arg(long, global = true)]
    json: bool,

    /// Return output as JSON Lines
    #[arg(long, global = true)]
    jsonl: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Check agent instructions and proposed changes without modifying the project
    Audit(oversight::AuditArgs),

    /// Check a returned message from standard input without forwarding or saving it
    Handoff(oversight::HandoffArgs),

    /// Measure model metadata, benign refusals, task quality and latency
    Canary(oversight::CanaryArgs),

    /// Show general overview of workspace and settings
    Overview,

    /// Print the optional task feedback link without opening a browser or sending data
    Feedback,

    /// Manage language model providers
    #[command(subcommand)]
    Providers(ProviderCommands),

    /// Reload custom workspace commands and skills
    #[command(name = "commands")]
    Catalog {
        #[command(subcommand)]
        cmd: CommandOps,
    },

    /// Manage workspace trust boundaries
    #[command(subcommand)]
    Trust(TrustCommands),

    /// List prompt checkpoints
    Checkpoints {
        #[command(subcommand)]
        cmd: CheckpointOps,
    },

    /// Manage execution sessions
    #[command(subcommand)]
    Sessions(SessionCommands),

    /// Execute a coding task with the selected provider
    Exec {
        /// Provider ID to use for execution
        #[arg(long)]
        provider: Option<String>,

        /// Sandbox strictness (off, read-only, workspace-write, container)
        #[arg(long, value_parser = parse_sandbox)]
        sandbox: Option<SandboxPolicy>,

        /// Specific skill to enforce
        #[arg(long)]
        skill: Option<String>,

        /// Create a checkpoint before executing
        #[arg(long)]
        checkpoint: bool,

        /// Resume from a specific session ID
        #[arg(long, conflicts_with = "fork")]
        resume: Option<String>,

        /// Fork from a specific session ID
        #[arg(long)]
        fork: Option<String>,

        /// Do not persist this session
        #[arg(long)]
        no_session: bool,

        /// Do not print the constructed prompt
        #[arg(long)]
        no_prompt: bool,

        /// Permission level: suggest, auto-edit, full-auto
        #[arg(long, default_value = "auto-edit")]
        permission: String,

        /// Disable streaming output
        #[arg(long)]
        no_stream: bool,

        /// Auto-commit changes to git after execution
        #[arg(long)]
        git: bool,

        /// Preview the execution plan without running the agent
        #[arg(long)]
        plan: bool,

        /// The task instruction to execute
        #[arg(required = true)]
        task: Vec<String>,
    },

    /// Let many agents work on this project at the same time
    #[command(subcommand)]
    Goal(goal::GoalCommands),

    /// Share one goal's counters and limited controls with your phone until Ctrl-C
    Mobile(mobile::Options),

    /// Open the screen for many agents in your browser
    Ui {
        /// Port on this computer; default: 4767, or any if that is taken
        #[arg(long)]
        port: Option<u16>,
        /// Only print the link
        #[arg(long)]
        no_open: bool,
        /// Go on when this terminal is closed
        #[arg(long, conflicts_with = "port")]
        background: bool,
        /// End it, wherever it was started
        #[arg(long, conflicts_with_all = ["port", "background"])]
        stop: bool,
        /// The address under which your own tunnel shows it to your other devices, for
        /// example of `tailscale serve`. Kept for the next time
        #[arg(long, value_name = "https://…", conflicts_with = "stop")]
        at: Option<String>,
        #[arg(long, hide = true)]
        detached: bool,
    },

    /// The same screen in a window of its own, for an icon on the desktop
    App {
        /// Talk with a program that shows the window
        #[arg(long, hide = true)]
        shell: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ProviderCommands {
    /// List all registered and available providers
    List,
    /// View the currently active provider
    Current,
    /// Show details of a specific provider
    Show { id: String },
    /// Set the active provider
    Use {
        id: String,
        #[arg(long)]
        global: bool,
    },
    /// Run diagnostics on a provider API setup
    Doctor { id: Option<String> },
}

#[derive(Subcommand, Debug)]
enum CommandOps {
    /// Reload commands and skills configurations
    Reload,
}

#[derive(Subcommand, Debug)]
enum TrustCommands {
    /// View current trust status
    Status { path: Option<PathBuf> },
    /// Set a trust rule for a path
    Set { kind: String, path: Option<PathBuf> },
}

#[derive(Subcommand, Debug)]
enum CheckpointOps {
    /// List saved checkpoints
    List,
}

#[derive(Subcommand, Debug)]
enum SessionCommands {
    /// List historical sessions
    List,
    /// Details about a specific session
    Show { id: String },
    /// Replay structured events from a session
    Replay {
        id: String,
        #[arg(long)]
        turn: Option<usize>,
    },
    /// Fork a session into a new branch
    Fork { id: String },
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

fn main() -> anyhow::Result<()> {
    let cli = help::parse();
    if let Some(Commands::App { .. }) = cli.command {
        desktop::take_environment_of_shell();
    }
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    match runtime.enable_all().build()?.block_on(run(cli)) {
        Err(error) if chinese() => {
            eprintln!("錯誤：{}", messages::notice(&error.to_string()));
            process::exit(1);
        }
        result => result,
    }
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    if matches!(cli.command, Some(Commands::Feedback)) {
        feedback::print_link(cli.json || cli.jsonl);
        return Ok(());
    }
    // If no subcommand, enter REPL mode
    if cli.command.is_none() {
        return run_repl(cli.json, cli.jsonl).await;
    }

    let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let app = App::new(current_dir);
    let command = cli.command.unwrap();
    let needs_cages = matches!(
        command,
        Commands::Ui { .. } | Commands::App { .. } | Commands::Goal(_) | Commands::Mobile(_)
    );
    if cfg!(windows) && needs_cages {
        if chinese() {
            anyhow::bail!("代理指令需要沙箱。在 Windows 上，請改用 WSL2。在 PowerShell 執行以下指令，即可安裝並加入「開始」功能表。\n\n  irm https://aixlarity.com/install.ps1 | iex\n\n若無法使用 WSL2，可改用 GitHub Codespaces。");
        }
        anyhow::bail!(
            "Commands of agents need a sandbox, and Windows has none that fits. So Aixlarity \
             works in the Linux that comes with Windows (WSL2). This line, typed into \
             PowerShell, sets it up and puts it into the start menu:\n\n  \
             irm https://aixlarity.com/install.ps1 | iex\n\nWithout WSL2, use a GitHub codespace."
        );
    }
    if let Commands::Ui {
        port,
        no_open,
        background,
        stop,
        at,
        detached,
    } = command
    {
        if let Some(address) = at {
            share::arrives_at(&address)?;
        }
        let open = !no_open;
        return match (stop, background) {
            (true, _) => ui::stop().await,
            (_, true) => ui::run_in_background(app.current_dir(), open).await,
            _ => {
                let options = ui::Options {
                    port,
                    open,
                    detached,
                };
                ui::run(app.current_dir(), options).await
            }
        };
    }
    if let Commands::App { shell } = command {
        return desktop::run(shell).await;
    }
    if let Commands::Mobile(options) = command {
        return mobile::run(&app, options).await;
    }
    if let Commands::Handoff(args) = command {
        oversight::exit(oversight::handoff(&app, args, cli.json || cli.jsonl).await);
    }
    if let Commands::Audit(args) = command {
        oversight::exit(oversight::audit(&app, args, cli.json || cli.jsonl).await);
    }
    if let Commands::Canary(args) = command {
        oversight::exit(oversight::canary(&app, args, cli.json || cli.jsonl).await);
    }
    if let Commands::Goal(command) = command {
        let format = match (cli.jsonl, cli.json) {
            (true, _) => goal::Format::JsonLines,
            (_, true) => goal::Format::Json,
            _ => goal::Format::Text,
        };
        process::exit(goal::run(&app, command, format).await);
    }
    let app_command = map_command(command);

    match app.handle(app_command).await {
        Ok(output) => {
            if cli.jsonl {
                println!("{}", output.render_jsonl());
            } else if cli.json {
                println!("{}", output.render_json());
            } else {
                println!("{}", output.render());
            }
        }
        Err(error) => {
            eprintln!(
                "{}{}",
                tr("錯誤：", "error: ").red().bold(),
                messages::notice(&error.to_string())
            );
            process::exit(1);
        }
    }

    Ok(())
}

const INVALID_SANDBOX: &str = "Invalid sandbox. Use off, read-only, workspace-write or container.";

fn parse_sandbox(raw: &str) -> Result<SandboxPolicy, &'static str> {
    SandboxPolicy::parse(raw).ok_or_else(|| {
        tr(
            "請使用 off、read-only、workspace-write 或 container。",
            INVALID_SANDBOX,
        )
    })
}

// ---------------------------------------------------------------------------
// REPL — Interactive mode with rustyline
// ---------------------------------------------------------------------------

async fn run_repl(json: bool, jsonl: bool) -> anyhow::Result<()> {
    let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let app = App::new(current_dir.clone());

    println!(
        "{}",
        tr("Aixlarity 互動模式", "Aixlarity Interactive Mode")
            .cyan()
            .bold()
    );
    println!(
        "{}\n",
        tr(
            "輸入開發任務，或輸入 /help 查看指令。",
            "Enter your task or type /help for commands."
        )
    );

    // Show overview on start
    match app.handle(AppCommand::Overview).await {
        Ok(output) => println!("{}", output.render()),
        Err(e) => eprintln!(
            "{} {}",
            tr("警告：", "warning:").yellow(),
            messages::notice(&e.to_string())
        ),
    }
    println!();

    // Setup rustyline
    let history_path = dirs_home().join(".aixlarity").join("history.txt");
    let mut rl = match rustyline::DefaultEditor::new() {
        Ok(editor) => editor,
        Err(_) => {
            eprintln!(
                "{}",
                tr(
                    "警告：無法啟動 rustyline，改用基本輸入模式。",
                    "warning: rustyline init failed, falling back to basic input"
                )
                .yellow()
            );
            return run_repl_basic(&app, json, jsonl).await;
        }
    };

    // Load history
    if history_path.exists() {
        let _ = rl.load_history(&history_path);
    }

    loop {
        let readline = rl.readline(&format!("{} ", "aixlarity>".green().bold()));

        match readline {
            Ok(line) => {
                let input = line.trim();
                if input.is_empty() {
                    continue;
                }

                let _ = rl.add_history_entry(input);

                if !repl_line(&app, input, json, jsonl).await {
                    break;
                }
            }
            Err(rustyline::error::ReadlineError::Interrupted) => {
                println!(
                    "{}",
                    tr(
                        "\n已中斷。輸入 /quit 即可結束。",
                        "\nInterrupted. Type /quit to exit."
                    )
                    .dimmed()
                );
                continue;
            }
            Err(rustyline::error::ReadlineError::Eof) => {
                println!("{}", tr("\n再見！", "\nGoodbye!").dimmed());
                break;
            }
            Err(err) => {
                eprintln!(
                    "{}: {:?}",
                    tr("讀取輸入時發生錯誤", "readline error").red(),
                    err
                );
                break;
            }
        }
    }

    // Save history
    if let Some(parent) = history_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = rl.save_history(&history_path);

    Ok(())
}

/// Fallback REPL without rustyline (basic stdin)
async fn run_repl_basic(app: &App, json: bool, jsonl: bool) -> anyhow::Result<()> {
    let stdin = io::stdin();
    let mut line = String::new();

    loop {
        print!("{} ", "aixlarity>".green().bold());
        io::stdout().flush()?;
        line.clear();

        if io::BufRead::read_line(&mut stdin.lock(), &mut line)? == 0 {
            println!("{}", tr("\n再見！", "\nGoodbye!"));
            break;
        }
        if !repl_line(app, line.trim(), json, jsonl).await {
            break;
        }
    }
    Ok(())
}

// The fallback terminal must recognize exactly the same local commands.
// Otherwise /trust or /overview could unexpectedly go to a paid model.
fn local_command(input: &str) -> Option<AppCommand> {
    Some(match input {
        "/providers" => AppCommand::ProvidersList,
        "/trust" => AppCommand::TrustStatus { path: None },
        "/sessions" => AppCommand::SessionsList,
        "/overview" => AppCommand::Overview,
        _ => return None,
    })
}

async fn repl_line(app: &App, input: &str, json: bool, jsonl: bool) -> bool {
    match input {
        "" => return true,
        "/quit" | "/exit" | "/q" => {
            println!("{}", tr("再見！", "Goodbye!").dimmed());
            return false;
        }
        "/help" | "/h" => {
            print_repl_help();
            return true;
        }
        "/clear" => {
            print!("\x1B[2J\x1B[H");
            let _ = io::stdout().flush();
            return true;
        }
        _ => {}
    }
    if let Some(command) = local_command(input) {
        handle_repl_command(app, command, json, jsonl).await;
    } else {
        let exec_options = ExecOptions {
            input: input.to_string(),
            skill: None,
            persona: None,
            attachments: None,
            provider: None,
            sandbox: None,
            checkpoint: false,
            persist_session: true,
            resume_session: None,
            fork_session: None,
            print_prompt: true,
            permission: PermissionLevel::AutoEdit,
            stream: true,
            auto_git: false,
            plan_only: false,
            event_handler: None,
            stream_handler: None,
            approval_handler: None,
        };

        handle_repl_command(app, AppCommand::Exec(exec_options), json, jsonl).await;
        println!();
    }
    true
}

fn print_repl_help() {
    println!("{}", tr("可用指令", "Available commands:").bold());
    for (command, explanation) in [
        ("/help, /h", tr("顯示這份說明", "Show this help")),
        ("/quit, /exit, /q", tr("結束互動模式", "Exit the REPL")),
        ("/clear", tr("清除畫面", "Clear the screen")),
        ("/overview", tr("查看工作區摘要", "Show workspace overview")),
        (
            "/providers",
            tr("列出可用的服務商", "List available providers"),
        ),
        ("/trust", tr("查看信任狀態", "Show trust status")),
        (
            "/sessions",
            tr("列出已儲存的工作階段", "List saved sessions"),
        ),
    ] {
        println!("  {:16}  {}", command.cyan(), explanation);
    }
    println!(
        "\n{}\n",
        tr(
            "其他輸入會視為開發任務，交給代理處理。",
            "Anything else is treated as a coding task for the agent."
        )
    );
    println!(
        "{}",
        tr(
            "aixlarity exec 可用選項",
            "Exec flags (use with aixlarity exec):"
        )
        .bold()
    );
    for (flag, explanation) in [
        (
            "--permission",
            tr(
                "權限等級，可選 suggest、auto-edit 或 full-auto",
                "Permission: suggest | auto-edit | full-auto",
            ),
        ),
        (
            "--no-stream",
            tr("關閉串流輸出", "Disable streaming output"),
        ),
        (
            "--git",
            tr("自動將變更提交至 Git", "Auto-commit changes to git"),
        ),
        (
            "--plan",
            tr(
                "只預覽執行計畫，不啟動代理",
                "Preview the execution plan without running the agent",
            ),
        ),
    ] {
        println!("  {:16}  {}", flag.cyan(), explanation);
    }
}

async fn handle_repl_command(app: &App, command: AppCommand, json: bool, jsonl: bool) {
    match app.handle(command).await {
        Ok(output) => {
            if jsonl {
                println!("{}", output.render_jsonl());
            } else if json {
                println!("{}", output.render_json());
            } else {
                println!("{}", output.render());
            }
        }
        Err(e) => eprintln!(
            "{}{}",
            tr("錯誤：", "error: ").red(),
            messages::notice(&e.to_string())
        ),
    }
}

/// Get home directory
fn dirs_home() -> PathBuf {
    env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

// ---------------------------------------------------------------------------
// Command mapping
// ---------------------------------------------------------------------------

fn map_command(cmd: Commands) -> AppCommand {
    match cmd {
        Commands::Overview => AppCommand::Overview,

        Commands::Providers(sub) => match sub {
            ProviderCommands::List => AppCommand::ProvidersList,
            ProviderCommands::Current => AppCommand::ProvidersCurrent,
            ProviderCommands::Show { id } => AppCommand::ProvidersShow { id },
            ProviderCommands::Use { id, global } => AppCommand::ProvidersUse {
                id,
                scope: if global {
                    ProviderScope::Global
                } else {
                    ProviderScope::Workspace
                },
            },
            ProviderCommands::Doctor { id } => AppCommand::ProvidersDoctor { id },
        },

        Commands::Catalog { cmd } => match cmd {
            CommandOps::Reload => AppCommand::CommandsReload,
        },

        Commands::Trust(sub) => match sub {
            TrustCommands::Status { path } => AppCommand::TrustStatus { path },
            TrustCommands::Set { kind, path } => {
                let rule_kind = TrustRuleKind::parse(&kind).unwrap_or_else(|| {
                    eprintln!(
                        "{}",
                        tr(
                            "信任規則無效，請使用 trusted、untrusted 或 parent。",
                            "Invalid trust kind. Allowed: trust, untrusted, parent."
                        )
                    );
                    process::exit(1);
                });
                let p = path
                    .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
                AppCommand::TrustSet {
                    path: p,
                    kind: rule_kind,
                }
            }
        },

        Commands::Checkpoints { cmd } => match cmd {
            CheckpointOps::List => AppCommand::CheckpointsList,
        },

        Commands::Sessions(sub) => match sub {
            SessionCommands::List => AppCommand::SessionsList,
            SessionCommands::Show { id } => AppCommand::SessionsShow { id },
            SessionCommands::Replay { id, turn } => AppCommand::SessionsReplay { id, turn },
            SessionCommands::Fork { id } => AppCommand::SessionsFork { id },
        },

        Commands::Exec {
            provider,
            sandbox,
            skill,
            checkpoint,
            resume,
            fork,
            no_session,
            no_prompt,
            permission,
            no_stream,
            git,
            plan,
            task,
        } => {
            let permission_level = PermissionLevel::parse(&permission).unwrap_or_else(|| {
                eprintln!(
                    "{}",
                    tr(
                        "權限等級無效，請使用 suggest、auto-edit 或 full-auto。",
                        "Invalid permission level. Allowed: suggest, auto-edit, full-auto."
                    )
                );
                process::exit(1);
            });
            AppCommand::Exec(ExecOptions {
                input: task.join(" "),
                skill,
                persona: None,
                attachments: None,
                provider,
                sandbox,
                checkpoint,
                persist_session: !no_session,
                resume_session: resume,
                fork_session: fork,
                print_prompt: !no_prompt,
                permission: permission_level,
                stream: !no_stream,
                auto_git: git,
                plan_only: plan,
                event_handler: None,
                stream_handler: None,
                approval_handler: None,
            })
        }
        Commands::Feedback
        | Commands::Audit(_)
        | Commands::Canary(_)
        | Commands::Handoff(_)
        | Commands::Ui { .. }
        | Commands::App { .. }
        | Commands::Goal(_)
        | Commands::Mobile(_) => {
            unreachable!("handled in main")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{map_command, Cli, Commands, SessionCommands};
    use aixlarity_core::agent::PermissionLevel;
    use aixlarity_core::{AppCommand, ExecOptions};
    use clap::Parser;

    #[test]
    fn collaboration_entry_points_route_without_an_editor_process() {
        // Parsing exercises the actual top-level routes without launching a window,
        // opening a phone pairing session or starting an agent.
        let parse = |args: &[&str]| {
            Cli::try_parse_from(std::iter::once("aixlarity").chain(args.iter().copied()))
                .unwrap()
                .command
                .unwrap()
        };
        assert!(matches!(parse(&["app"]), Commands::App { shell: false }));
        assert!(matches!(
            parse(&["ui", "--no-open"]),
            Commands::Ui { no_open: true, .. }
        ));
        assert!(matches!(parse(&["mobile", "demo"]), Commands::Mobile(_)));
        assert!(
            matches!(parse(&["goal", "deliveries", "--goal", "demo", "--json"]),
            Commands::Goal(super::goal::GoalCommands::Tickets(
                super::goal::TicketCommands::Deliveries { goal: Some(id), .. }
            )) if id == "demo")
        );
        assert!(matches!(
            parse(&["handoff", "--source", "tool"]),
            Commands::Handoff(_)
        ));
        assert!(matches!(parse(&["audit", "--demo"]), Commands::Audit(_)));
        assert!(matches!(parse(&["canary", "--list"]), Commands::Canary(_)));
        assert_eq!(
            Cli::try_parse_from(["aixlarity", "serve"])
                .unwrap_err()
                .kind(),
            clap::error::ErrorKind::InvalidSubcommand
        );
    }

    #[test]
    fn local_queries_do_not_turn_into_agent_tasks_in_basic_mode() {
        for name in ["/providers", "/trust", "/sessions", "/overview"] {
            assert!(super::local_command(name).is_some_and(|c| !matches!(c, AppCommand::Exec(_))));
        }
        assert!(super::local_command("help me edit").is_none());
    }

    #[test]
    fn invalid_or_translated_settings_cannot_select_a_fallback_sandbox() {
        let parse = |value: &str| {
            super::Cli::try_parse_from(["aixlarity", "exec", "--sandbox", value, "explain"])
        };
        for name in ["read-only", "readonly", "write", "container", "off"] {
            assert!(parse(name).is_ok());
        }
        for bad in ["唯讀", "read_onl", "no", " "] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn exec_flags_are_wired_into_exec_options() {
        let command = Commands::Exec {
            provider: Some("gemini-official".to_string()),
            sandbox: Some(super::SandboxPolicy::ReadOnly),
            skill: Some("code-review".to_string()),
            checkpoint: true,
            resume: Some("session-1".to_string()),
            fork: None,
            no_session: true,
            no_prompt: true,
            permission: "full-auto".to_string(),
            no_stream: true,
            git: true,
            plan: true,
            task: vec!["review".to_string(), "src/main.rs".to_string()],
        };

        let AppCommand::Exec(ExecOptions {
            input,
            skill,
            provider,
            checkpoint,
            persist_session,
            resume_session,
            print_prompt,
            permission,
            stream,
            auto_git,
            plan_only,
            ..
        }) = map_command(command)
        else {
            panic!("expected exec command");
        };

        assert_eq!(input, "review src/main.rs");
        assert_eq!(skill.as_deref(), Some("code-review"));
        assert_eq!(provider.as_deref(), Some("gemini-official"));
        assert!(checkpoint);
        assert!(!persist_session);
        assert_eq!(resume_session.as_deref(), Some("session-1"));
        assert!(!print_prompt);
        assert_eq!(permission, PermissionLevel::FullAuto);
        assert!(!stream);
        assert!(auto_git);
        assert!(plan_only);
    }

    #[test]
    fn session_replay_maps_turn_filter() {
        let command = Commands::Sessions(SessionCommands::Replay {
            id: "session-42".to_string(),
            turn: Some(3),
        });

        let AppCommand::SessionsReplay { id, turn } = map_command(command) else {
            panic!("expected session replay command");
        };

        assert_eq!(id, "session-42");
        assert_eq!(turn, Some(3));
    }
}
