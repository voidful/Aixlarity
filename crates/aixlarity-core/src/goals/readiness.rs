//! Inputs to the local, no-generation first pass. Read each journal once
//! regardless of the number of adapters. Do not cache accounts, prompts or
//! credentials. Only fresh, explicitly sourced windows can guide a new goal.
use std::collections::BTreeMap;

use serde::Serialize;

use super::allocation::Window;
use super::board::Board;
use super::journal::{Event, Record};
use super::launch::EXECUTORS;
use super::price::{self, Price};
use super::spec::Funding;
use super::store::Store;

/// Presence is not a claim about login or ACP permissions. Never launch
/// arbitrary programs just to fill a list of tools on the welcome screen.
pub fn inventory() -> Vec<&'static str> {
    let path = crate::programs::enriched_path();
    let dirs: Vec<_> = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    [
        ("muse", "Muse Code"),
        ("grok", "Grok Build"),
        ("opencode", "OpenCode"),
        ("qwen", "Qwen Code"),
        ("aider", "Aider"),
        ("goose", "Goose"),
        ("cursor-agent", "Cursor Agent"),
        ("cline", "Cline"),
        ("pi", "Pi"),
        ("kimi", "Kimi Code"),
        ("droid", "Droid"),
        ("amp", "Amp"),
        ("hermes", "Hermes Agent"),
        ("continue", "Continue"),
        ("kiro-cli", "Kiro CLI"),
        ("crush", "Crush"),
    ]
    .into_iter()
    .filter_map(|(command, name)| {
        let found = dirs.iter().any(|dir| {
            let suffixes: &[&str] = if cfg!(windows) {
                &[".exe", ".cmd", ".bat"]
            } else {
                &[""]
            };
            suffixes.iter().any(|suffix| {
                let Ok(meta) = dir.join(format!("{command}{suffix}")).metadata() else {
                    return false;
                };
                if !meta.is_file() {
                    return false;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if meta.permissions().mode() & 0o111 == 0 {
                        return false;
                    }
                }
                true
            })
        });
        found.then_some(name)
    })
    .collect()
}

const RECENT_MS: u64 = 15 * 60 * 1000;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Reading {
    pub at: u64,
    #[serde(flatten)]
    pub window: Window,
}

type Recent = BTreeMap<Funding, BTreeMap<String, Reading>>;
pub struct History {
    pub prices: BTreeMap<&'static str, Option<Price>>,
    pub recent: Recent,
}

pub fn history(stores: Vec<Store>, now: u64) -> History {
    let mut recent = Recent::new();
    let boards: Vec<_> = stores
        .into_iter()
        .filter_map(|store| {
            let records = store.read().ok()?;
            let board = Board::replay(&records).ok()?;
            if let Some(source) = board.spec.limits.funding {
                collect(&mut recent, &records, source, &board.spec.executor, now);
            }
            Some(board)
        })
        .collect();
    let prices = EXECUTORS
        .iter()
        .map(|&name| (name, price::price(name, &boards)))
        .collect();
    for agents in recent.values_mut() {
        agents.retain(|_, value| value.window.until > now);
    }
    History { prices, recent }
}

fn collect(recent: &mut Recent, records: &[Record], source: Funding, lead: &str, now: u64) {
    for Record { at, event, .. } in records {
        if *at > now || now - at > RECENT_MS {
            continue;
        }
        let (name, window) = match event {
            Event::Availability { executor, window } => (executor.as_str(), *window),
            Event::UsageLimit {
                executor, until, ..
            } => (
                executor.as_deref().unwrap_or(lead),
                Window {
                    percent_left: 0.,
                    until: *until,
                },
            ),
            _ => continue,
        };
        if !(0.0..=100.0).contains(&window.percent_left) || !EXECUTORS.contains(&name) {
            continue;
        }
        let found = recent.entry(source).or_default();
        // Keep an expired newest reading until the end so it can supersede
        // a still-valid, older one from a different goal.
        if found.get(name).is_none_or(|prior| prior.at <= *at) {
            found.insert(name.to_string(), Reading { at: *at, window });
        }
    }
}

// The phone supplies text and a request to stop at a plan. In particular,
// it cannot grant access to another model, name a project, or set a price.
// Keep the inputs aligned with ui/planning.js for offline recommendations.
fn demand(text: &str) -> usize {
    let request = text.trim().to_ascii_lowercase();
    // Short English terms are words. For example, "api" inside "rapid"
    // doesn't add a backend ticket. Chinese phrases need no whitespace.
    let words: std::collections::BTreeSet<_> = request
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    let has = |terms: &[&str]| terms.iter().any(|term| words.contains(term));
    let includes = |terms: &[&str]| terms.iter().any(|term| request.contains(term));
    let topics = [
        includes(&[
            "畫面",
            "介面",
            "前端",
            "搜尋",
            "篩選",
            "front-end",
            "front end",
        ]) || has(&[
            "ui",
            "frontend",
            "layout",
            "stylesheet",
            "browser",
            "search",
            "filter",
        ]),
        includes(&["後端", "資料庫", "伺服器"])
            || has(&["backend", "server", "schema", "database", "api"]),
        includes(&["測試", "驗證"]) || has(&["test", "tests", "spec", "specs"]),
        includes(&["文件", "說明", "翻譯"]) || has(&["doc", "docs", "documentation", "readme"]),
        includes(&["手機", "行動版"]) || has(&["ios", "android", "mobile", "flutter"]),
    ]
    .into_iter()
    .filter(|v| *v)
    .count();
    let numbered = request
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
            line.starts_with(['-', '*', '•'])
                || (line != rest && rest.starts_with(['.', '、', ')']))
        })
        .count();
    let many = includes(&[
        "每",
        "所有",
        "各個",
        "平行",
        "分別",
        "全專案",
        "多個",
        "parallel",
    ]) || has(&["every", "all", "each"]);
    topics
        .max(numbered)
        .max(if many { 6 } else { 1 })
        .max(request.encode_utf16().count().div_ceil(600))
        .min(12)
}

mod intent;
pub use intent::asks_for_plan;

pub fn client_wish(
    text: String,
    offers: &[super::launch::Offer],
    history: &History,
    now: u64,
    processors: usize,
    free: Option<u64>,
) -> Option<super::Wish> {
    use super::{disk, launch, spec::Quota, Wish};
    if free.is_some_and(|n| n < disk::RESERVE) {
        return None;
    }
    let size = demand(&text);
    let mut best = None;
    for offer in offers {
        let name = offer.id;
        if !offer.compatible
            || offer.problem.is_some()
            || offer.has_key
            || offer.most_workers == 0
            || launch::supports(name, Funding::Client).is_err()
        {
            continue;
        }
        let window = offer.window.filter(|w| w.until > now).or_else(|| {
            history
                .recent
                .get(&Funding::Client)?
                .get(name)
                .filter(|last| {
                    last.at <= now && now - last.at <= RECENT_MS && last.window.until > now
                })
                .map(|last| last.window)
        });
        let capacity = offer.most_workers.min(12);
        let left = window.map(|w| w.percent_left);
        if left.is_some_and(|p| !p.is_finite() || p <= 0. || p > 100.) {
            continue;
        }
        let seats = left.map_or(capacity.min(3), |p| {
            (capacity as f64 * p / 100.).ceil() as usize
        });
        let price = history
            .prices
            .get(name)
            .copied()
            .flatten()
            .filter(|p| p.own);
        let experience = price.map_or(0., |p| (p.tickets as f64 / 5.).min(5.));
        let score = if offer.local { 200. } else { 0. }
            + left.unwrap_or(35.)
            + seats.min(size) as f64 * 6.
            + experience;
        if best.is_none_or(|(previous, _, _, _)| score > previous) {
            best = Some((score, name, seats, price));
        }
    }
    let (_, name, seats, price) = best?;
    let disk = free.map_or(12, |bytes| {
        ((bytes - disk::RESERVE) / (512 << 20)).max(1) as usize
    });
    let workers = size
        .min(seats)
        .min(disk)
        .min((processors.saturating_mul(3) / 4).max(1));
    let per_ticket = price
        .filter(|p| p.high_usd > 0.)
        .map_or(1., |p| p.high_usd.min(2.));
    let usd = (2. + size as f64 * per_ticket).ceil().min(15.);
    Some(Wish {
        text,
        executor: name.into(),
        funding: Some(Funding::Client),
        workers: Some(workers),
        budget_usd: Some(usd),
        quotas: BTreeMap::from([(name.into(), Quota { usd, workers })]),
        team: vec![],
        reviewer: None,
        model: None,
        planning_model: None,
        supervise: false,
        pictures: vec![],
        folders: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_workload_estimates_match_the_browser() {
        for line in include_str!("readiness/workload.tsv").lines() {
            let (expected, text) = line.split_once('\t').unwrap();
            let request = text.replace("\\n", "\n");
            assert_eq!(
                demand(&request),
                expected.parse::<usize>().unwrap(),
                "{text}"
            );
        }
    }

    #[test]
    fn review_requests_match_both_composers() {
        for line in include_str!("readiness/review.tsv").lines() {
            let (action, text) = line.split_once('\t').unwrap();
            assert_eq!(asks_for_plan(text), action == "plan", "{text}");
        }
    }

    fn offer(id: &'static str, remaining: Option<f64>) -> super::super::launch::Offer {
        super::super::launch::Offer {
            id,
            compatible: true,
            models: vec![],
            local: id == "ollama",
            text_only: false,
            most_workers: 12,
            destination: None,
            key_from: None,
            has_key: false,
            version: None,
            problem: None,
            window: remaining.map(|percent_left| Window {
                percent_left,
                until: 100_000,
            }),
        }
    }
    #[test]
    fn choose_one_client_before_booking_any_work() {
        let offers = [
            offer("openai", Some(100.)),
            offer("fake", None),
            offer("codex", Some(0.)),
            offer("claude", Some(75.)),
        ];
        let h = history(vec![], 0);
        let plan =
            |offers: &[_], free| client_wish("所有模組補上測試".into(), offers, &h, 50, 8, free);
        assert!(plan(&offers[..3], None).is_none());
        assert!(plan(&offers, Some(1)).is_none());
        let request = plan(&offers, None).unwrap();
        assert_eq!(request.funding, Some(Funding::Client));
        assert_eq!(request.executor, "claude");
        assert_eq!(request.workers, Some(6));
        assert_eq!(request.quotas["claude"].usd, 8.);
        assert!(request.team.is_empty() && request.reviewer.is_none());
        let local = plan(
            &[offer("claude", Some(100.)), offer("ollama", None)],
            Some(2 << 30),
        )
        .unwrap();
        assert_eq!(local.executor, "ollama");
        assert_eq!(local.workers, Some(2));
        assert!(asks_for_plan("請先規劃，先別改程式"));
        assert!(asks_for_plan("Plan only. Don’t edit files."));
        assert!(!asks_for_plan("update tests"));
    }

    #[test]
    fn a_recent_limit_is_not_an_account_or_a_balance() {
        let now = RECENT_MS + 100;
        let limit = |at| Record {
            at,
            seq: 0,
            event: Event::UsageLimit {
                executor: None,
                until: now + 42,
                reason: "not for display".into(),
            },
        };
        let mut found = Recent::new();
        collect(
            &mut found,
            &[limit(1), limit(now + 1)],
            Funding::Client,
            "claude",
            now,
        );
        assert!(found.is_empty());
        collect(&mut found, &[limit(now)], Funding::Client, "claude", now);
        collect(
            &mut found,
            &[limit(now - 3)],
            Funding::Client,
            "claude",
            now,
        );
        let seen = &found[&Funding::Client]["claude"];
        assert_eq!(seen.at, now);
        assert_eq!(seen.window.percent_left, 0.);
        assert!(!found.contains_key(&Funding::Api));
        assert!(!serde_json::to_string(&found).unwrap().contains("display"));
    }
}
