//! Provider choice for a batch. Planning work and drawing an estimated
//! timeline must agree on the last available seat and the last dollar.
use super::{Purse, Reason};
use crate::goals::allocation::Allocation;

pub(crate) struct Shares {
    purses: Vec<Purse>,
    assigned: Vec<usize>,
}

pub(crate) struct Unavailable<'a> {
    pub reason: Reason,
    pub executor: Option<&'a str>,
    pub until: Option<u64>,
    pub quota_blocked: bool,
}

impl Shares {
    pub fn new(limits: &[Allocation], typical: Option<f64>) -> Self {
        Self {
            purses: limits
                .iter()
                .map(|q| Purse::new(q.remaining_usd, typical))
                .collect(),
            assigned: vec![0; limits.len()],
        }
    }

    // Only unstarted, unpinned work may move to the rest of the team.
    // A separate reviewer is not part of the author pool.
    pub fn choose<'a>(
        &self,
        limits: &'a [Allocation],
        executor: &str,
        team: Option<usize>,
        most: f64,
        may_begin: impl Fn(&str) -> bool,
    ) -> Result<usize, Unavailable<'a>> {
        let mut best = -1.0;
        let mut provider = None;
        let mut cooling = None;
        let mut full = None;
        let mut depleted = None;
        let mut quota_blocked = false;
        for (i, a) in limits.iter().enumerate() {
            if !team.map_or_else(|| a.executor == executor, |others| i <= others) {
                continue;
            }
            let available = may_begin(&a.executor);
            // A cooldown ending cannot restore a spent budget or create a
            // seat. Do not advise waiting for a timer that cannot help.
            if a.active + self.assigned[i] >= a.capacity {
                full.get_or_insert(a.executor.as_str());
                continue;
            }
            if !self.purses[i].has_room(most) {
                depleted.get_or_insert(a.executor.as_str());
                quota_blocked |= available;
                continue;
            }
            if !available {
                if let Some(until) = a.resting_until {
                    if cooling.is_none_or(|(first, _)| until < first) {
                        cooling = Some((until, a.executor.as_str()));
                    }
                }
                continue;
            }
            let score = a.weight(self.assigned[i]);
            if score > best || (score == best && a.executor == executor) {
                provider = Some(i);
                best = score;
            }
        }
        if let Some(i) = provider {
            return Ok(i);
        }
        let (reason, executor, until) = if let Some((until, name)) = cooling {
            (Reason::Cooldown, Some(name), Some(until))
        } else if full.is_some() {
            (Reason::ProviderCapacity, full, None)
        } else {
            (Reason::Quota, depleted, None)
        };
        Err(Unavailable {
            reason,
            executor,
            until,
            quota_blocked,
        })
    }

    pub fn add(&mut self, provider: usize, most: f64) {
        self.purses[provider].add(most);
        self.assigned[provider] += 1;
    }

    pub fn cap(&self, provider: Option<usize>, most: f64, goal: &Purse) -> f64 {
        let share = goal.share(most);
        provider.map_or(share, |i| share.min(self.purses[i].share(most)))
    }
}
