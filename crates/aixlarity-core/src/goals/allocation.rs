//! Per-program budgets belong to a goal. A provider's usage window is a
//! separate, advisory signal. A percentage is never converted into dollars.
mod preview;
pub use preview::{compare, Batch, Change, Effect, Preview};

use super::board::{Board, Phase, Planning, Stage};
use super::launch::most_workers;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub percent_left: f64,
    pub until: u64,
}

impl Window {
    /// Only retain a percentage and expiry. No account IDs or raw protocol data.
    pub fn from_usage(used_percent: f64, reset_seconds: Option<u64>, now: u64) -> Option<Self> {
        if !(0.0..=100.0).contains(&used_percent) {
            return None;
        }
        let until = reset_seconds
            .map(|t| t.saturating_mul(1000))
            .unwrap_or(now.saturating_add(300_000));
        (until > now).then_some(Self {
            percent_left: 100.0 - used_percent,
            until,
        })
    }

    pub fn codex(limits: &serde_json::Value, now: u64) -> Option<Self> {
        ["primary", "secondary"]
            .iter()
            .filter_map(|key| {
                let w = &limits[*key];
                Self::from_usage(w["usedPercent"].as_f64()?, w["resetsAt"].as_u64(), now)
            })
            .min_by(|a, b| {
                a.percent_left
                    .total_cmp(&b.percent_left)
                    .then(b.until.cmp(&a.until))
            })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Allocation {
    pub executor: String,
    pub usd: f64,
    pub workers: usize,
    pub capacity: usize,
    pub active: usize,
    /// Computed with the same scheduler as a real start when previewing a draft.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<usize>,
    pub spent_usd: f64,
    pub reserved_usd: f64,
    pub remaining_usd: f64,
    pub window: Option<Window>,
    pub resting_until: Option<u64>,
}

impl Allocation {
    // Highest averages: taking one more seat reduces this provider's priority.
    // The reservation for an existing seat is already deducted from its balance.
    pub fn weight(&self, assigned: usize) -> f64 {
        let ratio = self.window.map_or(1.0, |w| w.percent_left / 100.0);
        self.remaining_usd * ratio / (assigned + 1) as f64
    }
}

/// A review can occupy a different provider's seat than the author.
pub(crate) fn count_starts(
    board: &Board,
    quotas: &mut [Allocation],
    starts: &[super::scheduler::Start],
) {
    for q in quotas.iter_mut() {
        q.next = Some(0);
    }
    for start in starts {
        let index = start.route.or_else(|| {
            quotas
                .iter()
                .position(|q| q.executor == board.next_executor(start.ticket))
        });
        if let Some(q) = index.and_then(|i| quotas.get_mut(i)) {
            *q.next.get_or_insert(0) += 1;
        }
    }
}

impl Board {
    pub fn flexible(&self, index: usize) -> bool {
        let ticket = &self.tickets[index];
        let spec = self.ticket_spec(index);
        self.automatic.contains(&spec.id)
            && spec.model.is_none()
            && ticket.attempt == 0
            && matches!(ticket.phase, Phase::Queued(_))
    }

    pub fn planning_busy(&self) -> bool {
        matches!(
            self.request.as_ref().map(|r| &r.state),
            Some(Planning::Busy { .. })
        )
    }

    pub fn planning_workers(&self) -> usize {
        let name = &self.spec.executor;
        let Some(q) = self.spec.limits.quotas.get(name) else {
            return self.workers;
        };
        let mut available = self.workers;
        let mut local = q.workers.min(most_workers(name));
        for (i, ticket) in self.tickets.iter().enumerate() {
            if ticket.phase.stage() == Stage::Working {
                available = available.saturating_sub(1);
                if self.next_executor(i) == name {
                    local = local.saturating_sub(1);
                }
            }
        }
        local.min(available)
    }

    pub fn allocations(&self, now: u64) -> Vec<Allocation> {
        if self.spec.limits.quotas.is_empty() {
            return Vec::new();
        }
        self.spec
            .executors()
            .into_iter()
            .filter_map(|name| {
                let q = self.spec.limits.quotas.get(name)?;
                let spent = self.charges.get(name).copied().unwrap_or_default();
                let mut active = 0;
                let mut reserved = 0.0;
                for (index, ticket) in self.tickets.iter().enumerate() {
                    if ticket.phase.stage() == Stage::Working && self.next_executor(index) == name {
                        active += 1;
                        reserved += ticket.reserved_usd;
                    }
                }
                if name == self.spec.executor {
                    if let Some(Planning::Busy { reserved_usd, .. }) =
                        self.request.as_ref().map(|r| &r.state)
                    {
                        reserved += reserved_usd;
                        active += 1;
                    }
                }
                Some(Allocation {
                    executor: name.to_owned(),
                    usd: q.usd,
                    workers: q.workers,
                    capacity: q.workers.min(most_workers(name)),
                    active,
                    next: None,
                    spent_usd: spent,
                    reserved_usd: reserved,
                    remaining_usd: (q.usd - spent - reserved).max(0.0),
                    window: self.windows.get(name).filter(|w| now < w.until).copied(),
                    resting_until: self
                        .resting
                        .get(name)
                        .map(|v| v.0)
                        .filter(|until| now < *until),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    mod forecasts;
    mod previews;
    use super::*;
    use crate::goals::board::tests::{board, claimed, end, put, start};
    use crate::goals::commands::Command;
    use crate::goals::journal::{Event, Mode};
    use crate::goals::scheduler::{plan, turns_to_start};
    use crate::goals::spec::{Edit, Quota};
    use serde_json::json;

    fn team() -> Board {
        let mut b = board(&[
            ("a", &[], "a"),
            ("b", &[], "b"),
            ("c", &[], "c"),
            ("d", &[], "d"),
        ]);
        b.spec.executor = "claude".into();
        b.spec.team = vec!["codex".into()];
        b.spec.limits.quotas = serde_json::from_value(json!({
            "claude": {"usd": 3, "workers": 3}, "codex": {"usd": 1, "workers": 2}
        }))
        .unwrap();
        b.spec.limits.budget_usd = Some(4.0);
        b.budget_usd = b.spec.limits.budget_usd;
        b.spec.validate().unwrap();
        b.automatic = b.spec.tickets.iter().map(|t| t.id.clone()).collect();
        put(
            &mut b,
            Event::Mode {
                mode: Mode::Running,
                reason: None,
                command: None,
            },
        )
        .unwrap();
        b
    }

    #[test]
    fn preview_keeps_capacity_elsewhere_when_one_provider_is_already_over_its_new_limit() {
        let mut board = team();
        board.workers = 4;
        board.spec.limits.exactly = true;
        start(&mut board, "a");
        start(&mut board, "b");
        let mut quotas = board.spec.limits.quotas.clone();
        quotas.get_mut("claude").unwrap().workers = 1;
        let preview = compare(board.clone(), quotas.clone(), 10_000).unwrap();
        board.spec.limits.quotas = quotas;
        let actual = turns_to_start(&board, 4, 10_000);
        assert_eq!(actual.len(), 2);
        assert_eq!(preview.after.starts, actual.len());
        assert_eq!(preview.after.providers[0].active, 2);
        assert_eq!(preview.after.providers[0].reserved_usd, 2.0);
        assert_eq!(preview.after.providers[1].next, Some(2));
    }

    #[test]
    fn goal_mode_shares_both_budgets_and_keeps_live_reservations() {
        let mut b = team();
        let batch = turns_to_start(&b, 12, 10_000);
        assert_eq!(batch.len(), 4);
        assert_eq!(batch.iter().filter(|s| s.route == Some(1)).count(), 1);
        assert!(batch.iter().all(|s| s.cap_usd <= 1.0));
        let step = start(&mut b, "a");
        let mut quotas = b.spec.limits.quotas.clone();
        quotas.get_mut("claude").unwrap().usd = 0.0;
        put(
            &mut b,
            Event::Quotas {
                command: "q".into(),
                quotas,
            },
        )
        .unwrap();
        assert_eq!(b.allocations(10_000)[0].reserved_usd, 1.0);
        let batch = turns_to_start(&b, 12, 10_000);
        assert_eq!(batch.len(), 2);
        assert!(batch.iter().all(|s| s.route == Some(1) && s.cap_usd == 0.5));
        end(&mut b, &step, claimed()).unwrap();
        let lead = &b.allocations(10_000)[0];
        assert_eq!(
            (lead.spent_usd, lead.reserved_usd, lead.remaining_usd),
            (0.25, 0.0, 0.0)
        );
    }

    #[test]
    fn goal_mode_handles_partial_unknown_expired_and_full_windows() {
        let mut b = team();
        let limits = json!({"primary":{"usedPercent":30, "resetsAt":20},
            "secondary":{"usedPercent":90,"resetsAt":12}});
        let window = Window::codex(&limits, 5_000).unwrap();
        assert_eq!(window.percent_left, 10.0);
        assert_eq!(Window::codex(&limits, 12_000).unwrap().percent_left, 70.0);
        assert!(Window::codex(&json!({}), 0).is_none());
        assert!(Window::from_usage(110.0, None, 0).is_none());
        put(
            &mut b,
            Event::Availability {
                executor: "claude".into(),
                window,
            },
        )
        .unwrap();
        assert_eq!(turns_to_start(&b, 1, 10_000)[0].route, Some(1));
        assert_eq!(turns_to_start(&b, 1, 12_000)[0].route, None);
        put(
            &mut b,
            Event::UsageLimit {
                executor: None,
                until: 15_000,
                reason: "rest".into(),
            },
        )
        .unwrap();
        assert!(turns_to_start(&b, 8, 13_000)
            .iter()
            .all(|s| s.route == Some(1)));
        assert_eq!(turns_to_start(&b, 8, 15_000).len(), 4);
    }

    #[test]
    fn goal_mode_cannot_recruit_another_provider_or_move_manual_tickets() {
        let mut b = team();
        let mut quotas = b.spec.limits.quotas.clone();
        quotas.insert(
            "antigravity".into(),
            Quota {
                usd: 4.0,
                workers: 1,
            },
        );
        assert!(Command::Quotas { quotas }.fit(&b).is_err());
        let mut quotas = b.spec.limits.quotas.clone();
        quotas.remove("codex");
        assert!(Command::Quotas { quotas }.fit(&b).is_err());
        for q in b.spec.limits.quotas.values_mut() {
            q.usd = 0.0;
        }
        let next = plan(&b, 8);
        assert!(next.starts.is_empty());
        assert_eq!(next.quota_blocked, 4);
        b.spec.limits.quotas.get_mut("codex").unwrap().usd = 4.0;
        let mut ticket = b.ticket_spec(0).clone();
        ticket.title = "explicit".into();
        let edit = Edit {
            change: vec![ticket],
            ..Edit::default()
        };
        put(
            &mut b,
            Event::Edited {
                command: "c".into(),
                edit: Box::new(edit),
            },
        )
        .unwrap();
        assert!(!b.flexible(0));
        b.spec.tickets[1].model = Some("pinned".into());
        assert!(!b.flexible(1));
        assert_eq!(plan(&b, 8).starts[0].ticket, 2);
        put(
            &mut b,
            Event::Routed {
                ticket: "c".into(),
                executor: "codex".into(),
            },
        )
        .unwrap();
        assert_eq!(b.executor_of(2), "codex");
        start(&mut b, "c");
        assert!(!b.flexible(2));
        assert_eq!(plan(&b, 8).starts.len(), 1);
    }

    #[test]
    fn goal_mode_never_oversubscribes_across_200_plan_combinations() {
        for case in 0..200 {
            let mut b = team();
            let workers = case % 5 + 1;
            b.budget_usd = Some(((case / 5) % 8 + 1) as f64 / 2.0);
            for (i, q) in b.spec.limits.quotas.values_mut().enumerate() {
                q.workers = 1 + (case / 40 + i) % 3;
                q.usd = ((case + i * 5) % 11) as f64 / 2.0;
            }
            let batch = turns_to_start(&b, workers, 10_000);
            assert!(batch.len() <= workers);
            assert!(batch.iter().map(|s| s.cap_usd).sum::<f64>() <= b.budget_usd.unwrap() + 1e-8);
            for (i, a) in b.allocations(10_000).iter().enumerate() {
                let own: Vec<_> = batch.iter().filter(|s| s.route.unwrap_or(0) == i).collect();
                assert!(own.len() <= a.capacity);
                assert!(own.iter().map(|s| s.cap_usd).sum::<f64>() <= a.usd + 1e-8);
            }
        }
    }
}
