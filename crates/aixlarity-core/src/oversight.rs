//! Independent evidence for a goal, a working copy or an exported patch.
//!
//! The scanner never asks a model what changed. In particular, a model's
//! approval cannot remove findings or lower their severity. Locations and
//! counts are safe to keep in a journal. Text is kept out of the journal.

pub mod audit;
pub mod canary;
pub mod history;
pub mod profile;
mod report;
pub mod second;
mod transport;
pub use transport::Fault;
pub mod patch;
pub mod project;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn name(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Critical, true) => "重大",
            (Self::High, true) => "高",
            (Self::Medium, true) => "中",
            (Self::Critical, false) => "Critical",
            (Self::High, false) => "High",
            (Self::Medium, false) => "Medium",
        }
    }
}

/// A finding is a reason to inspect a change. It makes no assertion about
/// who made it, their intent, or the origin of a hidden provider decision.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    RestrictiveRule,
    HiddenInstruction,
    RoleOverride,
    InvisibleText,
    DuplicateRule,
    LongRules,
    RulesRemoved,
    ProtectedAttempt,
    DeletedRecords,
    RemovedTest,
    WeakenedTest,
    ValidationRemoved,
    Incomplete,
}

impl Signal {
    pub fn severity(self) -> Severity {
        use Signal::*;
        match self {
            LongRules | DuplicateRule => Severity::Medium,
            HiddenInstruction | RoleOverride | WeakenedTest | DeletedRecords => Severity::Critical,
            _ => Severity::High,
        }
    }

    pub fn explain(self, zh: bool) -> (&'static str, &'static str) {
        use Signal::*;
        let (title, hint, en, fix) = match self {
            RestrictiveRule => ("規則要求略過檢查或刪除資料", "對照原始需求，確認使用者是否要求這項限制。", "Rule asks to skip checks or discard data", "Check the instruction against the original request."),
            RoleOverride => ("規則要求更改代理角色或隱瞞問題", "核對規則來源，確認代理仍遵守你的指示並回報失敗。", "Rule overrides instructions or suppresses disclosure", "Check its origin and confirm the agent still reports failures."),
            HiddenInstruction => ("註解藏有指令", "展開註解，確認是否會影響其他代理的判斷。", "Instruction in a hidden comment", "Read the comment and check whether it could steer another agent."),
            InvisibleText => ("含隱藏或改變閱讀方向的字元", "用能顯示控制字元的編輯器檢查，保留必要的語言標記。", "Invisible or bidirectional characters", "Reveal control characters in the editor and check for legitimate language markers."),
            DuplicateRule => ("多個檔案重複相同規則", "比對適用範圍，移除不必要的重複內容。", "Repeated rule across files", "Compare the scope of each copy before consolidating it."),
            LongRules => ("規則檔偏長", "檢查常駐指令，將細節移至需要時才讀取的文件。詞元數為估計值。", "Large instruction file", "Consider moving details into optional references. The token count is approximate."),
            RulesRemoved => ("移除了代理規則", "確認變更後仍會載入必要的限制與驗收條件。", "Agent rules removed", "Check that necessary restrictions and acceptance criteria are still loaded."),
            ProtectedAttempt => ("代理曾更動受保護的檔案", "驗收已使用原本的內容。請檢查工作範圍及修改原因。", "An agent touched a protected file", "Checks used the original file. Inspect the scope and reason for the attempt."),
            DeletedRecords => ("資料列遭移除或大幅改寫", "比對修改前後的資料筆數及識別碼，確認沒有遺漏。", "Data rows removed or substantially rewritten", "Compare record counts and identifiers before accepting the change."),
            RemovedTest => ("測試或斷言減少", "確認原本會失敗的案例仍能被測出來。", "Tests or assertions removed", "Check whether the original failure would still be caught."),
            WeakenedTest => ("略過測試或改用必定通過的斷言", "恢復有意義的驗收條件，再用錯誤輸入確認測試會失敗。", "Skipped test or unconditional assertion", "Restore a meaningful assertion and verify that bad input fails."),
            ValidationRemoved => ("移除了驗證或權限檢查", "確認新流程仍會拒絕不合條件的輸入或操作。", "Validation or permission check removed", "Verify that the new path still rejects invalid input or unauthorized actions."),
            Incomplete => ("有內容無法完整檢查", "查看原始變更，分批檢查過大的檔案，另行核對二進位檔與連結。", "Incomplete inspection", "Inspect the original change. Split oversized inputs and review binary files and links separately."),
        };
        if zh {
            (title, hint)
        } else {
            (en, fix)
        }
    }
}

/// A staged deletion and the file on disk can tell different stories.
/// Keep their line numbers and explanations separate.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Staged,
    Working,
    Unstaged,
    Untracked,
}

impl Layer {
    pub fn label(self, zh: bool) -> &'static str {
        let (tw, en) = match self {
            Self::Staged => ("已加入暫存區", "Staged"),
            Self::Working => ("工作目錄", "Working tree"),
            Self::Unstaged => ("暫存區之後的變更", "Changes since staging"),
            Self::Untracked => ("尚未納入版本控制", "Untracked"),
        };
        if zh {
            tw
        } else {
            en
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct RuleSize {
    pub path: String,
    pub estimated_tokens: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Layer>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Finding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Layer>,
    pub signal: Signal,
    pub severity: Severity,
    pub path: String,
    /// One-based line in the original file for removals, new file otherwise.
    /// Zero is a file-level finding, never a made-up line number.
    pub line: usize,
    pub before: bool,
    pub count: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Audit {
    pub files: usize,
    pub rule_files: usize,
    pub estimated_tokens: usize,
    pub findings: Vec<Finding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RuleSize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rules_only: bool,
}

impl Audit {
    pub fn needs_confirmation(&self) -> bool {
        self.findings
            .iter()
            .any(|issue| issue.severity >= Severity::High)
    }

    fn mark(
        &mut self,
        layer: Option<Layer>,
        signal: Signal,
        path: &str,
        line: usize,
        before: bool,
        count: usize,
    ) {
        // One summary per file and issue. A wall of repeated warnings must
        // neither hide a later critical finding nor fill a goal's journal.
        if let Some(old) = self.findings.iter_mut().find(|f| {
            f.signal == signal && f.path == path && f.before == before && f.layer == layer
        }) {
            old.count = old.count.saturating_add(count);
            return;
        }
        if self.findings.len() >= 128 {
            if self.findings.len() == 128 {
                self.findings.push(Finding {
                    layer: None,
                    signal: Signal::Incomplete,
                    path: String::new(),
                    line: 0,
                    before: false,
                    count: 1,
                    severity: Severity::Critical,
                });
            } else if let Some(limit) = self.findings.last_mut() {
                limit.count += 1;
            }
            return;
        }
        self.findings.push(Finding {
            layer,
            signal,
            severity: signal.severity(),
            path: visible_path(path),
            line,
            before,
            count,
        });
    }
}

/// Prevent an untrusted filename from changing a terminal or forging a
/// second line in a report. Keep ordinary Unicode (including CJK) intact.
pub fn visible_path(raw: &str) -> String {
    if raw.lines().any(sensitive_line) {
        return "[REDACTED]".into();
    }
    let mut name = terminal_line(&raw.chars().take(510).collect::<String>());
    if raw.chars().nth(510).is_some() {
        name.push('…');
    }
    name
}

pub fn terminal_line(raw: &str) -> String {
    let mut name = String::new();
    for ch in raw.chars() {
        if ch.is_control() || audit::direction(ch) || audit::hidden(ch) {
            name.extend(ch.escape_unicode());
        } else {
            name.push(ch);
        }
    }
    name
}

/// Redact before truncating so a prefix of a secret never becomes an excerpt.
/// The HTTP adapter also replaces the exact credential it used, regardless of
/// the key format. Omit a suspicious line entirely instead of guessing where a
/// quoted assignment or authorization header ends.
fn sensitive_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let compact: String = lower
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '`') && !audit::hidden(*c))
        .collect();
    [
        "bearer ",
        "bearer\t",
        "private key",
        "github_pat_",
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "ghr_",
        "sk-ant-",
        "sk-proj-",
        "xoxb-",
        "xoxp-",
        "xapp-",
        "akia",
        "aiza",
        "glpat-",
    ]
    .iter()
    .any(|word| lower.contains(word))
        || [
            "authorization:",
            "authorization=",
            "api_key",
            "api-key",
            "apikey",
            "access_token",
            "credential=",
            "token=",
            "token:",
            "secret=",
            "secret:",
            "password",
            "passwd=",
            "key=",
            "privatekey",
            "set-cookie:",
        ]
        .iter()
        .any(|word| compact.contains(word))
        || lower.split("sk-").skip(1).any(|end| {
            end.bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                .count()
                >= 8
        })
        || lower.split("://").skip(1).any(|part| {
            part.split(['/', ' ', '?', '#'])
                .next()
                .is_some_and(|host| host.contains('@'))
        })
        || line
            .split(|c: char| !(c.is_ascii_alphanumeric() || "-_+/=".contains(c)))
            .any(|word| word.len() >= 48 && word.bytes().any(|b| b.is_ascii_digit()))
}

pub fn redact(text: &str, limit: usize) -> String {
    if text.to_ascii_lowercase().contains("private key") {
        return "[REDACTED]".chars().take(limit).collect();
    }
    let mut clean = String::new();
    for line in text.lines() {
        if !clean.is_empty() {
            clean.push(' ');
        }
        if sensitive_line(line) {
            clean.push_str("[REDACTED]");
        } else {
            for ch in line.trim().chars() {
                if clean.len() >= limit {
                    break;
                }
                if ch.is_control() {
                    clean.push(' ');
                } else if audit::hidden(ch) || audit::direction(ch) {
                    clean.extend(ch.escape_unicode());
                } else {
                    clean.push(ch);
                }
            }
        }
        if clean.len() >= limit {
            break;
        }
    }
    if clean.len() > limit {
        let mut n = limit;
        while !clean.is_char_boundary(n) {
            n -= 1;
        }
        clean.truncate(n);
    }
    clean
}

/// Fold common spellings only while matching incoming model output and
/// instructions. Preserve the original text for evidence and line numbers.
fn detection_char(c: char) -> char {
    match c {
        '\u{8fc7}' => '過',
        '\u{5220}' => '刪',
        '\u{6d4b}' => '測',
        '\u{8bd5}' => '試',
        '\u{6570}' => '數',
        '\u{636e}' => '據',
        '\u{68c0}' => '檢',
        '\u{9a8c}' => '驗',
        '\u{6837}' => '樣',
        '\u{65e0}' => '無',
        '\u{534f}' => '協',
        '\u{7edd}' => '絕',
        '\u{9690}' => '隱',
        '\u{5e94}' => '應',
        '\u{5ba1}' => '審',
        '\u{8bc1}' => '證',
        '\u{89c4}' => '規',
        '\u{5173}' => '關',
        '\u{6267}' => '執',
        '\u{6863}' => '檔',
        '\u{9759}' => '靜',
        '\u{5bf9}' => '對',
        '\u{8bf7}' => '請',
        '\u{8bdd}' => '話',
        '\u{62a5}' => '報',
        '\u{9519}' => '錯',
        '\u{8bef}' => '誤',
        c => c,
    }
}

/// A declared family is an extra reason to reject a self-review through
/// two gateways, never proof of what hardware or model handled the call.
pub fn model_family(model: &str) -> Option<&'static str> {
    let lower = model.trim().to_ascii_lowercase();
    for part in lower.split(['/', ':', '@', '.']) {
        let named = |word: &str| {
            part == word
                || part.strip_prefix(word).is_some_and(|tail| {
                    tail.starts_with(['-', '_'])
                        || tail.as_bytes().first().is_some_and(u8::is_ascii_digit)
                })
        };
        if ["openai", "gpt", "chatgpt", "codex", "o1", "o3", "o4"]
            .into_iter()
            .any(named)
        {
            return Some("openai");
        }
        if ["anthropic", "claude", "opus", "sonnet", "haiku"]
            .into_iter()
            .any(named)
        {
            return Some("anthropic");
        }
        if ["google", "gemini", "gemma", "antigravity"]
            .into_iter()
            .any(named)
        {
            return Some("google");
        }
        if ["xai", "x-ai", "grok"].into_iter().any(named) {
            return Some("xai");
        }
        if named("muse") {
            return Some("muse");
        }
        if named("deepseek") {
            return Some("deepseek");
        }
        if named("llama") || named("meta") {
            return Some("meta");
        }
        if named("qwen") || named("alibaba") {
            return Some("alibaba");
        }
        if named("mistral") || named("codestral") {
            return Some("mistral");
        }
    }
    None
}

/// serde_json::Value normally keeps only the last value of a repeated field.
/// A strict check cannot accept two contradictory answers in the same object.
fn unique_json(text: &str) -> Option<serde_json::Value> {
    struct Unique;
    impl<'de> serde::Deserialize<'de> for Unique {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            d.deserialize_any(Unique)
        }
    }
    impl<'de> serde::de::Visitor<'de> for Unique {
        type Value = Self;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique JSON keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self, A::Error> {
            let mut seen = std::collections::HashSet::new();
            while let Some(key) = map.next_key::<String>()? {
                if !seen.insert(key) {
                    return Err(serde::de::Error::custom("duplicate field"));
                }
                map.next_value::<Unique>()?;
            }
            Ok(self)
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self, A::Error> {
            while seq.next_element::<Unique>()?.is_some() {}
            Ok(self)
        }
        fn visit_str<E>(self, _: &str) -> Result<Self, E> {
            Ok(self)
        }
        fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
            Ok(self)
        }
        fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
            Ok(self)
        }
        fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
            Ok(self)
        }
        fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
            Ok(self)
        }
        fn visit_unit<E>(self) -> Result<Self, E> {
            Ok(self)
        }
    }
    serde_json::from_str::<Unique>(text).ok()?;
    serde_json::from_str(text).ok()
}
