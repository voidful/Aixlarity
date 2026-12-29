//! Optional desktop analytics. Do not forward RPCs. A window can report a fixed
//! outcome only after the local owner opts in. No Google code runs in the UI.
//! Neither the RPC key nor the local permission is an analytics identifier.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;
use uuid::Uuid;

const RELAY: &str = "https://desktop-usage.aixlarity.com/v1/events";
const LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Language {
    ZhTw,
    En,
}

// Keep a second, typed boundary between the page and the network. The same
// vocabulary is independently checked at the Worker (ui/usage-codes.js).
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
enum Task {
    Project,
    Demo,
    Plan,
    Goal,
    Dispatch,
    Quota,
    Direct,
    Recap,
    Report,
    Review,
    Accept,
    Oversight,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Pain {
    Setup,
    Repo,
    Login,
    Plan,
    Quota,
    Waiting,
    Approval,
    Review,
    Mobile,
    Other,
    None,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Need {
    Setup,
    Providers,
    Examples,
    Quota,
    Progress,
    Oversight,
    Handoff,
    Review,
    Recovery,
    Alerts,
    Mobile,
    Other,
    None,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Allow { lang: Language },
    Stop { permit: String },
    Record { permit: String, event: Event },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Event {
    Operation { task: Task, ok: bool },
    NeedOpen {},
    NeedCancel {},
    NeedSubmit { pain: Pain, need: Need },
}

#[derive(Default)]
pub struct Usage(Mutex<HashMap<String, Window>>);

struct Window {
    opened: Instant,
    client: String,
    lang: Language,
    active: watch::Sender<()>,
    tasks: HashMap<Task, bool>,
    survey_opened: bool,
    cancelled: bool,
    submitted: bool,
}

struct Delivery {
    body: Value,
    active: watch::Receiver<()>,
}

impl Window {
    fn new(lang: Language) -> Self {
        Self {
            opened: Instant::now(),
            client: Uuid::new_v4().simple().to_string(),
            lang,
            active: watch::channel(()).0,
            tasks: Default::default(),
            survey_opened: false,
            cancelled: false,
            submitted: false,
        }
    }

    fn delivery(&self, event: Value) -> Delivery {
        Delivery {
            body: json!({"consent":"desktop-v1", "client":self.client, "lang":self.lang, "event":event}),
            active: self.active.subscribe(),
        }
    }

    // A second success after a first failure has its own count. Never count
    // automatic refreshes or repeated clicks as separate people or attempts.
    fn observe(&mut self, event: Event) -> Option<Delivery> {
        let event = match event {
            Event::Operation { task, ok } => {
                let outcome = match (self.tasks.get(&task), ok) {
                    (None, true) => "done",
                    (None, false) => "blocked",
                    (Some(false), true) => "recovered",
                    _ => return None,
                };
                self.tasks.insert(task, ok);
                json!({"kind":"operation","task":task,"outcome":outcome})
            }
            Event::NeedOpen {} if !self.survey_opened => {
                self.survey_opened = true;
                json!({"kind":"need_open"})
            }
            Event::NeedCancel {} if self.survey_opened && !self.cancelled && !self.submitted => {
                self.cancelled = true;
                json!({"kind":"need_cancel"})
            }
            Event::NeedSubmit { pain, need } if self.survey_opened && !self.submitted => {
                self.submitted = true;
                json!({"kind":"need_submit","pain":pain,"need":need})
            }
            _ => return None,
        };
        Some(self.delivery(event))
    }
}

impl Delivery {
    async fn send(mut self) -> bool {
        // A revoked permission drops the sender. Abandon any outstanding
        // request, without a retry queue, even if a reply never arrives.
        tokio::select! {
            biased;
            _ = self.active.changed() => false,
            sent = post(&self.body) => sent,
        }
    }
}

async fn post(body: &Value) -> bool {
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
    else {
        return false;
    };
    client
        .post(RELAY)
        .json(body)
        .send()
        .await
        .is_ok_and(|r| r.status() == reqwest::StatusCode::NO_CONTENT)
}

impl Usage {
    pub async fn handle(&self, bytes: &[u8]) -> Value {
        self.handle_with(bytes, Delivery::send).await
    }

    async fn handle_with<F: std::future::Future<Output = bool>>(
        &self,
        bytes: &[u8],
        deliver: impl FnOnce(Delivery) -> F,
    ) -> Value {
        if bytes.len() > 256 {
            return json!({"ok":false});
        }
        let Ok(action) = serde_json::from_slice(bytes) else {
            return json!({"ok":false});
        };
        // Never hold the lock during a network operation or block a goal on it.
        let (permit, delivery, opening) = {
            let mut windows = self.0.lock().unwrap();
            windows.retain(|_, s| s.opened.elapsed() < LIFETIME);
            match action {
                Action::Allow { lang } => {
                    if windows.len() >= 64 {
                        return json!({"ok":false});
                    }
                    let permit = Uuid::new_v4().simple().to_string();
                    let window = Window::new(lang);
                    let start = window.delivery(json!({"kind":"start"}));
                    windows.insert(permit.clone(), window);
                    (permit, start, true)
                }
                Action::Stop { permit } => {
                    windows.remove(&permit);
                    return json!({"ok":true});
                }
                Action::Record { permit, event } => {
                    let Some(window) = windows.get_mut(&permit) else {
                        return json!({"ok":false});
                    };
                    let Some(outgoing) = window.observe(event) else {
                        return json!({"ok":false});
                    };
                    (permit, outgoing, false)
                }
            }
        };
        let sent = deliver(delivery).await;
        let mut windows = self.0.lock().unwrap();
        if !sent || !windows.contains_key(&permit) {
            windows.remove(&permit);
            return json!({"ok":false});
        }
        if opening {
            json!({"ok":true,"permit":permit})
        } else {
            json!({"ok":true})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn local(usage: &Usage, body: Value, sent: &mut Vec<Value>) -> Value {
        usage
            .handle_with(&serde_json::to_vec(&body).unwrap(), |delivery| {
                sent.push(delivery.body);
                std::future::ready(true)
            })
            .await
    }

    #[tokio::test]
    async fn permission_is_explicit_per_window_and_never_sent() {
        let usage = Usage::default();
        let mut sent = Vec::new();
        let allow = json!({"kind":"allow","lang":"zh_tw"});
        let report =
            |permit: &str, event: Value| json!({"kind":"record","permit":permit,"event":event});
        let operation = |ok| json!({"kind":"operation","task":"plan","ok":ok});
        for input in [
            report("missing", operation(false)),
            json!({"kind":"allow","lang":"zh_tw","name":"private"}),
            json!({"kind":"allow","lang":"test"}),
            json!({"kind":"allow","lang":"en","client":"private"}),
        ] {
            assert_eq!(local(&usage, input, &mut sent).await["ok"], false);
        }
        assert!(sent.is_empty());
        let first = local(&usage, allow.clone(), &mut sent).await;
        let other = local(&usage, allow, &mut sent).await;
        let permit = first["permit"].as_str().unwrap();
        assert_ne!(first, other);
        assert_ne!(sent[0]["client"], sent[1]["client"]);
        let client = sent[0]["client"].clone();
        let random = Uuid::parse_str(client.as_str().unwrap()).unwrap();
        assert_eq!(random.get_version_num(), 4);
        assert_eq!(
            sent[0],
            json!({
                "consent":"desktop-v1","client":client,"lang":"zh_tw","event":{"kind":"start"}
            })
        );
        let record = |event| report(permit, event);
        for input in [
            json!({"kind":"operation","task":"plan","ok":false,"error":"private"}),
            json!({"kind":"operation","task":"goal/name","ok":true}),
            json!({"kind":"operation","task":"goal","ok":"yes"}),
            json!({"kind":"need_open","project":"private"}),
            json!({"kind":"need_submit","pain":"repo","need":"progress"}),
            json!({"kind":"need_cancel"}),
        ] {
            assert_eq!(local(&usage, record(input), &mut sent).await["ok"], false);
        }
        assert_eq!(sent.len(), 2);
        for success in [false, false, true, true, false] {
            local(&usage, record(operation(success)), &mut sent).await;
        }
        assert_eq!(sent.len(), 4);
        assert_eq!(
            sent[2]["event"],
            json!({"kind":"operation","task":"plan","outcome":"blocked"})
        );
        assert_eq!(sent[3]["event"]["outcome"], "recovered");
        assert_eq!(sent[3]["client"], client);
        let submit = json!({"kind":"need_submit","pain":"approval","need":"handoff"});
        for event in [
            json!({"kind":"need_open"}),
            json!({"kind":"need_cancel"}),
            submit.clone(),
        ] {
            assert_eq!(local(&usage, record(event), &mut sent).await["ok"], true);
        }
        assert_eq!(local(&usage, record(submit), &mut sent).await["ok"], false);
        assert_eq!(sent.len(), 7);
        assert!(!serde_json::to_string(&sent).unwrap().contains(permit));
        local(&usage, json!({"kind":"stop","permit":permit}), &mut sent).await;
        let open = json!({"kind":"operation","task":"project","ok":true});
        assert_eq!(
            local(&usage, record(open.clone()), &mut sent).await["ok"],
            false
        );
        let second = other["permit"].as_str().unwrap();
        assert_eq!(
            local(&usage, report(second, open.clone()), &mut sent).await["ok"],
            true
        );
        assert_eq!(sent[7]["event"]["outcome"], "done");
        usage.0.lock().unwrap().get_mut(second).unwrap().opened -= LIFETIME;
        assert_eq!(
            local(&usage, report(second, open), &mut sent).await["ok"],
            false
        );
        assert!(usage.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn stop_drops_a_pending_delivery_and_no_failure_is_retried() {
        let usage = Usage::default();
        let mut sent = Vec::new();
        let allow = json!({"kind":"allow","lang":"en"});
        let response = local(&usage, allow.clone(), &mut sent).await;
        let permit = response["permit"].as_str().unwrap();
        let mut pending = usage.0.lock().unwrap()[permit].active.subscribe();
        local(&usage, json!({"kind":"stop","permit":permit}), &mut sent).await;
        assert!(pending.changed().await.is_err());
        let result = usage
            .handle_with(&serde_json::to_vec(&allow).unwrap(), |_| async { false })
            .await;
        assert_eq!(result, json!({"ok":false}));
        assert!(usage.0.lock().unwrap().is_empty());
        assert_eq!(sent.len(), 1);
    }
}
