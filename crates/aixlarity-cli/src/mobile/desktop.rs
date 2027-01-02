//! One foreground preview connection per native helper. Pairing uses the
//! private app pipes, never the page's RPC service. A browser or a shared
//! link cannot read a code, decide which project to grant, or confirm it.
//! Only a loopback port set when launching the helper is accepted.
use std::{path::PathBuf, time::Duration};

use serde::Deserialize;
use serde_json::json;
use tokio::{sync::oneshot, task::JoinHandle};

use super::{App, Bridge, GoalService, Options, Relay, Uuid};
use crate::desktop::tell;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, tag = "phone", rename_all = "lowercase")]
enum Action {
    Begin { project: PathBuf, code: String },
    Allow { confirmation: String },
    End,
}

struct Session {
    // A separate confirmation is mandatory. No queued "yes" can apply
    // to an account or set of tools that hasn't been displayed.
    confirmation: String,
    allow: Option<oneshot::Sender<()>>,
    lifetime: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

pub(crate) struct Phone {
    service: GoalService,
    port: Option<u16>,
    link: Option<Session>,
}

impl Phone {
    pub fn new(service: GoalService) -> Self {
        let port = std::env::var("AIXLARITY_PHONE_PREVIEW_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|p| *p >= 1024);
        Self {
            service,
            port,
            link: None,
        }
    }

    pub async fn close(&mut self) {
        if let Some(link) = self.link.take() {
            drop(link.lifetime);
            drop(link.allow);
            let _ = link.task.await;
        }
    }

    pub async fn message(&mut self, line: String) {
        let Some(port) = self.port else { return };
        let action = serde_json::from_str::<Action>(&line);
        let mut bytes = line.into_bytes();
        bytes.fill(0);
        std::hint::black_box(bytes);
        match action {
            Ok(Action::Begin { project, code }) => {
                if self
                    .link
                    .as_ref()
                    .is_some_and(|link| !link.task.is_finished())
                {
                    return tell(json!({"phone":"busy"}));
                }
                if !project.is_absolute()
                    || project.as_os_str().len() > 4096
                    || project.to_string_lossy().contains(char::is_control)
                    || code.len() > 64
                {
                    return tell(json!({"phone":"invalid"}));
                }
                let confirmation = Uuid::new_v4().to_string();
                let (allow, approved) = oneshot::channel();
                let (lifetime, ended) = oneshot::channel();
                let service = self.service.clone();
                let token = confirmation.clone();
                let task = tokio::spawn(async move {
                    let status = pair(port, project, code, service, token, approved, ended).await;
                    tell(json!({"phone":status}));
                });
                self.link = Some(Session {
                    confirmation,
                    allow: Some(allow),
                    lifetime,
                    task,
                });
            }
            Ok(Action::Allow { confirmation }) => {
                if let Some(link) = &mut self.link {
                    if link.confirmation == confirmation {
                        if let Some(allow) = link.allow.take() {
                            let _ = allow.send(());
                        }
                    }
                }
            }
            Ok(Action::End) => self.close().await,
            Err(_) => {}
        }
    }
}

async fn pair(
    port: u16,
    project: PathBuf,
    code: String,
    service: GoalService,
    confirmation: String,
    approved: oneshot::Receiver<()>,
    mut ended: oneshot::Receiver<()>,
) -> &'static str {
    let options = Options {
        goal: None,
        allow_goals: true,
        allow_resume: false,
        label: "Aixlarity Mac".into(),
        server: format!("http://127.0.0.1:{port}"),
    };
    let app = App::new(project.clone());
    let Ok(relay) = Relay::new(&options.server, options.allow_goals) else {
        return "invalid";
    };
    let Ok(mut bridge) = Bridge::open(&app, &options, service).await else {
        return "notReady";
    };
    // No implicit expansion from a selected subdirectory to its parent repo.
    if bridge.project != project || project.canonicalize().ok().as_ref() != Some(&project) {
        return "invalid";
    }
    let Ok(code) = bridge.pair(code) else {
        return "invalid";
    };
    if ended.try_recv() != Err(oneshot::error::TryRecvError::Empty) {
        return "ended";
    }
    // Let an outstanding exchange complete so its token can also be revoked
    // when the window is closed in the middle of a pairing.
    let Ok(link) = relay.link(&code, &options.label, false, bridge.tag()).await else {
        return "linkFailed";
    };
    drop(code);
    let status = async {
        if link.validate().is_err() {
            return "invalid";
        }
        tell(
            json!({"phone":"confirm", "confirmation":confirmation, "account":link.owner,
            "project":bridge.project, "tools":bridge.approved(), "reference":link.reference()}),
        );
        tokio::select! {
            biased;
            _ = &mut ended => return "ended",
            _ = tokio::time::sleep(Duration::from_secs(120)) => return "expired",
            result = approved => if result.is_err() { return "ended"; }
        }
        tell(json!({"phone":"linked"}));
        tokio::select! {
            biased;
            _ = &mut ended => "ended",
            _ = bridge.watch(&app, &relay, &link) => "disconnected",
        }
    }
    .await;
    // Work already dispatched belongs to the regular desktop scheduler.
    // Disconnecting the phone removes the permission, not those results.
    if relay.unlink(&link).await {
        status
    } else {
        "checkUnlink"
    }
}
