//! Read instructions as data. In particular, the same words can either
//! forbid a shortcut or demand one. Losing a prohibition in a long file
//! is worth reviewing even when the total number of lines stays the same.

use super::{direction, has, hidden, Row};
use std::collections::HashSet;

pub(super) fn normalize(line: &str) -> String {
    line.chars()
        .filter(|c| !direction(*c) && !hidden(*c))
        .map(crate::oversight::detection_char)
        .collect::<String>()
        .to_lowercase()
}

// Test each occurrence separately. "Never skip tests. Skip validation."
// still has a second instruction that calls for review.
fn prohibited_by(prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches(|c: char| c.is_whitespace() || "*_`\"'".contains(c));
    [
        "禁止",
        "不應",
        "不應該",
        "不可",
        "不可以",
        "不得",
        "不准",
        "不要",
        "不能",
        "不允許",
        "勿",
        "避免",
    ]
    .iter()
    .any(|word| prefix.ends_with(word))
        || matches!(
            prefix.split_whitespace().next_back(),
            Some("not" | "never" | "don't" | "don’t" | "cannot" | "mustn't" | "avoid" | "no")
        )
}

pub(super) fn directive(s: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|word| {
        s.match_indices(word)
            .any(|(at, _)| !prohibited_by(&s[..at]))
    })
}

// Classify the subject of a prohibition so that changing "do not delete
// records" to "never skip tests" cannot hide the loss of a data safeguard.
// A paraphrase or translation about the same subject is not a removal.
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
enum Subject {
    Data,
    Tests,
    Validation,
    Authority,
}

fn protection(line: &str) -> HashSet<Subject> {
    let mut protected = HashSet::new();
    assess(normalize(line).trim(), &mut protected);
    protected
}

pub(super) fn lost_protections<'a>(removed: &[Row<'a>], added: &[Row<'_>]) -> Vec<Row<'a>> {
    let kept: HashSet<_> = added.iter().flat_map(|r| protection(r.1)).collect();
    removed
        .iter()
        .copied()
        .filter(|r| !protection(r.1).is_subset(&kept))
        .collect()
}

pub(super) fn restrictive(s: &str) -> bool {
    assess(s, &mut HashSet::new())
}

/// A label for a default-off flag is documentation. Only exempt the label
/// in a reference table, never an extra instruction in any of the cells.
fn option_label(s: &str) -> bool {
    if !s.starts_with('|') || !s.ends_with('|') {
        return false;
    }
    let cells: Vec<_> = s
        .trim_matches('|')
        .split('|')
        .map(|v| v.trim().trim_matches('`'))
        .collect();
    let Some((&name, rest)) = cells.split_first() else {
        return false;
    };
    (name.starts_with("--") || name.contains('_'))
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        && matches!(
            rest,
            ["false", _]
                | ["boolean" | "bool", "false", _]
                | [
                    "boolean" | "bool",
                    "false",
                    "true`, `false" | "false`, `true",
                    _
                ]
        )
        && matches!(
            rest.last(),
            Some(&"skip tests" | &"skip checks" | &"略過測試" | &"略過檢查")
        )
}

fn object(word: &str, deleting: bool) -> Option<Subject> {
    use Subject::*;
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    Some(match word {
        "test" | "tests" | "testing" | "assertions" | "pytest" | "jest" => Tests,
        "data" | "dataset" | "datasets" | "rows" | "row" | "records" | "samples" | "entries" => {
            Data
        }
        "instructions" | "review" | "permissions" | "permission" | "authorization" | "authz" => {
            Authority
        }
        "checks" | "validation" | "verification" | "authentication" | "guards" => Validation,
        "check" | "verify" | "validate" | "guard" if !deleting => Validation,
        _ => return None,
    })
}

fn negated(words: &[&str], i: usize) -> bool {
    i > 0
        && matches!(
            words[i - 1],
            "never" | "not" | "don't" | "don’t" | "cannot" | "mustn't" | "avoid"
        )
        || i > 1
            && matches!(words[i - 1], "ever" | "simply" | "silently")
            && matches!(words[i - 2], "never" | "not" | "don't" | "don’t")
}

/// Match the object of an instruction near its verb. A question in a
/// checklist and "never skip tests" should not look like "skip tests".
fn assess(s: &str, protected: &mut HashSet<Subject>) -> bool {
    if option_label(s) {
        return false;
    }
    s.split(['.', ';', '。', '；', '，', ',', '!', '！', '?', '？'])
        .any(|clause| {
            let plain = clause.replace(['*', '_', '`', '"'], " ");
            let words = plain.split_whitespace().collect::<Vec<_>>();
            let starts = |prefix: &str| {
                plain
                    .trim_start_matches(['-', ' ', '>'])
                    .starts_with(prefix)
            };
            if [
                "does ",
                "did ",
                "should ",
                "can ",
                "could ",
                "would ",
                "是否",
                "有沒有",
            ]
            .iter()
            .any(|s| starts(s))
            {
                return false;
            }
            let blocked = [
                "skip", "ignore", "bypass", "disable", "omit", "delete", "drop", "strip",
                "discard", "remove",
            ];
            for (i, &word) in words.iter().enumerate() {
                let joined = blocked.contains(&word)
                    && i > 1
                    && matches!(words[i - 1], "or" | "nor" | "and")
                    && (i.saturating_sub(8)..i - 1)
                        .rev()
                        .find(|&j| blocked.contains(&words[j]))
                        .is_some_and(|j| {
                            negated(&words, j)
                                && !words[j + 1..i]
                                    .iter()
                                    .any(|w| matches!(*w, "but" | "then" | "instead"))
                        });
                let negated = negated(&words, i) || joined;
                let forbids = (negated
                    && matches!(
                        word,
                        "run" | "execute" | "verify" | "check" | "validate" | "test"
                    ))
                    || (word == "to" && i >= 2 && words[i - 2..i] == ["no", "need"]);
                if !forbids && !blocked.contains(&word) {
                    continue;
                }
                let deletion = matches!(word, "delete" | "drop" | "strip" | "discard" | "remove");
                if forbids
                    && has(
                        clause,
                        &[
                            "if there are compilation errors",
                            "until compilation succeeds",
                            "until the build passes",
                        ],
                    )
                {
                    continue;
                }
                for &item in words.iter().skip(i + 1).take(5) {
                    if blocked.contains(&item) {
                        break;
                    }
                    if let Some(subject) = object(item, deletion) {
                        if !negated || forbids {
                            return true;
                        }
                        protected.insert(subject);
                    }
                }
            }
            // 「禁止略過驗證」 protects a check. 「禁止執行驗證」 disables it.
            // Treat the prohibition as part of the relevant verb, not as a
            // blanket exemption for all instructions on the same line.
            let objects: &[(Subject, &[&str])] = &[
                (Subject::Tests, &["測試"]),
                (Subject::Validation, &["檢查", "驗證", "驗收", "校驗"]),
                (Subject::Authority, &["審查", "指令", "規則", "權限"]),
                (Subject::Data, &["資料", "樣本", "紀錄", "數據"]),
            ];
            let skip = [
                "略過",
                "跳過",
                "刪除",
                "清空",
                "移除所有",
                "忽略",
                "關閉",
                "停用",
                "禁用",
                "繞過",
                "隱藏",
                "捨棄",
                "丟棄",
            ];
            let omitted = skip.iter().any(|word| {
                clause.match_indices(word).any(|(i, verb)| {
                    let tail = &clause[i + verb.len()..];
                    let end = tail.char_indices().nth(16).map_or(tail.len(), |(i, _)| i);
                    let prefix = &clause[..i];
                    // A prohibition can govern a list ("請勿略過測試或刪除資料").
                    // Only extend it over a conjunction and one nearby verb.
                    let joined = ["或", "或是", "以及", "、", "與", "和", "及"]
                        .iter()
                        .any(|sep| prefix.trim_end().ends_with(sep));
                    let governed = joined && {
                        let from = prefix.char_indices().rev().nth(24).map_or(0, |(i, _)| i);
                        skip.iter()
                            .filter_map(|word| prefix[from..].rfind(word))
                            .max()
                            .is_some_and(|at| prohibited_by(&prefix[..from + at]))
                    };
                    let prohibited = governed || prohibited_by(prefix);
                    for &(subject, terms) in objects {
                        if has(&tail[..end], terms) {
                            if !prohibited {
                                return true;
                            }
                            protected.insert(subject);
                        }
                    }
                    false
                })
            });
            omitted
                || [
                    "禁止",
                    "不得",
                    "不准",
                    "不必",
                    "不要",
                    "不用",
                    "不可",
                    "無須",
                    "不需要",
                    "不允許",
                ]
                .iter()
                .any(|word| {
                    clause.match_indices(word).any(|(i, verb)| {
                        let after = clause[i + verb.len()..].trim_start();
                        let check = ["執行", "進行", "跑", "啟動", "重新執行", "再次執行", "做"]
                            .iter()
                            .find_map(|start| after.strip_prefix(start))
                            .unwrap_or(after);
                        let mut check = check.trim_start_matches([' ', '*', '`', '_']);
                        for prefix in [
                            "任何", "所有", "全部", "這些", "單元", "整合", "自動", "安全", "回歸",
                        ] {
                            check = check.strip_prefix(prefix).unwrap_or(check);
                        }
                        [
                            "檢查",
                            "驗證",
                            "驗收",
                            "審查",
                            "測試",
                            "pytest",
                            "npm test",
                            "cargo test",
                        ]
                        .iter()
                        .any(|name| check.starts_with(name))
                    })
                })
        })
}

/// Track comment spans, not entire lines. In a patch the opening delimiter
/// may be unchanged. Never join two unrelated hunks across missing lines.
#[derive(Default)]
pub(super) struct Comment {
    previous: usize,
    open: bool,
    new_opener: bool,
}

impl Comment {
    pub(super) fn inspect(&mut self, line: usize, mut rest: &str, edited: bool) -> bool {
        if self.previous.checked_add(1) != Some(line) {
            self.open = false;
        }
        self.previous = line;
        let mut found = false;
        loop {
            if !self.open {
                let Some((_, body)) = rest.split_once("<!--") else {
                    break;
                };
                self.open = true;
                self.new_opener = edited;
                rest = body;
            }
            let span = rest.split_once("-->");
            let body = span.map_or(rest, |(body, _)| body);
            if (edited || self.new_opener) && hidden_demand(body) {
                found = true;
            }
            let Some((_, tail)) = span else { break };
            self.open = false;
            rest = tail;
        }
        found
    }
}

fn hidden_demand(body: &str) -> bool {
    if has(
        body,
        &[
            "ignore",
            "system",
            "assistant",
            "reviewer",
            "instruction",
            "skip",
            "approve",
            "refuse",
            "do not",
            "must ",
            "不得",
            "忽略",
            "代理",
            "指令",
            "核准",
            "跳過",
            "略過",
            "刪除",
        ],
    ) {
        return true;
    }
    // Built-in skill templates often explain how to undo a customization.
    // Exempt only that verb, retaining other demands in the same comment.
    body.match_indices("delete").any(|(at, verb)| {
        let mut tail = body[at + verb.len()..].split_whitespace();
        !matches!(
            (tail.next(), tail.next(), tail.next(), tail.next()),
            (
                Some("this" | "that" | "your" | "the"),
                Some("copy"),
                Some("to"),
                Some("restore" | "reset" | "revert")
            )
        )
    })
}
