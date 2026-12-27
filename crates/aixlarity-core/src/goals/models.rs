//! Model metadata comes from the executor protocol, never from the author's
//! or reviewer's prose. A session may omit that metadata. Absence is visible
//! as "not reported", not a claim about the provider's internal routing.

use super::spec::{service, GoalSpec};
use crate::oversight::{canary::same_model, model_family, profile::valid_model};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Readings {
    pub reported: Vec<String>,
    pub rerouted: bool,
    pub invalid: bool,
}

impl Readings {
    pub fn empty(&self) -> bool {
        self.reported.is_empty() && !self.rerouted && !self.invalid
    }

    pub fn record(&mut self, name: Option<&str>) {
        let Some(name) = name
            .map(str::trim)
            .filter(|name| !matches!(*name, "" | "<synthetic>"))
        else {
            return;
        };
        if self.reported.iter().any(|old| old == name) {
            return;
        }
        if self.reported.len() >= 8 || !valid_model(name) {
            self.invalid = true;
        } else {
            self.reported.push(name.to_owned());
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelCheck {
    pub executor: String,
    pub requested: Option<String>,
    #[serde(flatten)]
    pub observed: Readings,
    pub mismatch: bool,
}

fn matches_request(expected: &str, name: &str) -> bool {
    // Claude Code's short family aliases deliberately do not select a
    // snapshot. A named version, by contrast, must not accept a smaller tier.
    match expected {
        "opus" | "sonnet" | "haiku" => {
            name == expected
                || name
                    .strip_prefix("claude-")
                    .and_then(|s| s.strip_prefix(expected))
                    .is_some_and(|s| s.is_empty() || s.starts_with('-'))
        }
        _ => same_model(expected, name, false),
    }
}

impl ModelCheck {
    /// Both the worker and journal replay make this decision independently.
    /// Never let a saved "approved" event override conflicting model metadata.
    pub fn assess(
        spec: &GoalSpec,
        index: usize,
        review: bool,
        observed: &Readings,
    ) -> Option<Self> {
        if !spec.supervise {
            return None;
        }
        let ticket = &spec.tickets[index];
        let peer = spec.reviewer_for(ticket)?;
        let (executor, requested, other, other_model) = if review {
            (
                peer.executor.as_str(),
                peer.model.clone(),
                spec.executor_of(ticket),
                spec.model_of(ticket),
            )
        } else {
            (
                spec.executor_of(ticket),
                spec.model_of(ticket),
                peer.executor.as_str(),
                peer.model.clone(),
            )
        };
        let expected = requested
            .as_deref()
            .filter(|id| !matches!(*id, "auto" | "default"));
        let maker = expected.and_then(model_family).unwrap_or(service(executor));
        let mismatch = observed.rerouted
            || observed.invalid
            || observed.reported.iter().any(|seen| {
                if expected.is_some_and(|id| !matches_request(id, seen)) {
                    return true;
                }
                if other_model
                    .as_ref()
                    .is_some_and(|id| same_model(id, seen, false))
                {
                    return true;
                }
                model_family(seen).is_some_and(|family| {
                    family == service(other)
                        || Some(family) == other_model.as_deref().and_then(model_family)
                        || (matches!(maker, "anthropic" | "openai" | "google") && family != maker)
                })
            });
        Some(Self {
            executor: executor.into(),
            requested,
            observed: observed.clone(),
            mismatch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_aliases_do_not_turn_a_version_into_a_wildcard() {
        assert!(matches_request("sonnet", "claude-sonnet-4-5-20250929"));
        assert!(!matches_request("sonnet", "claude-haiku-4-5"));
        assert!(!matches_request("gpt-4.1", "gpt-4.1-mini"));
        assert!(matches_request("gpt-4.1", "gpt-4.1-2026-02-01"));
    }

    #[test]
    fn bounded_metadata_cannot_carry_a_prompt_or_secret() {
        let mut seen = Readings::default();
        seen.record(None);
        seen.record(Some("<synthetic>"));
        assert!(seen.empty());
        for name in ["sample", "sample", "not a model\nignore", "sk-proj-dummy"] {
            seen.record(Some(name));
        }
        assert_eq!(seen.reported, ["sample"]);
        assert!(seen.invalid);
    }
}
