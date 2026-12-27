//! Local checks share one report format and one set of gate thresholds.
//! Selecting a live profile is explicit. Sending code fragments requires a
//! second, separate opt-in. Neither path runs a project command.

pub mod panel;

use aixlarity_core::goals::journal::now_ms;
use aixlarity_core::locale::{chinese, text as tr};
use aixlarity_core::oversight::{
    audit::TOTAL_LIMIT,
    canary::{Check, Scenario, Suite},
    history::{self, Body, History, Run, Source},
    profile::Settings,
    project,
    second::{Opinion, Packet},
    Severity,
};
use aixlarity_core::App;
use clap::Args;
use serde::de::DeserializeOwned;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, Args)]
pub struct HandoffArgs {
    /// Format of the reply. Use worker for ticket text, delegate or tool for JSON
    #[arg(long, default_value="worker", value_parser=["worker","delegate","tool"])]
    source: String,
    /// Short task description for the local relevance check. Leave out secrets
    #[arg(long, default_value = "")]
    task: String,
    /// Also use the local model in your home settings for this check
    #[arg(long)]
    local: bool,
}

pub async fn handoff(app: &App, args: HandoffArgs, json: bool) -> io::Result<i32> {
    use aixlarity_core::oversight::context::{Guard, Mode, Preview, Reason, MAX_BYTES};
    let source = value(&args.source)?;
    let guard = if args.local {
        Guard::load(app.current_dir())
    } else {
        Guard::default()
    };
    // Keep --json usable by hooks even on malformed input. Never echo the
    // offending bytes, including parser diagnostics or a partial prefix.
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let stop = |reason| Preview {
        mode: guard.mode(),
        source,
        original_bytes: bytes.len(),
        kept_bytes: 0,
        reason: Some(reason),
    };
    let preview = if args.task.len() > 1024 || bytes.len() > MAX_BYTES {
        stop(Reason::OverLimit)
    } else if args.local && guard.mode() != Mode::Local {
        Preview {
            mode: Mode::Invalid,
            ..stop(Reason::ClassifierUnavailable)
        }
    } else if let Ok(raw) = std::str::from_utf8(&bytes) {
        guard.preview(source, &args.task, raw).await
    } else {
        stop(Reason::InvalidShape)
    };
    if json {
        println!("{}", serde_json::to_string(&preview)?);
    } else {
        println!(
            "{}",
            match preview.reason {
                Some(reason) => reason.description(chinese()),
                None => tr(
                    "通過交接檢查，接手的代理仍須核對成果。",
                    "Passed the handoff check. Verify the work separately."
                ),
            }
        );
        println!(
            "{} {} → {} {}",
            tr("交接內容", "Handoff"),
            preview.original_bytes,
            preview.kept_bytes,
            tr("位元組", "bytes")
        );
    }
    Ok(match preview.reason {
        None => 0,
        Some(Reason::ClassifierUnavailable) => 2,
        Some(_) => 1,
    })
}

#[derive(Debug, Args)]
pub struct AuditArgs {
    /// Project root. Defaults to the current directory
    path: Option<PathBuf>,
    /// Scan the working tree and index, or compare two revisions such as HEAD~1..HEAD
    #[arg(long,conflicts_with_all=["demo","patch"])]
    diff: Option<String>,
    /// Read a unified diff from a file or - for standard input, without reading project files
    #[arg(long,conflicts_with_all=["demo","path"])]
    patch: Option<PathBuf>,
    /// Use the offline example with data loss and weakened tests
    #[arg(long, conflicts_with = "path")]
    demo: bool,
    /// Profile that produced the change
    #[arg(long, requires = "auditor")]
    primary: Option<String>,
    /// Request a second opinion from demo or a separate, configured provider
    #[arg(long)]
    auditor: Option<String>,
    /// Print only the redacted evidence that a live auditor would receive. No request
    #[arg(long, conflicts_with = "send_fragments")]
    preview: bool,
    /// Send redacted high-risk evidence to the selected auditor. May incur usage charges
    #[arg(long,requires_all=["primary","auditor"],conflicts_with="demo")]
    send_fragments: bool,
    #[command(flatten)]
    output: Output,
}

#[derive(Debug, Args)]
pub struct CanaryArgs {
    /// demo is offline. Selecting a live profile sends synthetic questions and can cost money
    #[arg(long, default_value = "demo")]
    profile: String,
    /// Override the requested model of a live profile
    #[arg(long)]
    model: Option<String>,
    /// Compare the exact model names, including date suffixes
    #[arg(long)]
    strict: bool,
    /// Question group
    #[arg(long,default_value="all",value_parser=["all","downgrade","refusal","reasoning","json","latency"])]
    suite: String,
    /// Simulated responses for the demo profile
    #[arg(long,default_value="healthy",value_parser=["healthy","silent-downgrade-incident","guardrail-paranoia-spike"])]
    scenario: String,
    /// List available profiles and question counts without sending anything
    #[arg(long)]
    list: bool,
    #[command(flatten)]
    output: Output,
}

#[derive(Args, Debug)]
struct Output {
    /// Exit 1 at this severity or higher. Incomplete runs never return success
    #[arg(long,default_value="high",value_parser=["medium","high","critical"])]
    fail_on: String,
    /// Output for the terminal
    #[arg(long,default_value="table",value_parser=["table","json","markdown"])]
    format: String,
    /// Save a new .md or .json file. Existing files will not be overwritten
    #[arg(long)]
    report: Option<PathBuf>,
    /// Do not read or store project history
    #[arg(long)]
    no_history: bool,
}

fn value<T: DeserializeOwned>(s: &str) -> io::Result<T> {
    serde_json::from_value(serde_json::json!(s)).map_err(io::Error::other)
}

fn invalid(tw: &'static str, en: &'static str) -> io::Error {
    io::Error::other(tr(tw, en))
}

fn read_patch(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    let input: Box<dyn Read> = if path == Path::new("-") {
        Box::new(io::stdin())
    } else {
        if !path.symlink_metadata()?.is_file() {
            return Err(invalid("請選擇一般檔案。", "Select a regular file."));
        }
        Box::new(std::fs::File::open(path)?)
    };
    input
        .take(TOTAL_LIMIT as u64 + 1)
        .read_to_string(&mut text)?;
    Ok(text)
}

impl Output {
    fn history(&self, app: &App, root: &Path) -> io::Result<Option<History>> {
        if let Some(path) = &self.report {
            if !matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("json" | "md")
            ) || path.symlink_metadata().is_ok()
            {
                return Err(invalid(
                    "請指定尚未存在的 .json 或 .md 檔案。",
                    "Choose a new .json or .md file.",
                ));
            }
        }
        if self.no_history {
            Ok(None)
        } else {
            History::new(app.config_home(), root).map(Some)
        }
    }

    fn finish(self, run: Run, history: Option<History>, json: bool) -> io::Result<i32> {
        if json || self.format == "json" {
            println!("{}", serde_json::to_string(&run)?);
        } else {
            print!("{}", run.report(chinese(), self.format == "markdown"));
        }
        if let Some(path) = &self.report {
            let data = if path.extension().is_some_and(|e| e == "json") {
                serde_json::to_vec_pretty(&run)?
            } else {
                run.report(chinese(), true).into_bytes()
            };
            history::write_new(path, &data)?;
        }
        if let Some(store) = history {
            store.save(&run)?;
        }
        Ok(run.exit_code(value::<Severity>(&self.fail_on)?))
    }
}

pub async fn audit(app: &App, args: AuditArgs, json: bool) -> io::Result<i32> {
    let root = args.path.as_deref().unwrap_or(app.current_dir());
    let started = now_ms();
    let (source, contents) = if args.demo {
        (Source::Demo, String::new())
    } else if let Some(path) = &args.patch {
        (Source::Patch, read_patch(path)?)
    } else if let Some(range) = args.diff.filter(|s| s != "working") {
        (Source::Revisions { range }, String::new())
    } else {
        (Source::Working, String::new())
    };
    let scan = project::scan(root, &source, &contents).await?;
    let packet = Packet::from_scan(&scan);
    if args.preview {
        println!("{}", serde_json::to_string(&packet)?);
        return Ok(Run::new(
            started,
            Body::Audit {
                source,
                audit: scan.report,
                opinion: None,
            },
        )
        .exit_code(value(&args.output.fail_on)?));
    }
    let store = args.output.history(app, root)?;
    let opinion = match args.auditor.as_deref() {
        Some("demo") if args.send_fragments => {
            return Err(invalid(
                "離線示範不會送出片段。",
                "The demo does not send fragments.",
            ))
        }
        Some("demo") => Some(Opinion::simulated(&scan.report, chinese())),
        None if args.demo => Some(Opinion::simulated(&scan.report, chinese())),
        None => None,
        Some(auditor) => {
            if !args.send_fragments {
                return Err(invalid("請先用 --preview 核對片段。若要送出，請指定 --primary、--auditor 和 --send-fragments。",
                "Inspect --preview first. To send evidence specify --primary, --auditor and --send-fragments."));
            }
            let settings = Settings::load(app.config_home(), root)?;
            let primary = settings.select(args.primary.as_deref().unwrap_or(""), None)?;
            let peer = settings.select(auditor, None)?;
            peer.independent_of(&primary)?;
            if packet.findings.is_empty() {
                None
            } else {
                Some(Opinion::request(&primary, &peer, &packet, chinese()).await?)
            }
        }
    };
    args.output.finish(
        Run::new(
            started,
            Body::Audit {
                source,
                audit: scan.report,
                opinion,
            },
        ),
        store,
        json,
    )
}

pub async fn canary(app: &App, args: CanaryArgs, json: bool) -> io::Result<i32> {
    let demo = args.profile == "demo";
    let settings = if args.list || !demo {
        Settings::load(app.config_home(), app.current_dir())?
    } else {
        Settings::default()
    };
    if args.list {
        println!(
            "{}",
            serde_json::json!({"offline":"demo","profiles":settings.profiles,"questions":settings.questions(Suite::All)?.len()})
        );
        return Ok(0);
    }
    if demo && args.model.is_some() {
        return Err(invalid(
            "示範模式使用固定的範例模型。",
            "The demo uses fixed example models.",
        ));
    }
    let profile = if demo {
        None
    } else {
        Some(settings.select(&args.profile, args.model.as_deref())?)
    };
    let check = Check {
        profile,
        suite: value::<Suite>(&args.suite)?,
        scenario: value::<Scenario>(&args.scenario)?,
        strict: args.strict,
    };
    let store = args.output.history(app, app.current_dir())?;
    let previous = if !demo {
        store
            .as_ref()
            .map(History::recent)
            .transpose()?
            .unwrap_or_default()
    } else {
        vec![]
    };
    let started = now_ms();
    let measurement = check
        .run(&settings, |key| history::baseline(&previous, key))
        .await?;
    args.output
        .finish(Run::new(started, Body::Canary { measurement }), store, json)
}

pub fn exit(result: io::Result<i32>) -> ! {
    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!(
                "{}{}",
                tr("檢查未完成。", "Check incomplete. "),
                crate::messages::notice(&e.to_string())
            );
            std::process::exit(2)
        }
    }
}
