//! Skipping older goals can hide the very questions nobody has answered yet.
//! Keep only fields used for navigation. Prompts, commands and failure details
//! belong to individual goals and should not travel with every progress update.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{Counts, GoalView, NeedKind, State};
use aixlarity_core::goals::Goals;
use serde::Serialize;

use crate::goal_service::GoalService;

/// The selected goal already has its own incremental journal stream. Omit
/// only its exact ID, before checking the lock or reading any records. A
/// caller following a deep link also needs to know whether that ID existed.
pub fn stores(project: &Path, skip: Option<&str>) -> (Vec<Store>, bool) {
    let mut stores = Goals::stores_of(project);
    let count = stores.len();
    if let Some(id) = skip {
        stores.retain(|store| store.dir.file_name() != Some(id.as_ref()));
    }
    let found = stores.len() != count;
    (stores, found)
}

#[derive(Clone, Serialize)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub state: State,
    counts: Counts,
    updated_at: u64,
    pub running: bool,
    pub accepted: bool,
    pub needs: Vec<Group>,
}

#[derive(Clone, Serialize)]
pub struct Group {
    pub kind: NeedKind,
    tickets: usize,
    /// A common successor of two tickets must not be counted twice.
    /// Report the largest individual impact instead of adding them up.
    most_held_up: usize,
    /// Only an actual request starts a clock. Plan and result items carry
    /// ticket timestamps too, but they don't say when the owner was asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    oldest_since: Option<u64>,
    /// Safe categories for navigating back to a decision. Keep its contents
    /// and the identifiers that could answer it in the selected goal.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub context_blocked: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub review_pending: bool,
}

impl Summary {
    pub fn active(&self) -> bool {
        !self.accepted
            && (self.running
                || !self.needs.is_empty()
                || matches!(self.state, State::Interrupted | State::NeedsYou))
    }

    /// Match the “Needs you” group in ui/overview.js. A completed goal
    /// awaiting acceptance belongs to the separate review queue.
    pub fn needs_attention(&self) -> bool {
        !self.accepted
            && (matches!(self.state, State::NeedsYou | State::Interrupted)
                || self
                    .needs
                    .iter()
                    .any(|n| !matches!(n.kind, NeedKind::Accept | NeedKind::Suggestion)))
    }

    pub fn oldest_since(&self) -> Option<u64> {
        self.needs.iter().filter_map(|n| n.oldest_since).min()
    }

    pub fn impact(&self) -> usize {
        self.needs.iter().map(|n| n.most_held_up).max().unwrap_or(0)
    }

    pub fn priority(&self, other: &Self, oldest_first: bool) -> std::cmp::Ordering {
        let age = self
            .oldest_since()
            .unwrap_or(u64::MAX)
            .cmp(&other.oldest_since().unwrap_or(u64::MAX));
        let impact = other.impact().cmp(&self.impact());
        let order = if oldest_first {
            age.then(impact)
        } else {
            impact.then(age)
        };
        order.then(self.updated_at.cmp(&other.updated_at))
    }
}

impl From<GoalView> for Summary {
    fn from(view: GoalView) -> Self {
        Self {
            id: view.id,
            title: view.title,
            state: view.state,
            counts: view.counts,
            updated_at: view.updated_at,
            running: view.running,
            accepted: view.accepted,
            needs: view
                .needs
                .into_iter()
                .map(|need| Group {
                    kind: need.kind,
                    tickets: need.items.len(),
                    oldest_since: match need.kind {
                        NeedKind::Approve | NeedKind::Look => need
                            .items
                            .iter()
                            .map(|item| item.since)
                            .filter(|time| *time > 0)
                            .min(),
                        _ => None,
                    },
                    context_blocked: need.items.iter().any(|item| item.context_blocked),
                    review_pending: need.items.iter().any(|item| item.review.is_some()),
                    most_held_up: need
                        .items
                        .iter()
                        .map(|item| item.holds_up)
                        .max()
                        .unwrap_or(0),
                })
                .collect(),
        }
    }
}

#[derive(PartialEq)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
    running: bool,
}

struct Saved {
    stamp: Stamp,
    at: Instant,
    summary: Summary,
}

#[derive(Default)]
pub struct Overview(Mutex<HashMap<PathBuf, Saved>>);

impl Overview {
    // Called on a blocking thread. Never hold the mutex while reading the
    // journal or looking at the engine. A size change catches even two writes
    // in the same filesystem clock tick. A crash can change only the lock.
    pub fn get(&self, service: &GoalService, store: &Store) -> io::Result<Summary> {
        let running = service.is_at_work(store) || store.is_running();
        let file = fs::metadata(store.journal())?;
        let stamp = Stamp {
            bytes: file.len(),
            modified: file.modified()?,
            running,
        };
        let now = Instant::now();
        let fresh =
            |saved: &Saved| now.saturating_duration_since(saved.at) < Duration::from_secs(60);
        if let Some(saved) = self.0.lock().unwrap().get(&store.dir) {
            if stamp == saved.stamp && fresh(saved) {
                return Ok(saved.summary.clone());
            }
        }
        let view = Goals::look(store, running)?;
        // The full view includes time-sensitive provider windows and retry
        // hints. Summary omits both. Its counts, state and decisions depend
        // only on the journal and the running flag, even during a long turn.
        let summary = Summary::from(view);
        let mut saved = self.0.lock().unwrap();
        if saved.len() >= 4096 {
            saved.retain(|_, item| fresh(item));
        }
        if saved.len() < 4096 || saved.contains_key(&store.dir) {
            saved.insert(
                store.dir.clone(),
                Saved {
                    stamp,
                    at: now,
                    summary: summary.clone(),
                },
            );
        }
        Ok(summary)
    }
}
