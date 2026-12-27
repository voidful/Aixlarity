//! Keeps the picture of a goal up to date, whoever is working on it.
//!
//! It reads the journal as it grows instead of asking the engine. So it makes no
//! difference whether the engine runs in this process, in another one, or not at
//! all, and watching a goal can never slow it down.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use super::activity;
use super::board::{Board, Request};
use super::forecast::{forecast, Forecast};
use super::journal::{now_ms, Mode, Tail};
use super::picture::{picture, Clip, Frame, Memory};
use super::planner;
use super::repo::failed;
use super::spec::Edit;
use super::store::Store;
use super::timeline::{areas, extend_areas, lately, rows, suggest, News, Row};
use super::view::{self, GoalView};

/// Without news an estimate gets old slowly: the agents at work are later than
/// expected, and everything after them, too.
const OLD_MS: u64 = 5_000;
/// More does not fit next to what needs the user.
const NEWS: usize = 14;

pub struct Follower {
    store: Store,
    tail: Tail,
    board: Board,
    /// Shared by all who look at this goal, and kept for the next one who does.
    memory: Arc<Mutex<Memory>>,
    /// A suggestion, and the goal as it would be with it.
    suggestion: Option<(Edit, Board)>,
    forecast: Option<Forecast>,
    waits: view::WaitSummary,
    /// What the last update said.
    told: Option<Told>,
}

struct Told {
    at: u64,
    goal: GoalView,
    rows: Vec<Row>,
    clips: Vec<Option<Clip>>,
    frame: Frame,
    news: Vec<News>,
}

/// What is different since the last look.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Update {
    pub at: u64,
    /// The present in the picture, and whether it moves on with the clock.
    pub now: u64,
    pub runs: bool,
    pub goal: GoalView,
    /// Rows with their position. The first update has all of them.
    pub rows: Vec<(usize, Row)>,
    /// How many rows there are. Tickets that were only suggested can go again.
    pub length: usize,
    /// Where they are in the picture, also with their position.
    pub clips: Vec<(usize, Option<Clip>)>,
    /// Everything from here on is missing if it is still the same.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forecast: Option<Forecast>,
    /// Whole-goal live waits. Send an empty summary when the final wait ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waits: Option<view::WaitSummary>,
    /// If the forecast is for a suggestion: how long the rest takes without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_without: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub news: Option<Vec<News>>,
}

impl Follower {
    pub fn open(store: Store, memory: Arc<Mutex<Memory>>) -> io::Result<Self> {
        let mut tail = Tail::open(&store.journal())?;
        let board = Board::replay(&tail.read()?).map_err(failed)?;
        let mut follower = Self {
            store,
            tail,
            board,
            memory,
            suggestion: None,
            forecast: None,
            waits: view::WaitSummary::default(),
            told: None,
        };
        let memory = Arc::clone(&follower.memory);
        follower.settle(&mut memory.lock().unwrap_or_else(PoisonError::into_inner));
        Ok(follower)
    }

    /// Work out what a suggestion means, and where new tickets belong.
    fn settle(&mut self, memory: &mut Memory) {
        let count = self.board.tickets.len();
        let is_draft = self.board.mode == Mode::Draft;
        if memory.areas.is_empty() || is_draft && memory.areas.len() != count {
            memory.start_anew(areas(&self.board));
        }
        memory.areas.truncate(count);
        extend_areas(&mut memory.areas, &self.board);
        let request = self.board.request.as_ref();
        self.suggestion = request.and_then(Request::suggestion).and_then(|edit| {
            let after = self.board.with(edit).ok()?;
            Some((edit.clone(), after))
        });
        if let Some((_, after)) = &self.suggestion {
            extend_areas(&mut memory.areas, after);
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    /// `None` if nothing changed. `running`: whether a process works on it.
    pub fn look(&mut self, running: bool) -> io::Result<Option<Update>> {
        let news = self.tail.read()?;
        for record in &news {
            self.board.apply(record).map_err(failed)?;
        }
        let memory = Arc::clone(&self.memory);
        let memory = &mut *memory.lock().unwrap_or_else(PoisonError::into_inner);
        if !news.is_empty() {
            self.settle(memory);
        }
        let now = now_ms();
        let mut goal = view::goal(&self.board, running, now);
        if let (Some(view), Some(request)) = (&mut goal.request, &self.board.request) {
            if request.is_busy() {
                view.doing = activity::last(&planner::records(&self.store, request));
            }
        }
        let areas = &memory.areas[..self.board.tickets.len()];
        let mut rows = rows(&self.board, &self.store, areas);
        // Activity logs can change several times a second while the plan
        // stays the same. Reuse the last decision unless the journal or a
        // provider timer changed. A plain (non-quota) goal can rest too.
        let previous = self.told.as_ref().filter(|last| {
            news.is_empty()
                && last.goal.quotas == goal.quotas
                && last.goal.room == goal.room
                && self
                    .board
                    .resting
                    .values()
                    .all(|(until, _)| (last.at < *until) == (now < *until))
        });
        let mut waits = None;
        if let Some(previous) = previous {
            for (row, old) in rows.iter_mut().zip(&previous.rows) {
                row.dispatch.clone_from(&old.dispatch);
            }
        } else {
            let dispatch = super::scheduler::explain(&self.board, goal.room.agents, now);
            // Do not count suggested tickets. They have no permission to run.
            let summary = view::wait_summary(&self.board, &dispatch);
            if self.told.is_none() || summary != self.waits {
                self.waits = summary;
                waits = Some(self.waits.clone());
            }
            for (row, decision) in rows.iter_mut().zip(dispatch) {
                row.dispatch = decision;
            }
        }
        if let Some((edit, after)) = &self.suggestion {
            suggest(&mut rows, edit, after, &self.store, &memory.areas);
        }

        let at_work = running && self.board.mode != Mode::Draft;
        let of = |board: &Board| {
            let workers = super::throttle::room(board, view::agents(board)).agents;
            forecast(board, workers, now)
        };
        let after = self.suggestion.as_ref().map(|(_, after)| after);
        let is_old = |known: &Forecast| at_work && now >= known.at + OLD_MS;
        let known = self.forecast.take();
        let known = known.filter(|known| news.is_empty() && !is_old(known));
        let is_new = known.is_none();
        let finish_without = after.filter(|_| is_new).and_then(|_| {
            let before = of(&self.board);
            (before.unaffordable == 0).then_some(before.finish)
        });
        let forecast = known.unwrap_or_else(|| of(after.unwrap_or(&self.board)));
        let present = if at_work { now } else { self.board.updated_at };
        let idle = &self.board.idle;
        let shown = picture(&rows, &forecast, idle, present, at_work, memory);
        let news = lately(&self.board, NEWS);

        let told = self.told.as_ref();
        let update = Update {
            at: now,
            now: shown.now,
            runs: shown.runs,
            rows: changed(told.map_or(&[], |told| &told.rows), &rows),
            length: rows.len(),
            clips: changed(told.map_or(&[], |told| &told.clips), &shown.clips),
            frame: (told.map(|told| &told.frame) != Some(&shown.frame))
                .then(|| shown.frame.clone()),
            forecast: is_new.then(|| forecast.clone()),
            waits,
            finish_without,
            news: (told.map(|told| &told.news) != Some(&news)).then(|| news.clone()),
            goal,
        };
        self.forecast = Some(forecast);
        let is_same = told.is_some_and(|told| {
            told.goal == update.goal && told.rows.len() == update.length && !is_new
        });
        if is_same
            && update.rows.is_empty()
            && update.clips.is_empty()
            && update.frame.is_none()
            && update.waits.is_none()
        {
            return Ok(None);
        }
        self.told = Some(Told {
            at: now,
            goal: update.goal.clone(),
            rows,
            clips: shown.clips,
            frame: shown.frame,
            news,
        });
        Ok(Some(update))
    }
}

/// What is different or new, with its position.
fn changed<T: Clone + PartialEq>(before: &[T], after: &[T]) -> Vec<(usize, T)> {
    let is_new = |(index, item): &(usize, &T)| before.get(*index) != Some(item);
    let all = after.iter().enumerate();
    all.filter(is_new)
        .map(|(index, item)| (index, item.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::activity::{note, Act};
    use crate::goals::board::Stage;
    use crate::goals::journal::{Event, Journal, Mode};
    use crate::goals::scheduler::Reason;
    use crate::goals::spec::GoalSpec;
    use serde_json::json;

    #[test]
    fn tells_only_what_changed() {
        let folder = std::env::temp_dir().join(format!("follow-{}", uuid::Uuid::new_v4()));
        let store = Store {
            dir: folder.clone(),
        };
        std::fs::create_dir_all(&store.dir).unwrap();
        let ticket = |id: &str| {
            json!({
                "id": id, "title": id, "instructions": "x", "mandate": {"write": [id]},
                "checks": [{"name": "ok", "run": "true"}],
            })
        };
        let spec = json!({"title": "t", "executor": "fake", "tickets": [ticket("a"), ticket("b")]});
        let (mut journal, _) = Journal::open(&store.journal()).unwrap();
        journal
            .append(Event::Created {
                goal: "g".into(),
                workspace: "/w".into(),
                spec: Box::new(GoalSpec::parse(&spec.to_string()).unwrap()),
                base: "base".into(),
                untracked: vec![],
                left_out: vec![],
                submodules: vec![],
                rules: vec![],
            })
            .unwrap();

        let memory: Arc<Mutex<Memory>> = Arc::default();
        let mut follower = Follower::open(store.clone(), Arc::clone(&memory)).unwrap();
        let first = follower.look(false).unwrap().unwrap();
        assert_eq!((first.rows.len(), first.clips.len()), (2, 2));
        assert_eq!(first.forecast.unwrap().plan.len(), 2);
        assert_eq!(first.waits.unwrap().counts.waiting, 0);
        assert_eq!(
            first.rows[0].1.dispatch.as_ref().unwrap().reason,
            Reason::Ready
        );
        assert_eq!((first.now, first.runs), (0, false));
        assert!(first.frame.is_some() && first.news.is_some());
        assert_eq!(follower.look(false).unwrap(), None);
        // A draft has no live worker to refresh this view. The decision
        // must survive idle reads and change on the very next journal entry.
        for (on, reason) in [(true, Reason::Held), (false, Reason::Ready)] {
            journal
                .append(Event::Held {
                    command: format!("hold-{on}"),
                    tickets: vec!["a".into()],
                    on,
                })
                .unwrap();
            let update = follower.look(false).unwrap().unwrap();
            assert_eq!(update.rows[0].0, 0);
            assert_eq!(update.rows[0].1.dispatch.as_ref().unwrap().reason, reason);
            assert_eq!(
                view::dispatch(follower.board(), 0, now_ms())
                    .unwrap()
                    .reason,
                reason
            );
            assert_eq!(follower.look(false).unwrap(), None);
        }
        assert!(
            follower.look(true).unwrap().is_some(),
            "somebody started it"
        );

        let mode = Mode::Running;
        let (reason, command) = (None, None);
        journal
            .append(Event::Mode {
                mode,
                reason,
                command,
            })
            .unwrap();
        let step = follower.board().next_step(1);
        journal
            .append(Event::TurnStarted {
                step,
                base: "base".into(),
                session: "s".into(),
                deadline: 0,
                reserved_usd: 1.0,
            })
            .unwrap();
        let next = follower.look(true).unwrap().unwrap();
        assert_eq!(next.rows.len(), 1);
        assert_eq!((next.rows[0].0, next.rows[0].1.stage), (1, Stage::Working));
        assert_eq!(next.rows[0].1.dispatch, None);
        assert!(next.runs && next.forecast.is_some());
        assert_eq!(next.news, None);

        note(&store.records("b", 1), 1, Act::Run, "cargo test");
        let next = follower.look(true).unwrap().unwrap();
        assert_eq!(next.rows[0].1.doing.as_ref().unwrap().text, "cargo test");
        assert_eq!(next.forecast, None, "no event, no new forecast");
        assert!(next.waits.is_none(), "activity alone cannot change a wait");
        assert_eq!((next.clips.len(), next.frame), (0, None));

        // Somebody loads the page again, and everything is where it was.
        let mut again = Follower::open(store.clone(), memory).unwrap();
        let shown = again.look(true).unwrap().unwrap();
        let lanes = |clips: &[(usize, Option<Clip>)]| -> Vec<usize> {
            clips
                .iter()
                .flat_map(|(_, clip)| clip)
                .map(|clip| clip.lane)
                .collect()
        };
        let before = &follower.told.as_ref().unwrap().clips;
        let before: Vec<(usize, Option<Clip>)> = before.iter().cloned().enumerate().collect();
        assert_eq!(lanes(&shown.clips), lanes(&before));
        // Adding and removing a wait must be observable without reopening
        // the goal. In particular, an empty list clears the old one.
        for (n, depends_on) in [(1, vec!["b".to_owned()]), (0, Vec::new())] {
            let mut ticket = follower.board().ticket_spec(0).clone();
            ticket.depends_on = depends_on;
            journal
                .append(Event::Edited {
                    command: format!("change-{n}"),
                    edit: Box::new(crate::goals::spec::Edit {
                        change: vec![ticket],
                        ..Default::default()
                    }),
                })
                .unwrap();
            let changed = follower.look(true).unwrap().unwrap();
            let waits = changed.waits.unwrap();
            assert_eq!(waits.counts.waiting, n);
            assert_eq!(waits.sources.len(), n);
        }
        drop((follower, again, journal));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
