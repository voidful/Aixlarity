//! The screen on another device, for the user or for somebody who may only look.
//!
//! This program listens on this computer only, and that stays so. Whoever wants it
//! elsewhere brings a way here that is encrypted and lets only the right people in:
//! `tailscale serve`, a tunnel, a proxy of the company. The user says under which
//! address it arrives, and requests for that name are answered, too.
//!
//! There are two kinds of links. One is for a device of the user, works once, and can do
//! everything. The other is for a guest: it shows one goal, can be opened by several
//! people, and ends when the user says so. What a guest may ask is a list here, not a
//! button that the page hides.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aixlarity_core::goals::sandbox::{in_home, DOOR};
use aixlarity_core::goals::view::{GoalView, State};
use aixlarity_core::notify::Address;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// All that a guest can ask for, and only about the goal of their link.
const FOR_GUESTS: &[&str] = &[
    "goals/view",
    "goals/dossier",
    "goals/ticket_diff",
    "goals/diff",
];

/// Who sends a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Visitor {
    Owner,
    Guest(Guest),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Guest {
    pub project: String,
    pub goal: String,
}

impl Visitor {
    /// `call` is what the page wants, see `Site::call`.
    pub fn may(&self, call: &Value) -> bool {
        let Self::Guest(guest) = self else {
            return true;
        };
        let method = call["method"].as_str().unwrap_or("");
        FOR_GUESTS.contains(&method)
            && call["params"]["with_position"] != true
            // Earlier versions can contain changes since removed. Share only
            // the current combined result, exactly as the guest link promises.
            && !(method == "goals/diff" && call["params"].get("since").is_some())
            && guest.is_about(&call["project"], &call["params"]["goal"])
    }

    pub fn may_follow(&self, project: &Value, goal: &Value) -> bool {
        match self {
            Self::Owner => true,
            Self::Guest(guest) => guest.is_about(project, goal),
        }
    }
}

impl Guest {
    fn is_about(&self, project: &Value, goal: &Value) -> bool {
        *project == *self.project && *goal == *self.goal
    }
}

/// `https://mac.example.ts.net`, as the browser of another device sees this program.
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    host: String,
}

impl Outside {
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || {
            "This has to be an address like https://my-computer.example.net, without a path"
                .to_string()
        };
        let text = text.trim().trim_end_matches('/').to_lowercase();
        // Everything that is typed there can start agents, so nobody on the way may
        // read it.
        let host = text.strip_prefix("https://").ok_or_else(bad)?;
        let (name, port) = host.split_once(':').unwrap_or((host, "443"));
        let fits = |c: char| c.is_ascii_alphanumeric() || "-.".contains(c);
        let is_name = name.contains('.') && !name.starts_with('.') && name.chars().all(fits);
        match is_name && port.parse::<u16>().is_ok_and(|port| port > 0) {
            // A browser leaves the usual port out.
            true => Ok(Self {
                host: host.strip_suffix(":443").unwrap_or(host).to_string(),
            }),
            false => Err(bad()),
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn origin(&self) -> String {
        format!("https://{}", self.host)
    }
}

/// What the user has set up, kept for the next start.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub address: Option<String>,
    /// Whoever has it can write to the user, see [`Address`].
    pub messages: Option<String>,
    /// In which language messages are.
    pub language: Option<String>,
}

impl Settings {
    /// Beside the codes that open the screen: no agent can look there.
    fn file() -> Option<PathBuf> {
        Some(in_home(DOOR)?.join("share.json"))
    }

    pub fn read() -> Self {
        let text = Self::file().and_then(|file| fs::read(file).ok());
        text.and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let file = Self::file().ok_or_else(|| io::Error::other("no home folder"))?;
        crate::door::make_private(file.parent().expect("it is in a folder"))?;
        fs::write(file, serde_json::to_vec_pretty(self)?)
    }

    pub fn outside(&self) -> Option<Outside> {
        Outside::parse(self.address.as_deref()?).ok()
    }

    pub fn messages(&self) -> Option<Address> {
        Address::parse(self.messages.as_deref()?).ok()
    }

    pub fn say(&self, reason: Reason) -> &'static str {
        let is_chinese = self.language.as_deref() == Some("zh-Hant");
        match (reason, is_chinese) {
            (Reason::Finished, false) => "All tickets are integrated. The result waits for you.",
            (Reason::Finished, true) => "所有工單已整合，請確認成果。",
            (Reason::Needed, false) => "Something waits for your answer.",
            (Reason::Needed, true) => "有待處理的請求。",
            (Reason::Planned, false) => "The plan is ready.",
            (Reason::Planned, true) => "規劃完成，請確認工單。",
            (Reason::Try, false) => "This is how it looks when an agent needs you.",
            (Reason::Try, true) => "這是測試通知。代理需要你處理時會傳送類似訊息。",
        }
    }
}

/// For `aixlarity ui --at`.
pub fn arrives_at(address: &str) -> anyhow::Result<()> {
    let outside = Outside::parse(address).map_err(anyhow::Error::msg)?;
    let mut settings = Settings::read();
    settings.address = Some(outside.origin());
    Ok(settings.save()?)
}

/// Decides when a message is due. Somebody who sits at the screen answers within a
/// minute, and their phone stays quiet.
#[derive(Debug, Default)]
pub struct Patience {
    waits: HashMap<PathBuf, Waits>,
}

#[derive(Debug)]
struct Waits {
    why: Option<Reason>,
    since: Instant,
    told: bool,
}

impl Patience {
    pub const LASTS: Duration = Duration::from_secs(60);

    /// Whether a goal has to be looked at, also when nobody works on it any more.
    pub fn waits_for(&self, goal: &Path) -> bool {
        self.waits.contains_key(goal)
    }

    /// Tell it how things stand. The answer: what to say now.
    pub fn hear(
        &mut self,
        goal: &Path,
        why: Option<Reason>,
        at_work: bool,
        now: Instant,
    ) -> Option<Reason> {
        let new = || Waits {
            why,
            since: now,
            told: false,
        };
        let waits = self.waits.entry(goal.to_path_buf()).or_insert_with(new);
        if waits.why != why {
            *waits = new();
        }
        let is_due = !waits.told && now.duration_since(waits.since) >= Self::LASTS;
        let says = why.filter(|_| is_due);
        waits.told |= says.is_some();
        if !at_work && (waits.told || why.is_none()) {
            self.waits.remove(goal);
        }
        says
    }
}

/// Why somebody should look, see `reasonToLook` in `ui/notify.js`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    Finished,
    Needed,
    Planned,
    /// The user wants to see whether messages arrive.
    Try,
}

impl Reason {
    pub fn to_look_at(goal: &GoalView) -> Option<Self> {
        match goal.state {
            State::Finished => Some(Self::Finished),
            State::Accepted => None,
            _ if !goal.needs.is_empty() => Some(Self::Needed),
            State::Draft if goal.counts.total > 0 => Some(Self::Planned),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_guest_sees_one_goal_and_changes_nothing() {
        let guest = Visitor::Guest(Guest {
            project: "/a".into(),
            goal: "search-1".into(),
        });
        let ask = |method: &str, project: &str, goal: &str| {
            let call = json!({"method": method, "project": project, "params": {"goal": goal}});
            (guest.may(&call), Visitor::Owner.may(&call))
        };
        assert_eq!(ask("goals/view", "/a", "search-1"), (true, true));
        assert_eq!(ask("goals/diff", "/a", "search-1"), (true, true));
        let previous = json!({"method":"goals/diff", "project":"/a",
            "params":{"goal":"search-1","since":"old"}});
        assert!(!guest.may(&previous));
        assert!(Visitor::Owner.may(&previous));
        // Another goal, also one whose name begins the same, and another project.
        assert_eq!(ask("goals/view", "/a", "search"), (false, true));
        assert_eq!(ask("goals/view", "/b", "search-1"), (false, true));
        for method in [
            // The owner's reading position stays private, even on this goal.
            "goals/deliveries",
            "goals/check_instruction",
            "goals/instruction_issues",
            "goals/recap",
            "goals/recap_seen",
            "goals/specs",
            "goals/change_recorded",
            "goals/explain",
            "goals/command",
            "goals/preview_quotas",
            "goals/accept",
            "goals/remove",
            "goals/open",
            "goals/publish",
            "goals/key",
            "goals/help",
            "goals/list",
            "share/link",
            "projects/browse",
            "projects/list",
            "",
        ] {
            assert_eq!(ask(method, "/a", "search-1"), (false, true), "{method}");
        }
        assert!(!guest.may(&json!({"method": "goals/view"})));
        assert!(guest.may_follow(&json!("/a"), &json!("search-1")));
        assert!(!guest.may_follow(&json!("/a"), &Value::Null));
    }

    #[test]
    fn calls_once_and_only_who_does_not_answer() {
        let mut patience = Patience::default();
        let (goal, begin) = (Path::new("/goal"), Instant::now());
        let mut hear = |seconds, why, at_work| {
            let now = begin + Duration::from_secs(seconds);
            patience.hear(goal, why, at_work, now)
        };
        let needed = Some(Reason::Needed);
        assert_eq!(hear(0, None, true), None);
        assert_eq!(hear(5, needed, true), None);
        // Answered at the screen.
        assert_eq!(hear(30, None, true), None);
        assert_eq!(hear(35, needed, true), None);
        assert_eq!(hear(90, needed, true), None);
        assert_eq!(hear(95, needed, true), needed);
        assert_eq!(hear(300, needed, true), None, "once is enough");
        // Its end is news, also when the engine is gone.
        let finished = Some(Reason::Finished);
        assert_eq!(hear(305, finished, false), None);
        assert_eq!(hear(365, finished, false), finished);
        assert!(!patience.waits_for(goal));
    }

    #[test]
    fn only_an_encrypted_way_leads_here() {
        let host = |text| Outside::parse(text).map(|it| it.host().to_string());
        assert_eq!(
            host(" https://Mac.tail1.ts.net/ "),
            Ok("mac.tail1.ts.net".into())
        );
        assert_eq!(host("https://a.example:443"), Ok("a.example".into()));
        assert_eq!(host("https://a.example:8443"), Ok("a.example:8443".into()));
        for bad in [
            "http://a.example",
            "a.example",
            "https://a.example/path",
            "https://user@a.example",
            "https://localhost",
            "https://a.example:0",
            "https://.example",
        ] {
            assert!(host(bad).is_err(), "{bad}");
        }
    }
}
