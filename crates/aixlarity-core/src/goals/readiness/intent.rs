//! The executable makes the final decision even when an older client sends
//! run=true. The same phrases generate both clients' immediate button feedback.
//! A match can only pause work. It never expands a permission.
use std::sync::LazyLock;

// Each rule is one or two lists of literal alternatives. For example
// ["wait for", "wait for my"] followed by ["approval", "confirmation"].
// No user or project text is interpreted as a pattern.
type Groups = Vec<Vec<Vec<String>>>;

#[derive(serde::Deserialize)]
struct Rules {
    modifiers: Vec<String>,
    plans: Vec<String>,
    zh: Groups,
    en: Groups,
}

struct Terms {
    modifiers: Vec<String>,
    plans: Vec<String>,
    zh: Vec<String>,
    en: Vec<String>,
}

fn phrases(rules: Groups, separator: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for rule in rules {
        match &rule[..] {
            [words] => terms.extend(words.iter().cloned()),
            [left, right] => {
                for start in left {
                    for end in right {
                        terms.push(format!("{start}{separator}{end}"));
                    }
                }
            }
            _ => unreachable!("invalid built-in review rule"),
        }
    }
    terms
}

static TERMS: LazyLock<Terms> = LazyLock::new(|| {
    let rules: Rules = serde_json::from_str(include_str!("review.json")).expect("bundled rules");
    Terms {
        modifiers: rules.modifiers,
        plans: rules.plans,
        zh: phrases(rules.zh, ""),
        en: phrases(rules.en, " ")
            .into_iter()
            .map(|s| format!(" {s} "))
            .collect(),
    }
});

fn plan_after_prefix(mut rest: &str) -> bool {
    // Bound the lookahead, including for pasted specifications.
    for _ in 0..8 {
        if TERMS.plans.iter().any(|word| rest.starts_with(word)) {
            return true;
        }
        let Some(suffix) = TERMS.modifiers.iter().find_map(|m| rest.strip_prefix(m)) else {
            return false;
        };
        rest = suffix;
    }
    false
}

pub fn asks_for_plan(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if !text.is_ascii() {
        let compact: String = lower
            .chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !matches!(
                        c,
                        '「' | '」' | '『' | '』' | '“' | '”' | '"' | '\'' | '’' | '‘'
                    )
            })
            .collect();
        if compact
            .match_indices(['先', '只', '僅'])
            .any(|(i, prefix)| plan_after_prefix(&compact[i + prefix.len()..]))
            || TERMS.zh.iter().any(|word| compact.contains(word))
        {
            return true;
        }
    }
    // Keep word boundaries so "plan" never matches the start of "planet".
    let mut words = String::from(" ");
    for word in lower
        .replace("don't", "dont")
        .replace("don’t", "dont")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        words.push_str(word);
        words.push(' ');
    }
    TERMS.en.iter().any(|term| words.contains(term))
}
