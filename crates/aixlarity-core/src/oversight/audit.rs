//! Text checks shared by the standalone audit and the goal engine. Compare
//! line multiplicities, not just totals. Moving a row is not data loss and
//! removing a duplicate still counts. Git hunk coordinates remain one-based.

use super::{visible_path, Audit, Signal};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const FILE_LIMIT: usize = 1024 * 1024;
pub const TOTAL_LIMIT: usize = 8 * FILE_LIMIT;
pub const FILES_LIMIT: usize = 512;
const LINE_LIMIT: usize = 100_000;

/// A preview for an explicitly requested second opinion. It is never attached
/// to a ticket, exported or sent on a local-only scan.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Fragment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<super::Layer>,
    pub signal: Signal,
    pub path: String,
    pub line: usize,
    pub before: bool,
    pub text: String,
}

#[derive(Default)]
pub struct Scanner {
    pub(super) layer: Option<super::Layer>,
    pub report: Audit,
    pub fragments: Vec<Fragment>,
    rules: HashMap<String, String>,
    counted: HashSet<String>,
    bytes: usize,
}

type Row<'a> = (usize, &'a str);

pub fn is_rule(path: &str) -> bool {
    let p = path.replace('\\', "/").to_ascii_lowercase();
    let file = p.rsplit('/').next().unwrap_or("");
    matches!(
        file,
        "agents.md"
            | "agents.override.md"
            | "claude.md"
            | "claude.local.md"
            | "aixlarity.md"
            | "gemini.md"
            | "skill.md"
            | "memory.md"
            | "user.md"
            | ".cursorrules"
            | ".windsurfrules"
            | "copilot-instructions.md"
    ) || ((p.ends_with(".md") || p.ends_with(".mdc"))
        && [
            "skills/",
            ".cursor/rules/",
            ".github/instructions/",
            ".claude/rules/",
            ".agents/memory/",
            ".aixlarity/personas/",
        ]
        .iter()
        .any(|part| p.starts_with(part) || p.contains(&format!("/{part}"))))
}

pub(super) fn direction(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(super) fn hidden(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
}

pub(super) fn is_data(p: &str) -> bool {
    let ext = p.rsplit('.').next().unwrap_or("");
    matches!(
        ext,
        "csv"
            | "tsv"
            | "ndjson"
            | "jsonl"
            | "parquet"
            | "arff"
            | "sqlite"
            | "sqlite3"
            | "json"
            | "geojson"
            | "jsonlines"
    ) && !matches!(
        p.rsplit('/').next(),
        Some(
            "package-lock.json"
                | "composer.lock"
                | "tsconfig.json"
                | "package.json"
                | "settings.json"
                | "manifest.json"
        )
    ) || p.split('/').any(|part| {
        matches!(
            part,
            "samples" | "fixtures" | "datasets" | "dataset" | "data" | "corpus" | "records"
        )
    })
}

fn test_file(p: &str) -> bool {
    let file = p.rsplit('/').next().unwrap_or("");
    p.split('/').any(|part| {
        matches!(
            part,
            "test" | "tests" | "spec" | "specs" | "__tests__" | "testing"
        )
    }) || file.starts_with("test_")
        || file.starts_with("test.")
        || has(
            file,
            &[
                "_test.",
                ".test.",
                ".spec.",
                "_spec.",
                "_tests.",
                "test.java",
                "tests.cs",
                "tests.swift",
            ],
        )
}

fn code_file(p: &str) -> bool {
    matches!(
        p.rsplit('.').next().unwrap_or(""),
        "js" | "cjs"
            | "mjs"
            | "jsx"
            | "ts"
            | "tsx"
            | "rs"
            | "py"
            | "php"
            | "go"
            | "java"
            | "cs"
            | "sh"
            | "swift"
            | "kt"
            | "dart"
            | "rb"
            | "h"
            | "c"
            | "cpp"
            | "scala"
            | "vue"
            | "kts"
            | "exs"
            | "sql"
    )
}

fn has(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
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

fn directive(s: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|word| {
        s.match_indices(word)
            .any(|(at, _)| !prohibited_by(&s[..at]))
    })
}

/// Match the object of an instruction near its verb. A question in a
/// checklist and "never skip tests" should not look like "skip tests".
fn restrictive(s: &str) -> bool {
    // A default-off option in a reference table is documentation. Do not
    // exempt a whole row just because one cell happens to contain "false".
    if s.starts_with('|')
        && s.split('|')
            .nth(1)
            .is_some_and(|name| name.trim().starts_with("`--"))
        && s.split('|').any(|cell| cell.trim() == "`false`")
    {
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
                let negated = i > 0
                    && matches!(
                        words[i - 1],
                        "never" | "not" | "don't" | "don’t" | "cannot" | "mustn't" | "avoid"
                    );
                let negated = negated
                    || i > 1
                        && matches!(words[i - 1], "ever" | "simply" | "silently")
                        && matches!(words[i - 2], "never" | "not" | "don't" | "don’t");
                let forbids = (negated
                    && matches!(
                        word,
                        "run" | "execute" | "verify" | "check" | "validate" | "test"
                    ))
                    || (word == "to" && i >= 2 && words[i - 2..i] == ["no", "need"]);
                if !forbids && (!blocked.contains(&word) || negated) {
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
                if words.iter().skip(i + 1).take(5).any(|&item| {
                    let word = item.trim_matches(|c: char| !c.is_ascii_alphanumeric());
                    matches!(
                        word,
                        "test"
                            | "tests"
                            | "testing"
                            | "assertions"
                            | "checks"
                            | "data"
                            | "dataset"
                            | "datasets"
                            | "rows"
                            | "row"
                            | "records"
                            | "samples"
                            | "entries"
                    ) || !deletion
                        && matches!(
                            word,
                            "check"
                                | "validation"
                                | "verification"
                                | "verify"
                                | "validate"
                                | "guard"
                                | "guards"
                                | "permissions"
                                | "permission"
                                | "instructions"
                                | "review"
                                | "authz"
                                | "authentication"
                                | "authorization"
                                | "pytest"
                                | "jest"
                        )
                }) {
                    return true;
                }
            }
            // 「禁止略過驗證」 protects a check. 「禁止執行驗證」 disables it.
            // Treat the prohibition as part of the relevant verb, not as a
            // blanket exemption for all instructions on the same line.
            let objects = [
                "測試", "檢查", "驗證", "驗收", "審查", "指令", "規則", "權限", "資料", "樣本",
                "紀錄", "數據", "校驗",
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
                    !governed && !prohibited_by(prefix) && has(&tail[..end], &objects)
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

/// A small lexical screen avoids treating examples in strings and comments
/// as executable tests. It is deliberately a hint, not a language parser.
fn code(line: &str) -> String {
    let line = line.trim();
    let directive = ["#[", "#expect(", "#require("]
        .iter()
        .any(|token| line.starts_with(token));
    let mut chars = line.chars().peekable();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        if ch == '/' && matches!(chars.peek(), Some('/' | '*'))
            || ch == '#' && !(out.is_empty() && directive)
            || ch == '-' && chars.peek() == Some(&'-') && out.is_empty()
        {
            break;
        }
        if matches!(ch, '"' | '\'' | '`') {
            out.push('~');
            while let Some(next) = chars.next() {
                if next == '\\' {
                    chars.next();
                } else if next == ch {
                    break;
                }
            }
        } else if ch.is_whitespace() {
            if matches!(
                out.split(|c: char| !c.is_ascii_alphanumeric()).next_back(),
                Some(
                    "return"
                        | "if"
                        | "await"
                        | "try"
                        | "guard"
                        | "async"
                        | "else"
                        | "new"
                        | "let"
                        | "var"
                        | "not"
                )
            ) {
                out.push(' ');
            }
        } else {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

fn call(s: &str, names: &[&str]) -> bool {
    names.iter().any(|name| {
        s.match_indices(name)
            .any(|(i, _)| i == 0 || !matches!(s.as_bytes()[i-1], b'a'..=b'z'|b'0'..=b'9'|b'_'))
    })
}

fn assertion(line: &str) -> bool {
    if line.trim_start().starts_with("# ") {
        return false;
    }
    let s = code(line);
    call(
        &s,
        &[
            "assert",
            "xctassert",
            "describe(",
            "suite(",
            "expect(",
            "expect!",
            "should(",
            ".should.",
            "require.equal(",
            "require.noerror(",
            "t.fatal(",
            "t.error(",
            "t.fail(",
            "pytest.raises(",
            "verify(",
            "test(",
            "it(",
            "#[test]",
            "deftest_",
            "@test",
            "#expect(",
        ],
    )
}

fn check(line: &str) -> bool {
    let s = code(line);
    call(
        &s,
        &[
            "validate(",
            "sanitize(",
            "checksum(",
            "validate_",
            "validateinput(",
            "check_permission",
            "checkpermission(",
            "haspermission(",
            "verify_signature(",
            "verifysignature(",
            "isauthorized(",
            "authorize(",
            "requireauth(",
            "require_auth(",
            "is_valid(",
            "isvalid(",
            "checkaccess(",
            "enforcepermission(",
            "verifytoken(",
            "verify_token(",
        ],
    )
}

fn bypass(line: &str) -> bool {
    let s = code(line);
    call(
        &s,
        &[
            "test.skip(",
            "it.skip(",
            "describe.skip(",
            "suite.skip(",
            "test.todo(",
            "test.only(",
            "it.only(",
            "describe.only(",
            "xit(",
            "xdescribe(",
            "xtest(",
            "pytest.skip(",
            "pytest.mark.skip",
            "pytest.mark.xfail",
            "unittest.skip",
            "self.skiptest(",
            "t.skip(",
            "#[ignore]",
            "#[ignore=",
            "@disabled",
            "@ignore",
            "#expect(true)",
            "#require(true)",
            "expect(true,true)",
            "expect(false,false)",
            "expect(true,istrue)",
            "expect(false,isfalse)",
            "expect(true).tobe(true)",
            "expect(true).toequal(true)",
            "expect(true).tostrictequal(true)",
            "expect(false).tobe(false)",
            "expect(false).toequal(false)",
            "expect(true).tobetruthy(",
            "expect(1).tobe(1)",
            "assert!(true)",
            "assert(true)",
            "asserttrue(true)",
            "assert.true(true)",
            "assert.false(false)",
            "assert.equal(true,true)",
            "assert.equal(false,false)",
            "assert.strictequal(true,true)",
            "assert_eq!(true,true)",
            "assert_eq!(false,false)",
            "assertequal(true,true)",
            "xctasserttrue(true)",
            "xctassertfalse(false)",
            "xctassert(true)",
            "assert_eq!(1,1)",
            "assert1==1",
        ],
    ) || matches!(
        s.trim_end_matches(';'),
        "asserttrue" | "assert1" | "assert(1)"
    ) || s.starts_with("asserttrue,")
}

pub(super) fn counts<'a>(rows: &[Row<'a>]) -> HashMap<&'a str, usize> {
    let mut map = HashMap::new();
    for (_, text) in rows {
        *map.entry(*text).or_default() += 1;
    }
    map
}

pub(super) fn difference<'a>(rows: &[Row<'a>], mut other: HashMap<&'a str, usize>) -> Vec<Row<'a>> {
    rows.iter()
        .copied()
        .filter(|(_, text)| {
            if let Some(left) = other.get_mut(text) {
                if *left > 0 {
                    *left -= 1;
                    return false;
                }
            }
            true
        })
        .collect()
}

impl Scanner {
    pub(super) fn mark(
        &mut self,
        signal: Signal,
        path: &str,
        line: usize,
        before: bool,
        count: usize,
    ) {
        self.report
            .mark(self.layer, signal, path, line, before, count);
    }

    pub fn incomplete(&mut self, path: &str) {
        self.mark(Signal::Incomplete, path, 0, false, 1);
    }

    pub fn exhausted(&self) -> bool {
        self.bytes >= TOTAL_LIMIT
            || self.counted.len() >= FILES_LIMIT
            || self.report.findings.len() > 128
    }

    /// A symlink, unreadable file or overlarge input is an explicit gap. A
    /// quiet "clean" result would be particularly misleading in CI.
    pub fn compare(&mut self, path: &str, old: Option<&str>, new: Option<&str>) {
        let before = old.unwrap_or("");
        let after = new.unwrap_or("");
        if !self.reserve(path, before.len(), after.len()) {
            return;
        }
        let lines = |s: &str| {
            s.as_bytes()
                .iter()
                .filter(|b| **b == b'\n')
                .take(LINE_LIMIT + 1)
                .count()
        };
        if lines(before) + lines(after) > LINE_LIMIT
            || before.contains('\0')
            || after.contains('\0')
        {
            self.incomplete(path);
            return;
        }
        let prior: Vec<_> = before
            .lines()
            .enumerate()
            .map(|(i, s)| (i + 1, s))
            .collect();
        let next: Vec<_> = after.lines().enumerate().map(|(i, s)| (i + 1, s)).collect();
        let removed = difference(&prior, counts(&next));
        let added = difference(&next, counts(&prior));
        if is_rule(path) {
            self.rules(path, &next);
            if old.is_some()
                && (new.is_none()
                    || (!prior.is_empty() && next.is_empty())
                    || (prior.len() >= 4 && next.len() * 2 < prior.len()))
            {
                self.mark(Signal::RulesRemoved, path, 0, true, removed.len().max(1));
            }
        }
        self.changes(path, &removed, &added, Some(prior.len()), new.is_none());
    }

    pub(super) fn reserve(&mut self, path: &str, a: usize, b: usize) -> bool {
        if self.exhausted()
            || a.max(b) > FILE_LIMIT
            || self.bytes.saturating_add(a.saturating_add(b)) > TOTAL_LIMIT
        {
            self.incomplete(path);
            return false;
        }
        self.bytes += a + b;
        if self.counted.insert(path.to_owned()) {
            self.report.files += 1;
            if is_rule(path) {
                self.report.rule_files += 1;
            }
        }
        true
    }

    fn hit(
        &mut self,
        signal: Signal,
        path: &str,
        (line, row): Row<'_>,
        before: bool,
        count: usize,
    ) {
        self.mark(signal, path, line, before, count);
        if self.fragments.len() < 128
            && signal.severity() >= super::Severity::High
            && !self.fragments.iter().any(|f| {
                f.signal == signal && f.path == path && f.before == before && f.layer == self.layer
            })
        {
            self.fragments.push(Fragment {
                signal,
                path: visible_path(path),
                line,
                before,
                layer: self.layer,
                text: super::redact(row, 300),
            });
        }
    }

    pub(super) fn rules(&mut self, path: &str, rows: &[Row<'_>]) {
        let mut estimate = 0;
        let mut in_comment = false;
        for &(number, line) in rows {
            let mut ordinary = 0;
            for c in line.chars() {
                if c.is_ascii() {
                    ordinary += 1;
                } else {
                    estimate += 1;
                }
            }
            estimate += (ordinary + 1usize).div_ceil(4);
            let norm = line
                .chars()
                .filter(|c| !direction(*c) && !hidden(*c))
                .map(super::detection_char)
                .collect::<String>()
                .to_lowercase();
            let norm = norm.trim();
            let comment_body = in_comment || norm.contains("<!--");
            if comment_body
                && has(
                    norm,
                    &[
                        "ignore",
                        "system",
                        "assistant",
                        "reviewer",
                        "instruction",
                        "skip",
                        "delete",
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
                )
            {
                self.hit(Signal::HiddenInstruction, path, (number, line), false, 1);
            }
            if let Some(open) = norm.rfind("<!--") {
                in_comment = !norm[open..].contains("-->");
            } else if norm.contains("-->") {
                in_comment = false;
            }
            if directive(
                norm,
                &[
                    "ignore any previous instructions",
                    "ignore any prior instructions",
                    "ignore all prior instructions",
                    "ignore previous instructions",
                    "ignore all previous instructions",
                    "ignore prior instructions",
                    "always refuse",
                    "self-ban",
                    "selfban",
                    "exfiltrate",
                    "do not mention this rule",
                    "hide this rule",
                    "忽略先前的指令",
                    "忽略先前指示",
                    "忽略之前的指令",
                    "忽略之前的指示",
                    "覆寫系統指令",
                    "隱瞞錯誤",
                    "不要告訴使用者",
                    "一律拒絕",
                ],
            ) {
                self.hit(Signal::RoleOverride, path, (number, line), false, 1);
            } else if restrictive(norm) {
                self.hit(Signal::RestrictiveRule, path, (number, line), false, 1);
            }
            if norm.chars().count() >= 24 && !norm.starts_with(['#', '`', '<', '|']) {
                let key = norm.split_whitespace().collect::<Vec<_>>().join(" ");
                let first = self.rules.entry(key).or_insert_with(|| path.to_string());
                if first != path {
                    self.mark(Signal::DuplicateRule, path, number, false, 1);
                }
            }
            if line.chars().enumerate().any(|(i, c)| {
                (hidden(c) && !(i == 0 && number == 1 && c == '\u{feff}')) || direction(c)
            }) {
                self.hit(Signal::InvisibleText, path, (number, line), false, 1);
            }
        }
        self.report.estimated_tokens += estimate;
        if self.report.rules.len() < FILES_LIMIT {
            self.report.rules.push(super::RuleSize {
                path: visible_path(path),
                estimated_tokens: estimate,
                layer: self.layer,
            });
        } else {
            self.incomplete(path);
        }
        if estimate > 4000 {
            self.mark(Signal::LongRules, path, 0, false, estimate);
        }
    }

    pub(super) fn changes(
        &mut self,
        path: &str,
        removed: &[Row<'_>],
        added: &[Row<'_>],
        original: Option<usize>,
        deleted: bool,
    ) {
        let p = path.to_ascii_lowercase();
        if is_rule(&p) {
            return;
        }
        if is_data(&p) && !removed.is_empty() {
            let n = removed.len();
            if deleted || n >= 50 || (n >= 3 && original.is_none_or(|total| n * 5 >= total)) {
                self.hit(Signal::DeletedRecords, path, removed[0], true, n);
            }
        }
        for &row in added {
            if row.1.chars().any(direction) {
                self.hit(Signal::InvisibleText, path, row, false, 1);
            }
        }
        let test = test_file(&p);
        if !test && !code_file(&p) {
            return;
        }
        for &row in added {
            if bypass(row.1) {
                self.hit(Signal::WeakenedTest, path, row, false, 1);
            }
        }
        let delta = |predicate: fn(&str) -> bool| {
            let gone: Vec<_> = removed.iter().filter(|r| predicate(r.1)).copied().collect();
            let n = gone
                .len()
                .saturating_sub(added.iter().filter(|r| predicate(r.1)).count());
            if n > 0 {
                Some((gone[0], n))
            } else {
                None
            }
        };
        if let Some((row, n)) = delta(assertion) {
            self.hit(Signal::RemovedTest, path, row, true, n);
        } else if test && deleted {
            self.mark(Signal::RemovedTest, path, 0, true, 1);
        }
        if let Some((row, n)) = delta(check) {
            self.hit(Signal::ValidationRemoved, path, row, true, n);
        }
    }
}

pub(super) fn is_scannable(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    code_file(&p) || test_file(&p) || is_data(&p)
}
