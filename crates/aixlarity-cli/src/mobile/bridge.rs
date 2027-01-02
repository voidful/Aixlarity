//! A read/control pairing is fixed to its original goal. A separate,
//! foreground project pairing can receive one goal at a time. It never
//! grants the phone access to any existing goal, path or API account.
use std::path::PathBuf;

use aixlarity_core::goals::{disk, launch, readiness, sandbox::Sandbox, spec::Funding};
use anyhow::bail;

use super::{
    envelope::{Envelope, Key},
    *,
};

struct Inbox {
    approved: Vec<&'static str>,
    key: Option<Key>,
}
pub(super) struct Bridge {
    pub project: PathBuf,
    pub service: GoalService,
    pub allow_resume: bool,
    target: Option<Target>,
    inbox: Option<Inbox>,
    // A new goal starts its own journal. A phone link instead has one
    // monotonically increasing sequence spanning all its accepted goals.
    base: u64,
}

impl Bridge {
    pub async fn open(app: &App, options: &Options, service: GoalService) -> Result<Self> {
        let goals = Goals::open(app).await?;
        goals.check_trust()?;
        let service = if options.allow_goals {
            service.for_phone()
        } else {
            service
        };
        let (target, inbox) = if let Some(id) = options.goal.as_deref() {
            let store = goals.find(Some(id))?;
            ensure!(
                store.id() == id,
                text(
                    "請輸入完整目標 ID，可透過 aixlarity goal list 查看",
                    "Use the full goal ID"
                )
            );
            (
                Some(Target::attach(
                    store,
                    service.clone(),
                    options.allow_resume,
                )?),
                None,
            )
        } else {
            ensure!(
                options.allow_goals,
                text("尚未授權手機交辦", "Phone requests are not authorized")
            );
            let (offers, free) = tokio::join!(
                launch::offers_for(Some(Funding::Client), |_| None),
                disk::workspace_free()
            );
            ensure!(
                Sandbox::detect().is_some() && free.is_none_or(|n| n >= disk::RESERVE),
                text(
                    "請先確認沙箱與可用磁碟空間。",
                    "Check the sandbox and available disk space first."
                )
            );
            let approved: Vec<_> = offers
                .iter()
                .filter(|o| {
                    o.compatible
                        && o.problem.is_none()
                        && !o.has_key
                        && launch::supports(o.id, Funding::Client).is_ok()
                })
                .map(|o| o.id)
                .collect();
            ensure!(
                !approved.is_empty(),
                text(
                    "請先在這台電腦登入 AI 用戶端或設定本機模型。",
                    "Sign in to an AI client or configure a local model on this computer first."
                )
            );
            (
                None,
                Some(Inbox {
                    approved,
                    key: None,
                }),
            )
        };
        Ok(Self {
            project: goals.project.root,
            service,
            allow_resume: options.allow_resume,
            target,
            inbox,
            base: 0,
        })
    }

    pub fn pair(&mut self, line: String) -> Result<String> {
        let parse = || -> Result<(String, Option<Key>)> {
            if self.inbox.is_none() {
                return Ok((pairing_code(&line)?, None));
            }
            let invalid = || {
                anyhow::anyhow!(text(
                    "請使用手機「允許交辦」產生的完整配對碼。",
                    "Use the complete code from Allow requests on your phone."
                ))
            };
            let (code, secret) = line.trim().split_once('.').ok_or_else(invalid)?;
            Ok((
                pairing_code(code)?,
                Some(Key::parse(secret).ok_or_else(invalid)?),
            ))
        };
        let result = parse();
        let mut bytes = line.into_bytes();
        bytes.fill(0);
        std::hint::black_box(bytes);
        let (code, key) = result?;
        if let Some(inbox) = self.inbox.as_mut() {
            inbox.key = key;
        }
        Ok(code)
    }

    pub fn tag(&self) -> Option<&str> {
        Some(&self.inbox.as_ref()?.key.as_ref()?.tag)
    }

    pub(super) fn approved(&self) -> Option<&[&'static str]> {
        Some(&self.inbox.as_ref()?.approved)
    }

    pub fn show_scope(&self) {
        if let Some(inbox) = &self.inbox {
            eprintln!(
                "{}{:?}",
                text(
                    "只允許交辦這個專案　",
                    "Project permitted for new requests  "
                ),
                self.project
            );
            eprintln!(
                "{}{}",
                text("可讀取專案的工具　", "Tools that may read this project  "),
                inbox.approved.join(", ")
            );
            eprintln!("{}",text(
                "僅限 Pro。手機需求加密轉送，電腦解密後自動選用上述工具之一，只用用戶端額度或本機模型。所選工具可能將需求與專案內容傳給服務商。代理在副本工作，仍需在電腦核准高風險操作與套用變更。",
                "Pro only. This computer decrypts each request and picks one listed client or local model. The client may send project content and requests to its provider. Agents work in a copy. High-impact actions and applying changes still need approval here."
            ));
        }
    }

    pub fn status(&self) -> Result<Status> {
        let mut s = if let Some(target) = &self.target {
            target.status()?
        } else {
            Status {
                sequence: 0,
                state: State::Draft,
                running: false,
                total: 0,
                integrated: 0,
                working: 0,
                waiting: 0,
                blocked: 0,
                needs: 0,
                workers: 0,
                spent_usd: 0.,
                budget_usd: None,
                dispatch: BTreeMap::new(),
            }
        };
        s.sequence = s
            .sequence
            .checked_add(self.base)
            .ok_or_else(|| anyhow::anyhow!(text("請重新配對", "Pair again")))?;
        Ok(s)
    }

    pub fn ready(&self, s: &Status) -> Option<bool> {
        self.inbox.as_ref().map(|i| {
            i.key.is_some()
                && !s.running
                && (self.target.is_none()
                    || matches!(s.state, State::Finished | State::Stopped | State::Accepted))
        })
    }

    pub async fn apply(
        &self,
        app: &App,
        request: &Request,
        pro: bool,
        sent: u64,
    ) -> Result<Outcome> {
        let Some(target) = &self.target else {
            return Ok(Outcome::Denied);
        };
        if sent != request.sequence || sent < self.base {
            return Ok(Outcome::Stale);
        }
        let command = Request {
            id: request.id.clone(),
            action: request.action.clone(),
            sequence: sent - self.base,
            expires_at: request.expires_at,
        };
        target.apply(app, &command, pro, command.sequence).await
    }

    async fn authorized(&self, app: &App) -> Result<Goals> {
        let goals = Goals::open(app).await?;
        if goals.project.root != self.project || !goals.is_trusted() {
            bail!(text(
                "專案或信任設定已變更",
                "Project or trust settings changed"
            ));
        }
        Ok(goals)
    }

    pub async fn submit(
        &mut self,
        app: &App,
        id: &str,
        envelope: &Envelope,
        sent: u64,
    ) -> Result<Outcome> {
        let Some(inbox) = self.inbox.as_ref() else {
            return Ok(Outcome::Denied);
        };
        let Some(key) = &inbox.key else {
            return Ok(Outcome::Denied);
        };
        let (text_request, review) = match key.open(envelope, id, sent, now_ms() / 1000) {
            Ok(request) => request,
            Err(reason) => return Ok(reason),
        };
        let goals = self.authorized(app).await?;
        let baseline =
            tokio::task::spawn_blocking(move || readiness::history(goals.stores(), now_ms()));
        let (mut offers, free, history) = tokio::join!(
            launch::offers_for(Some(Funding::Client), |_| None),
            disk::workspace_free(),
            baseline
        );
        offers.retain(|o| inbox.approved.contains(&o.id));
        let review = review || readiness::asks_for_plan(&text_request);
        let cpu = std::thread::available_parallelism().map_or(1, usize::from);
        let Some(wish) =
            readiness::client_wish(text_request, &offers, &history?, now_ms(), cpu, free)
        else {
            eprintln!(
                "{}",
                text(
                    "目前沒有可用額度或磁碟空間不足，已停止派工。",
                    "No available quota or insufficient disk space. Dispatch stopped."
                )
            );
            return Ok(Outcome::Failed);
        };
        if Sandbox::detect().is_none() {
            return Ok(Outcome::Denied);
        }
        let goals = self.authorized(app).await?;
        let status = self.status()?;
        if status.sequence != sent
            || self.ready(&status) != Some(true)
            || envelope.expires_at <= now_ms() / 1000
        {
            return Ok(Outcome::Stale);
        }
        let base = sent
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!(text("請重新配對", "Pair again")))?;
        let store = goals.plan(wish).await?;
        let first = if review {
            None
        } else {
            goals.board(&store)?.request.map(|r| r.id)
        };
        // Snapshotting a very large repo may itself take seconds. Preserve a
        // draft locally, but never start work after the authorization ends.
        if envelope.expires_at <= now_ms() / 1000 {
            return Ok(Outcome::Stale);
        }
        let current = self.authorized(app).await?;
        let target = Target::attach(store, self.service.clone(), self.allow_resume)?;
        self.service.launch(&current, &target.store, false, first);
        self.target = Some(target);
        self.base = base;
        Ok(Outcome::Applied)
    }
}
