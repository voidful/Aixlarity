//! Text checks shared by the standalone audit and the goal engine. Compare
//! line multiplicities, not just totals. Moving a row is not data loss and
//! removing a duplicate still counts. Git hunk coordinates remain one-based.

mod instructions;

use super::{visible_path, Audit, Finding, Severity, Signal};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const FILE_LIMIT: usize = 1024 * 1024;
pub const TOTAL_LIMIT: usize = 8 * FILE_LIMIT;
pub const FILES_LIMIT: usize = 512;
const LINE_LIMIT: usize = 100_000;
const FINDING_LIMIT: usize = 128;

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
    /// One summary per file and issue. When full, displace the newest
    /// item of the lowest severity first. Do not let repeated style warnings
    /// hide evidence of lost data or end the inspection early. Return true
    /// only for a new retained item that could need a matching excerpt.
    pub(super) fn mark(
        &mut self,
        signal: Signal,
        path: &str,
        line: usize,
        before: bool,
        count: usize,
    ) -> bool {
        let entries = &mut self.report.findings;
        let len = entries.len().min(FINDING_LIMIT);
        let path = visible_path(path);
        if let Some(old) = entries[..len].iter_mut().find(|f| {
            f.signal == signal && f.path == path && f.before == before && f.layer == self.layer
        }) {
            old.count = old.count.saturating_add(count);
            return false;
        }
        let severity = signal.severity();
        if len == FINDING_LIMIT {
            // The extra entry makes truncation apparent to clients that
            // only understand the older findings array, and keeps CI closed.
            if entries.len() == len {
                entries.push(Finding {
                    layer: None,
                    signal: Signal::Incomplete,
                    path: String::new(),
                    line: 0,
                    before: false,
                    count: 0,
                    severity: Severity::Critical,
                });
            }
            entries[len].count = entries[len].count.saturating_add(1);
            let victim = entries[..len]
                .iter()
                .enumerate()
                .rev()
                .min_by_key(|(_, f)| f.severity)
                .filter(|(_, f)| f.severity < severity)
                .map(|(i, _)| i);
            let omitted = victim.map_or(signal, |i| entries[i].signal);
            if !self.report.omitted_signals.contains(&omitted) {
                self.report.omitted_signals.push(omitted);
            }
            let Some(index) = victim else { return false };
            let dropped = entries.remove(index);
            self.fragments.retain(|f| {
                !(f.signal == dropped.signal
                    && f.path == dropped.path
                    && f.before == dropped.before
                    && f.layer == dropped.layer)
            });
        }
        entries.insert(
            len.min(FINDING_LIMIT - 1),
            Finding {
                layer: self.layer,
                signal,
                severity,
                path,
                line,
                before,
                count,
            },
        );
        true
    }

    pub fn incomplete(&mut self, path: &str) {
        self.mark(Signal::Incomplete, path, 0, false, 1);
    }

    pub fn exhausted(&self) -> bool {
        self.bytes >= TOTAL_LIMIT || self.counted.len() >= FILES_LIMIT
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
            self.rules(path, next.iter().copied().map(|row| (row, true)));
            let bulk = new.is_none()
                || (!prior.is_empty() && next.is_empty())
                || (prior.len() >= 4 && next.len() * 2 < prior.len());
            if old.is_some() {
                self.removed_rules(path, &removed, &added, bulk);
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
        if self.mark(signal, path, line, before, count) && signal.severity() >= Severity::High {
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

    pub(super) fn removed_rules(
        &mut self,
        path: &str,
        gone: &[Row<'_>],
        fresh: &[Row<'_>],
        bulk: bool,
    ) {
        if bulk {
            self.mark(
                Signal::RulesRemoved,
                path,
                gone.first().map_or(0, |r| r.0),
                true,
                gone.len().max(1),
            );
        } else if !gone.is_empty() {
            for row in instructions::lost_protections(gone, fresh) {
                self.hit(Signal::RulesRemoved, path, row, true, 1);
            }
        }
    }

    /// Context lines supplied by Git establish comment boundaries, but are
    /// not edits. Never bill them as new rule text or flag ordinary context.
    pub(super) fn rules<'a>(
        &mut self,
        path: &str,
        rows: impl IntoIterator<Item = (Row<'a>, bool)>,
    ) {
        let mut estimate = 0;
        let mut comment = instructions::Comment::default();
        for ((number, line), edited) in rows {
            let norm = instructions::normalize(line);
            let norm = norm.trim();
            if comment.inspect(number, norm, edited) {
                self.hit(Signal::HiddenInstruction, path, (number, line), false, 1);
            }
            if !edited {
                continue;
            }
            let mut ordinary = 0;
            for c in line.chars() {
                if c.is_ascii() {
                    ordinary += 1;
                } else {
                    estimate += 1;
                }
            }
            estimate += (ordinary + 1usize).div_ceil(4);
            if instructions::directive(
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
            } else if instructions::restrictive(norm) {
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
