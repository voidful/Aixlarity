//! Skipping older goals can hide the very questions nobody has answered yet.
//! Keep only fields used for navigation. Prompts, commands and failure details
//! belong to individual goals and should not travel with every progress update.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{Counts, GoalView, NeedKind, State};
use aixlarity_core::goals::Goals;
use serde::Serialize;

use crate::goal_service::GoalService;

#[derive(Clone, Serialize)]
pub struct Summary {
    id: String,
    title: String,
    state: State,
    counts: Counts,
    updated_at: u64,
    pub running: bool,
    pub accepted: bool,
    pub needs: Vec<Group>,
}

#[derive(Clone, Serialize)]
pub struct Group {
    kind: NeedKind,
    tickets: usize,
    /// A common successor of two tickets must not be counted twice.
    /// Report the largest individual impact instead of adding them up.
    most_held_up: usize,
}

impl Summary {
    pub fn active(&self) -> bool {
        !self.accepted
            && (self.running
                || !self.needs.is_empty()
                || matches!(self.state, State::Interrupted | State::NeedsYou))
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
        // Provider limits can change as usage expires even without a write.
        let stable = !running && (view.quotas.is_empty() || view.accepted);
        let summary = Summary::from(view);
        let mut saved = self.0.lock().unwrap();
        if stable {
            if saved.len() >= 4096 {
                saved.retain(|_, item| fresh(item));
            }
            if saved.len() < 4096 {
                saved.insert(
                    store.dir.clone(),
                    Saved {
                        stamp,
                        at: now,
                        summary: summary.clone(),
                    },
                );
            }
        } else {
            saved.remove(&store.dir);
        }
        Ok(summary)
    }
}
