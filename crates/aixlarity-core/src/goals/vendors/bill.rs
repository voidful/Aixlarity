//! What a session with Codex costs.
//!
//! Codex says after every request how many tokens it has used, but not what they cost.
//! Without a price the limit that the user sets for a goal means nothing: only the time
//! would stop an agent. So the prices stand here, and an unknown model has none, because
//! a wrong number is worse than an estimate that says it is one.

use serde_json::Value;

/// US dollars for a million tokens: read, read from the cache, written to it, answered.
/// From https://developers.openai.com/api/docs/pricing on 2026-12-25, tier "Standard".
/// With a ChatGPT plan nobody pays these, but they show what is used, as with Claude.
const PRICES: &[(&str, [f64; 4])] = &[
    ("gpt-6.3-astra", [8.0, 0.4, 10.0, 40.0]),
    ("gpt-6.2-astra", [8.0, 0.4, 10.0, 40.0]),
    ("gpt-6-astra", [10.0, 1.0, 12.5, 50.0]),
    ("gpt-6.2-sol", [2.0, 0.1, 2.5, 10.0]),
    ("gpt-6.1-sol", [2.0, 0.1, 2.5, 10.0]),
    ("gpt-6-sol", [2.0, 0.2, 2.5, 10.0]),
    ("gpt-6.1-terra", [1.0, 0.05, 1.25, 5.0]),
    ("gpt-6-luna", [0.1, 0.01, 0.125, 0.5]),
];
/// A request that reads more costs twice as much, and its answer half as much again.
const LONG: u64 = 272_000;

/// Read, of that from the cache, of that written to it, and answered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tokens([u64; 4]);

impl Tokens {
    fn new(usage: &Value) -> Self {
        let names = [
            "inputTokens",
            "cachedInputTokens",
            "cacheWriteInputTokens",
            "outputTokens",
        ];
        Self(names.map(|name| usage[name].as_u64().unwrap_or(0)))
    }

    fn since(self, earlier: Self) -> Self {
        let mut rest = self.0;
        for (now, before) in rest.iter_mut().zip(earlier.0) {
            *now = now.saturating_sub(before);
        }
        Self(rest)
    }

    fn usd(self, prices: [f64; 4]) -> f64 {
        let [read, cached, written, answered] = self.0;
        let counts = [
            read.saturating_sub(cached + written),
            cached,
            written,
            answered,
        ];
        let sum = |(count, price): (u64, f64)| count as f64 * price / 1e6;
        counts.into_iter().zip(prices).map(sum).sum()
    }
}

pub(super) struct Bill {
    prices: Option<[f64; 4]>,
    begins: bool,
    /// Of the whole session, once Codex has said anything.
    seen: Option<Tokens>,
    session: f64,
    turn: f64,
}

impl Bill {
    /// `begins`: nothing has been said in this session yet, so it cost nothing.
    pub fn new(model: &str, begins: bool) -> Self {
        let known = PRICES.iter().find(|(name, _)| *name == model);
        Self {
            prices: known.map(|(_, prices)| *prices),
            begins,
            seen: None,
            session: 0.0,
            turn: 0.0,
        }
    }

    /// `usage` has the last request and the sum of the session. `now`: it is about the
    /// work of this turn, and not about what was before.
    pub fn add(&mut self, usage: &Value, now: bool) {
        let Some(prices) = self.prices else {
            return;
        };
        let (last, total) = (Tokens::new(&usage["last"]), Tokens::new(&usage["total"]));
        let before = self.seen.replace(total);
        if before.is_none() {
            let earlier = if now { total.since(last) } else { total };
            self.session = earlier.usd(prices);
        }
        // The same sum again: nothing new was asked.
        if !now || before == Some(total) {
            return;
        }
        let [read, cached, written, answer] = prices;
        let usd = last.usd(match last.0[0] > LONG {
            true => [2.0 * read, 2.0 * cached, 2.0 * written, 1.5 * answer],
            false => prices,
        });
        self.session += usd;
        self.turn += usd;
    }

    /// `None` if nobody knows.
    pub fn session_usd(&self) -> Option<f64> {
        let known = self.prices.is_some() && (self.begins || self.seen.is_some());
        known.then_some(self.session)
    }

    pub fn is_over(&self, cap_usd: f64) -> bool {
        self.turn > 0.0 && self.turn >= cap_usd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn usage(last: [u64; 4], total: [u64; 4]) -> Value {
        let part = |[read, cached, written, answered]: [u64; 4]| {
            json!({"inputTokens": read, "cachedInputTokens": cached,
                "cacheWriteInputTokens": written, "outputTokens": answered})
        };
        json!({"last": part(last), "total": part(total)})
    }

    #[test]
    fn every_kind_of_token_has_its_price() {
        let million = 1_000_000;
        // A quarter of a million each, so that no request is a long one.
        let part = [million / 4, 0, 0, 0];
        assert_eq!(Bill::new("gpt-6-luna", true).session_usd(), Some(0.0));
        let mut bill = Bill::new("gpt-6-luna", false);
        assert_eq!(bill.session_usd(), None);
        bill.add(&usage(part, part), true);
        assert!((bill.session_usd().unwrap() - 0.025).abs() < 1e-9);
        // Of 200,000 tokens, 100,000 were in the cache and 50,000 are now.
        let second = [200_000, 100_000, 50_000, 10_000];
        let total = [450_000, 100_000, 50_000, 10_000];
        bill.add(&usage(second, total), true);
        let expected = 0.025 + 0.005 + 0.001 + 0.00625 + 0.005;
        assert!((bill.session_usd().unwrap() - expected).abs() < 1e-9);
        // It says the same again, for example when a turn ends.
        bill.add(&usage(second, total), true);
        assert!((bill.session_usd().unwrap() - expected).abs() < 1e-9);
        assert!(bill.is_over(0.04) && !bill.is_over(0.05));

        let mut long = Bill::new("gpt-6-luna", true);
        long.add(&usage([million, 0, 0, 0], [million, 0, 0, 0]), true);
        assert!((long.session_usd().unwrap() - 0.2).abs() < 1e-9);
    }

    #[test]
    fn a_turn_does_not_pay_for_earlier_ones() {
        let earlier = [100_000, 0, 0, 0];
        for said_before in [false, true] {
            let mut bill = Bill::new("gpt-6-luna", false);
            if said_before {
                bill.add(&usage(earlier, earlier), false);
                assert!(!bill.is_over(0.0));
            }
            bill.add(&usage([50_000, 0, 0, 0], [150_000, 0, 0, 0]), true);
            assert!((bill.session_usd().unwrap() - 0.015).abs() < 1e-9);
            assert!(bill.is_over(0.005) && !bill.is_over(0.006));
        }
        let mut unknown = Bill::new("a-model-of-tomorrow", true);
        unknown.add(&usage(earlier, earlier), true);
        assert_eq!(unknown.session_usd(), None);
        assert!(!unknown.is_over(0.0));
    }
}
