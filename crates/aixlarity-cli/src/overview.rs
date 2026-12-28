//! Skipping older goals can hide the very questions nobody has answered yet.
//! Keep only fields used for navigation. Prompts, commands and failure details
//! belong to individual goals and should not travel with every progress update.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use aixlarity_core::goals::activity::{self, Quiet, Watch};
use aixlarity_core::goals::board::Board;
use aixlarity_core::goals::journal::now_ms;
use aixlarity_core::goals::recap::{Cursor, Unread};
use aixlarity_core::goals::store::Store;
use aixlarity_core::goals::view::{self, Corrections, Counts, GoalView, NeedKind, State};
use aixlarity_core::goals::Goals;
use serde::Serialize;

use crate::goal_service::GoalService;

/// The selected goal already has its own incremental journal stream. Omit
/// only its exact ID, before checking the lock or reading any records. A
/// caller following a deep link also needs to know whether that ID existed.
pub fn stores(project: &Path, skip: Option<&str>) -> (Vec<Store>, Option<Store>) {
    let mut stores = Goals::stores_of(project);
    let selected = skip.and_then(|id| {
        let index = stores
            .iter()
            .position(|store| store.dir.file_name() == Some(id.as_ref()))?;
        Some(stores.remove(index))
    });
    (stores, selected)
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
    // Owner-only navigation. Neither the shared goal stream nor a guest
    // needs to know what the owner thought about a change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrections: Option<Corrections>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub checks_unavailable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<Unread>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recap_unavailable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet: Option<Quiet>,
    #[serde(skip)]
    watches: Vec<Watch>,
    #[serde(skip)]
    position: Option<Cursor>,
    #[serde(skip)]
    has_messages: bool,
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
    /// Replay once for the ordinary view and the private counters. A damaged
    /// personal file must not hide permission requests or real failures.
    pub fn read(store: &Store, running: bool) -> io::Result<Self> {
        let records = store.read()?;
        let board = Board::replay(&records).map_err(io::Error::other)?;
        let mut row = Self::from(view::goal(&board, running, now_ms()));
        if row.has_messages && !row.accepted {
            match store.instruction_corrections(&board) {
                Ok(groups) if !groups.is_empty() => row.corrections = Some(groups.values().sum()),
                Err(_) => row.checks_unavailable = true,
                _ => {}
            }
        }
        if row.active() {
            match store.unread_progress(&records) {
                Ok((position, progress)) => {
                    row.position = Some(position);
                    row.unread = (progress.updated > 0).then_some(progress);
                }
                Err(_) => row.recap_unavailable = true,
            }
        }
        row.watches = Watch::occupied(store, &board, running);
        row.refresh_activity();
        Ok(row)
    }

    fn refresh_activity(&mut self) {
        // An occupied slot may cross the threshold or report new activity
        // between journal writes. Never reuse the cached time or the text.
        if !self.watches.is_empty() {
            self.quiet = activity::quiet(&self.watches, now_ms());
        }
    }

    pub fn check_attention(&self) -> bool {
        // A correction still being handled by an agent is progress. It
        // becomes a decision again when it is integrated or put on hold.
        self.checks_unavailable
            || self
                .corrections
                .is_some_and(|c| c.ready + c.no_ticket + c.held > 0)
    }

    pub fn active(&self) -> bool {
        !self.accepted
            && (self.running
                || self.check_attention()
                || !self.needs.is_empty()
                || matches!(self.state, State::Interrupted | State::NeedsYou))
    }

    /// Match the “Needs you” group in ui/overview.js. A completed goal
    /// awaiting acceptance belongs to the separate review queue.
    pub fn needs_attention(&self) -> bool {
        !self.accepted
            && (matches!(self.state, State::NeedsYou | State::Interrupted)
                || self.check_attention()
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
            has_messages: view.has_messages,
            corrections: None,
            checks_unavailable: false,
            position: None,
            quiet: None,
            watches: Vec::new(),
            unread: None,
            recap_unavailable: false,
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
    // Personal decisions are atomic replacements in this directory. They
    // leave the event sequence alone, including decisions made by the CLI.
    checked_dir: Option<SystemTime>,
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
        let cached = self
            .0
            .lock()
            .unwrap()
            .get(&store.dir)
            .filter(|saved| stamp == saved.stamp && fresh(saved))
            .map(|saved| (saved.summary.clone(), saved.checked_dir));
        let modified = || fs::metadata(&store.dir)?.modified();
        if let Some((mut summary, previous)) = cached {
            if !summary.checks_unavailable
                && !summary.recap_unavailable
                && (previous.is_none() || Some(modified()?) == previous)
                && summary
                    .position
                    .is_none_or(|cursor| cursor.still_current(store))
            {
                summary.refresh_activity();
                return Ok(summary);
            }
        }
        // Sample before reading decisions so a concurrent rename invalidates
        // this snapshot on the next poll. Idle goals without instructions
        // keep the fast path with only the journal stamp and running flag.
        let before = modified()?;
        let summary = Summary::read(store, running)?;
        let checked_dir = (summary.has_messages && !summary.accepted).then_some(before);
        let mut saved = self.0.lock().unwrap();
        if saved.len() >= 4096 {
            saved.retain(|_, item| fresh(item));
        }
        if saved.len() < 4096 || saved.contains_key(&store.dir) {
            saved.insert(
                store.dir.clone(),
                Saved {
                    stamp,
                    checked_dir,
                    at: now,
                    summary: summary.clone(),
                },
            );
        }
        Ok(summary)
    }
}
