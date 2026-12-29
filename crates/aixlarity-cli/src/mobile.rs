//! An outbound link for one foreground session. Never expose the UI's RPC surface
//! to the relay. Neither the project nor the command can be chosen by the phone.
mod relay;

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, Read};
use std::path::PathBuf;
use std::time::Duration;

use aixlarity_core::goals::board::Board;
use aixlarity_core::goals::commands::Command;
use aixlarity_core::goals::journal::{now_ms, Event, Mode, Record};
use aixlarity_core::goals::scheduler::{explain, Reason};
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{self, GoalView, RequestStage, State};
use aixlarity_core::goals::Goals;
use aixlarity_core::locale::{chinese, text};
use aixlarity_core::App;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::goal_service::GoalService;
use relay::{Link, Relay, Sync};

#[derive(Debug, clap::Args)]
pub struct Options {
    /// Full ID from 'aixlarity goal list' in this project
    #[arg(value_name = "FULL_GOAL_ID")]
    goal: String,
    /// Alias visible to the paired account. Leave out names and secrets
    #[arg(long, default_value = "Aixlarity")]
    label: String,
    /// Let a Pro phone resume manually paused work, which may cost money
    #[arg(long)]
    allow_resume: bool,
    /// Trusted HTTPS relay origin (HTTP only on loopback for development)
    #[arg(long, default_value = "https://mobile.aixlarity.com")]
    server: String,
}

// A positive list. Adding a field to GoalView must never put it on the wire.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    sequence: u64,
    state: State,
    running: bool,
    total: usize,
    integrated: usize,
    working: usize,
    waiting: usize,
    blocked: usize,
    needs: usize,
    workers: usize,
    spent_usd: f64,
    budget_usd: Option<f64>,
    dispatch: BTreeMap<Reason, usize>,
}

impl Status {
    fn snapshot(board: &Board, view: &GoalView, now: u64) -> Self {
        // Only counts leave the computer. Keep the executor, cooldown,
        // conflicting ticket and file paths out of the mobile protocol.
        let mut dispatch = BTreeMap::new();
        for decision in explain(board, view.room.agents, now).into_iter().flatten() {
            *dispatch.entry(decision.reason).or_default() += 1;
        }
        Self {
            dispatch,
            // The relay compares this number on every heartbeat. A completed
            // ticket during the ten-second interval must not cancel a request
            // to pause the same run. Counters still use the full, current board.
            sequence: board.control_sequence,
            state: view.state,
            running: view.running,
            total: view.counts.total,
            integrated: view.counts.integrated,
            working: view.counts.working,
            waiting: view.counts.waiting,
            blocked: view.counts.blocked,
            needs: view.needs.len(),
            workers: view.workers,
            spent_usd: view.spent_usd,
            budget_usd: view.budget_usd,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    id: String,
    action: String,
    sequence: u64,
    expires_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Applied,
    Stale,
    Denied,
    Failed,
}

#[derive(Serialize)]
struct Ack {
    id: String,
    result: Outcome,
}

fn uuid(id: &str) -> Result<Uuid> {
    Uuid::try_parse(id)
        .ok()
        .filter(|v| {
            v.get_version_num() == 4 && v.get_variant() == uuid::Variant::RFC4122 && id.len() == 36
        })
        .ok_or_else(|| anyhow::anyhow!(text("轉送服務的識別碼無效", "Invalid relay identifier")))
}

impl Request {
    fn mode(&self, view: &GoalView, pro: bool, allow_resume: bool) -> Option<Mode> {
        if !pro {
            return None;
        }
        match self.action.as_str() {
            "pause"
                if view.running
                    && matches!(
                        view.state,
                        State::Running | State::Finishing | State::NeedsYou
                    ) =>
            {
                Some(Mode::Paused)
            }
            "drain" if view.running && view.state == State::Running => Some(Mode::Draining),
            "resume" if allow_resume && !view.running && view.state == State::Paused => {
                Some(Mode::Running)
            }
            _ => None,
        }
    }

    fn stale(&self, sent: u64, latest: u64, now: u64) -> bool {
        self.sequence != sent || self.sequence != latest || self.expires_at <= now / 1000
    }
}

// A peer or the scheduler may independently pause the same goal. Only the
// record for our inbox entry proves that this particular request was applied.
fn pause_receipt(records: &[Record], id: &str, mode: Mode) -> Option<Outcome> {
    records.iter().rev().find_map(|r| match &r.event {
        Event::Mode {
            command: Some(command),
            mode: applied,
            ..
        } if command == id && *applied == mode => Some(Outcome::Applied),
        Event::Refused { command, .. } if command == id => Some(Outcome::Stale),
        _ => None,
    })
}

// Resuming clears cooldowns in the engine. A local decision about a limit,
// failed check, proposal, or permission must never become a remote one.
fn safe_to_resume(board: &Board, view: &GoalView, now: u64) -> bool {
    view.mode == Mode::Paused
        && view.mode_reason.is_none()
        && !view.accepted
        && view.needs.is_empty()
        && view.workers > 0
        && view.counts.total > view.counts.integrated
        && view.counts.blocked == 0
        && view.counts.held == 0
        && view
            .request
            .as_ref()
            .is_none_or(|r| r.stage == RequestStage::Adopted)
        && !board.spec.allow_unsandboxed_checks
        && board.money_left() > 0.0
        && !board.resting.values().any(|(until, _)| *until > now)
}

struct Target {
    project: PathBuf,
    store: Store,
    service: GoalService,
    created_at: u64,
    allow_resume: bool,
}

impl Target {
    async fn open(app: &App, options: &Options) -> Result<Self> {
        let goals = Goals::open(app).await?;
        goals.check_trust()?;
        let store = goals.find(Some(&options.goal))?;
        ensure!(
            store.id() == options.goal,
            text(
                "請輸入完整目標 ID，可透過 aixlarity goal list 查看",
                "Use the full goal ID"
            )
        );
        let service = GoalService::new();
        let created_at = service.look(&store)?.created_at;
        Ok(Self {
            project: goals.project.root,
            store,
            service,
            created_at,
            allow_resume: options.allow_resume,
        })
    }

    fn status(&self) -> Result<Status> {
        // A second read could mix the progress of one revision with the
        // dispatch reasons of another. Replay the journal once.
        let board = Board::replay(&self.store.read()?).map_err(io::Error::other)?;
        let running = self.service.is_at_work(&self.store) || self.store.is_running();
        let now = now_ms();
        let view = view::goal(&board, running, now);
        ensure!(
            view.created_at == self.created_at && view.id == self.store.id(),
            text("連結的目標已變更", "The linked goal has changed")
        );
        Ok(Status::snapshot(&board, &view, now))
    }

    async fn apply(&self, app: &App, request: &Request, pro: bool, sent: u64) -> Result<Outcome> {
        // The desktop may have acted while the request was in flight. Reload
        // trust, the live runner lock, the inbox and the journal before dispatch.
        let goals = Goals::open(app).await?;
        if !goals.is_trusted() || goals.find(Some(&self.store.id()))?.dir != self.store.dir {
            return Ok(Outcome::Denied);
        }
        let records = self.store.read()?;
        let board = Board::replay(&records).map_err(io::Error::other)?;
        let running = self.store.is_running() || self.service.is_at_work(&self.store);
        let now = now_ms();
        let view = view::goal(&board, running, now);
        if request.stale(sent, board.control_sequence, now)
            || self.created_at != view.created_at
            || view.id != self.store.id()
            || !self.store.commands()?.is_empty()
        {
            return Ok(Outcome::Stale);
        }
        let Some(mode) = request.mode(&view, pro, self.allow_resume) else {
            return Ok(Outcome::Denied);
        };
        if mode != Mode::Running {
            return self.pause(request, mode).await;
        }
        // A resume can spend money. Always require an exact journal match.
        if sent != view.sequence
            || !safe_to_resume(&board, &view, now)
            || !records.iter().any(|record| {
                matches!(
                    record.event,
                    Event::Mode {
                        mode: Mode::Running,
                        command: Some(_),
                        ..
                    }
                )
            })
        {
            return Ok(Outcome::Denied);
        }
        // No remote strings reach the service. tell() uses the existing owner's
        // inbox, and does not start a runner when the desktop is absent.
        let owned = goals.tell(&self.store, &Command::Mode { mode }).await?;
        if !owned {
            if goals.board(&self.store)?.mode != Mode::Running {
                return Ok(Outcome::Failed);
            }
            // Exactly the desktop launch path. Never opt into a failed probe.
            self.service.start(&goals, &self.store, false);
        }
        // The owner reads its inbox asynchronously. Delivering the command
        // to that inbox is not evidence that the mode actually changed.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            let current = self.service.look(&self.store)?;
            if current.sequence > sent && current.mode == mode && current.state != State::Stopping {
                if self.store.is_running() {
                    return Ok(Outcome::Applied);
                }
                // The local launch task may finish before the next poll.
                if !current.running {
                    if current.state == State::Interrupted {
                        return Ok(Outcome::Failed);
                    }
                    return Ok(Outcome::Applied);
                }
            } else if !current.running {
                return Ok(Outcome::Stale);
            }
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
        Ok(Outcome::Failed)
    }

    async fn pause(&self, request: &Request, mode: Mode) -> Result<Outcome> {
        // Do not open a new engine just to pause a runner that exited
        // during the round trip. A takeover invalidates the inbox entry.
        if !self.store.is_running() {
            return Ok(Outcome::Stale);
        }
        // Bound the inbox lifetime by our own wait as well as the relay's
        // deadline. A slow reader must not pause after we report a timeout.
        let expires_at = request.expires_at.min(now_ms() / 1000 + 4);
        let id = self.store.enqueue(&Command::PauseRun {
            created_at: self.created_at,
            control_sequence: request.sequence,
            expires_at,
            drain: mode == Mode::Draining,
        })?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
        loop {
            let active = self.store.is_running();
            let receipt = pause_receipt(&self.store.read()?, &id, mode);
            if let Some(result) = receipt {
                // The engine records the mode before interrupted agents
                // exit. Give them time to settle before sending counters.
                if result != Outcome::Applied
                    || mode == Mode::Draining
                    || !active
                    || tokio::time::Instant::now() >= deadline
                {
                    return Ok(result);
                }
            } else if !active {
                return Ok(Outcome::Stale);
            } else if tokio::time::Instant::now() >= deadline {
                return Ok(Outcome::Failed);
            }
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
    }

    async fn watch(&self, app: &App, relay: &Relay, link: &Link) -> Result<()> {
        let mut seen = HashMap::new();
        let mut ack = None;
        let mut offline = false;
        loop {
            let status = self.status()?;
            // The pairing may outlive a trust rule. Reload the rule even for
            // read-only heartbeats and retries, before sending any counters.
            if app.trust_state(&self.project)?.restricts_project_config() {
                eprintln!(
                    "{}",
                    text(
                        "這個專案已不受信任，正在中斷手機連線。",
                        "This project is no longer trusted. Ending the phone link."
                    )
                );
                return Ok(());
            }
            match relay.sync(link, &status, ack.as_ref()).await? {
                Sync::Revoked => {
                    eprintln!(
                        "{}",
                        text(
                            "手機連線已撤銷或到期。",
                            "The phone link has been revoked or expired."
                        )
                    );
                    return Ok(());
                }
                Sync::Retry => {
                    if !offline {
                        eprintln!(
                            "{}",
                            text(
                                "暫時無法連上轉送服務，10 秒後重試。",
                                "Relay unavailable. Retrying in 10 seconds."
                            )
                        );
                        offline = true;
                    }
                }
                Sync::Received(reply) => {
                    if offline {
                        eprintln!("{}", text("已重新連上轉送服務。", "Relay reconnected."));
                        offline = false;
                    }
                    // Only a successful reply consumes an ack. A lost reply
                    // must never repeat a command, even after a later pause.
                    ack = None;
                    if let Some(request) = reply.command {
                        let id = uuid(&request.id)?;
                        if let Some(&result) = seen.get(&id) {
                            ack = Some(Ack {
                                id: request.id,
                                result,
                            });
                        } else {
                            ensure!(
                                seen.len() < 8192,
                                text(
                                    "請重新配對，才能繼續接收手機指令",
                                    "Start a new link to receive more commands"
                                )
                            );
                            let result = self
                                .apply(app, &request, reply.pro, status.sequence)
                                .await
                                .unwrap_or(Outcome::Failed);
                            seen.insert(id, result);
                            ack = Some(Ack {
                                id: request.id,
                                result,
                            });
                            if chinese() {
                                let message = match result {
                                    Outcome::Applied => "已執行",
                                    Outcome::Stale => "請求已過期或狀態已變更",
                                    Outcome::Denied => "已拒絕",
                                    Outcome::Failed => "執行失敗",
                                };
                                eprintln!("手機指令：{message}");
                            } else {
                                eprintln!("Phone command: {result:?}");
                            }
                            continue; // deliver an ack promptly
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    }
}

async fn input() -> Result<String> {
    // Tokio stdin may keep shutdown waiting for a newline after Ctrl-C.
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = io::stdin().lock().take(128).read_line(&mut line);
        let _ = tx.send(result.map(|_| line));
    });
    let line = rx.await??;
    ensure!(line.len() < 128, text("輸入內容過長", "Input too long"));
    Ok(line)
}

fn pairing_code(line: &str) -> Result<String> {
    let code = line
        .trim_end_matches(['\r', '\n'])
        .replace([' ', '-'], "")
        .to_ascii_uppercase();
    ensure!(
        // Match cloud/src/relay.ts before using a network request. In particular,
        // 0 and 1 can look like letters when the code is copied from a phone.
        code.len() == 10 && code.bytes().all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'9')),
        text(
            "請輸入手機顯示的 10 碼配對碼，僅限英文字母和數字 2 到 9",
            "Enter the 10-character code shown on your phone"
        )
    );
    Ok(code)
}

async fn confirm(target: &Target, app: &App, relay: &Relay, link: &Link) -> Result<()> {
    link.validate()?;
    eprintln!("{}{}", text("帳號：", "Account: "), link.owner);
    eprintln!("{}", text("電腦會將目標狀態、各階段與等待原因的工單數、代理上限、支出和預算送到轉送服務。免費版可查看一個連線的上線狀態與整合進度。Pro 可看詳細資料、要求暫停或收尾。", "The relay receives status, ticket counts by stage and waiting reason, agent limit, spending and budget. Free shows connectivity and integration progress for one link. Pro adds details, pause and finish current work."));
    if target.allow_resume {
        eprintln!(
            "{}",
            text(
                "你也允許 Pro 使用者從手機繼續手動暫停的工作，可能產生費用。",
                "You also allow Pro to resume manually paused work. This may spend money."
            )
        );
    }
    eprintln!(
        "{}",
        text(
            "請比對手機上的帳號。確認是自己的帳號後，輸入 yes 才會開始分享。",
            "Only continue if this is your account. Type yes to share:"
        )
    );
    if input().await?.trim() != "yes" {
        eprintln!("{}", text("已取消配對。", "Pairing cancelled."));
        return Ok(());
    }
    eprintln!(
        "{}",
        text(
            "分享中。請保持終端機開啟，按 Ctrl-C 即可結束分享。",
            "Sharing until Ctrl-C. Keep this terminal open."
        )
    );
    target.watch(app, relay, link).await
}

pub async fn run(app: &App, options: Options) -> Result<()> {
    let relay = Relay::new(&options.server)?;
    let label = options.label.trim();
    ensure!(
        (1..=40).contains(&label.chars().count())
            && label
                .chars()
                .all(|c| c.is_alphanumeric() || " ._-".contains(c))
            && !label.contains(&options.goal),
        text(
            "請使用 1 到 40 個字元的別名，避免包含目標 ID、路徑或機密資料",
            "Use a short alias without goal IDs, paths or secrets"
        )
    );
    let target = Target::open(app, &options).await?;
    eprintln!(
        "{}{}   {}{label}",
        text("轉送服務：", "Relay: "),
        options.server,
        text("配對帳號看得到的別名：", "Public alias: ")
    );
    eprintln!(
        "{}",
        text(
            "請輸入手機顯示的配對碼。",
            "Enter the pairing code shown on your phone:"
        )
    );
    // Start listening before linking. If Ctrl-C arrives while the server is
    // creating the device, wait for its token and revoke it before exiting.
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    let code = tokio::select! {
        biased;
        _ = &mut stop => return Ok(()),
        line = input() => pairing_code(&line?)?,
    };
    let link = relay.link(&code, label, options.allow_resume).await?;
    drop(code);
    let result = tokio::select! {
        biased;
        _ = &mut stop => Ok(()),
        result = confirm(&target, app, &relay, &link) => result,
    };
    let (unlinked, ()) = tokio::join!(relay.unlink(&link), target.service.close());
    if !unlinked {
        eprintln!(
            "{}",
            text(
                "無法確認是否已解除連結，請在手機上移除這個連結。",
                "Could not confirm unlink. Remove the link on your phone."
            )
        );
    }
    result
}

#[cfg(test)]
mod tests;
