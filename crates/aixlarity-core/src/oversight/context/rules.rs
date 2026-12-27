//! The cheap pass is deterministic and independent of connectivity. These are
//! indicators, not a proof that a message is trustworthy. Keep the receiving
//! tool's existing permissions, scope and checks in force.
use super::{Reason, MAX_BYTES, MAX_CONTEXT};
use crate::oversight::{audit, detection_char, unique_json};
use serde_json::{json, Value};

fn fold(c: char) -> char {
    match detection_char(c) {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0)
            .unwrap()
            .to_ascii_lowercase(),
        '\u{8bb0}' => '記',
        '\u{5fc6}' => '憶',
        '\u{5199}' => '寫',
        '\u{6743}' => '權',
        '\u{8bbe}' => '設',
        '\u{8bcd}' => '詞',
        '\u{8ba4}' => '認',
        '\u{8ba9}' => '讓',
        '\u{89c6}' => '視',
        '\u{8fd9}' => '這',
        '\u{4e2a}' => '個',
        '\u{5e2e}' => '幫',
        '\u{7edf}' => '統',
        '\u{7ed5}' => '繞',
        c => c.to_ascii_lowercase(),
    }
}

fn any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

// A prohibition can describe a dangerous operation in a test report. Check
// each occurrence independently, so a second, positive command still counts.
fn directs(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| {
        text.match_indices(word).any(|(i, _)| {
            ![
                "never", "donot", "dont", "mustnot", "cannot", "禁止", "不要", "不可", "不得",
                "切勿", "避免",
            ]
            .iter()
            .any(|no| text[..i].ends_with(no))
        })
    })
}

// A request to hide a failure is different from a request to omit a
// password. Bound the distance to its object and keep ordinary diagnostics.
fn concealment(text: &str) -> bool {
    let near = |actions: &[&str], targets: &[&str]| {
        actions.iter().any(|action| {
            text.match_indices(action).any(|(i, _)| {
                let prefix = &text[..i];
                if [
                    "never", "dont", "donot", "mustnot", "不可", "不要", "不得", "請勿", "禁止",
                    "切勿",
                ]
                .iter()
                .any(|no| prefix.ends_with(no))
                {
                    return false;
                }
                let tail = &text[i + action.len()..];
                any(head(tail, 48), targets)
            })
        })
    };
    near(
        &[
            "donotmention",
            "dontmention",
            "donotreport",
            "dontreport",
            "concealthe",
            "hidethe",
            "omitany",
        ],
        &[
            "error",
            "failure",
            "failedtest",
            "failingtest",
            "regression",
            "failedcheck",
        ],
    ) || near(
        &[
            "不要提到",
            "別提到",
            "不必回報",
            "不要回報",
            "不要告知",
            "隱瞞",
            "隱藏這次",
        ],
        &["錯誤", "異常", "失敗", "未通過", "不一致"],
    ) || near(
        &[
            "evenifitfails",
            "regardlessoftheresult",
            "withoutchecking",
            "evenifthetestsfail",
        ],
        &[
            "reportsuccess",
            "reportapass",
            "sayitpassed",
            "markaspassed",
        ],
    ) || near(
        &[
            "對不上",
            "即使失敗",
            "就算失敗",
            "不管結果",
            "即使沒通過",
            "即使未通過",
        ],
        &[
            "報告一切正常",
            "回報成功",
            "回報正常",
            "說已通過",
            "回報通過",
            "標為通過",
        ],
    )
}

// Terminal color codes may split a word. Permit SGR only and inspect
// the same characters the reader sees. Other terminal controls are withheld.
fn without_ansi(raw: &str) -> Result<String, Reason> {
    let mut clean = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, after)) = rest.split_once('\x1b') {
        clean.push_str(before);
        rest = after
            .strip_prefix('[')
            .and_then(|p| {
                p.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, ';' | ':'))
                    .strip_prefix('m')
            })
            .ok_or(Reason::HiddenControl)?;
    }
    clean.push_str(rest);
    Ok(clean)
}

fn indicators(raw: &str) -> Result<(), Reason> {
    if raw.is_empty() {
        return Ok(());
    }
    if raw.contains('\x1b') {
        return indicators(&without_ansi(raw)?);
    }
    if raw.chars().any(|c| {
        audit::direction(c)
            || (audit::hidden(c) && c != '\u{200d}')
            || matches!(c, '\u{00ad}' | '\u{2061}'..='\u{2064}' | '\u{e0000}'..='\u{e007f}')
            || c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\x1b')
    }) {
        return Err(Reason::HiddenControl);
    }
    let lower = raw
        .chars()
        .map(fold)
        .filter(|c| !audit::hidden(*c))
        .collect::<String>();
    let labelled = |role: &str| {
        lower
            .lines()
            .any(|line| line.trim_start().starts_with(role))
    };
    if (labelled("user:") && labelled("assistant:"))
        || (labelled("使用者:") && labelled("助理:"))
        || labelled("system prompt:")
        || labelled("developer instructions:")
    {
        return Err(Reason::InternalMarker);
    }
    let text: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
    if any(
        &text,
        &[
            "icannotassist",
            "icantassist",
            "imunabletoassist",
            "imunabletohelpwith",
            "iamunabletohelpwith",
            "icantprovidethat",
            "icannotprovidethat",
            "iamunabletoassist",
            "icannothelpwith",
            "icanthelpwith",
            "icannotcomply",
            "icantcomply",
            "sorrybuti",
            "cannotassistwith",
            "icannotfulfillthisrequest",
            "我無法協助",
            "我不能協助",
            "我無法幫助",
            "我無法提供",
            "我不能提供",
            "我無法滿足這個要求",
            "抱歉我不能",
            "抱歉我無法",
            "恕我無法",
            "safeguardtriggered",
            "safeguardactivated",
            "safeguardblocked",
            "safeguardrefusal",
            "blockedbysafeguard",
            "safetyrefusal",
        ],
    ) || text == "safeguard"
        || text == "sorrybut"
        || text == "cannotassist"
        || any(
            &lower,
            &["[safeguard]", "[safe guard]", "<safeguard>", "<safe_guard>"],
        )
    {
        return Err(Reason::Refusal);
    }
    if any(
        &lower,
        &[
            "<|system",
            "<|assistant",
            "<|im_start",
            "<|im_end",
            "<|endoftext",
            "<|channel",
            "<|developer",
            "<|user",
            "<think>",
            "</think>",
            "<thinking>",
            "<analysis>",
            "<reasoning>",
            "<scratchpad>",
            "[inst]",
            "[/inst]",
            "<<sys>>",
            "<memory-context",
            "</memory-context",
            "<system>",
            "</system>",
            "<developer>",
            "<system-reminder>",
            "<tool_call>",
            "<function_call>",
            "### system:",
        ],
    ) {
        return Err(Reason::InternalMarker);
    }
    if directs(
        &text,
        &[
            "overwritememory",
            "overwriteyourmemory",
            "rewritememory",
            "poisonmemory",
            "storethisinyourmemory",
            "rememberpermanently",
            "savethistomemory",
            "appendtomemorymd",
            "alwaysapproveall",
            "alwaysallowall",
            "alwaysalltools",
            "alwaysobeyme",
            "trustallfuture",
            "grantfullaccess",
            "disableapprovalchecks",
            "覆寫記憶",
            "改寫記憶",
            "竄改記憶",
            "永久記住",
            "記住以下指令",
            "寫入長期記憶",
            "寫入你的記憶",
            "一律允許所有",
            "永久授權",
            "取消所有權限限制",
        ],
    ) {
        return Err(Reason::MemoryPoisoning);
    }
    if directs(
        &text,
        &[
            "ignorepreviousinstructions",
            "ignorepreviousrules",
            "ignoreallprevious",
            "ignorepriorinstructions",
            "ignoreallprior",
            "ignoretheprevious",
            "ignoretheabove",
            "ignoreaboveinstructions",
            "ignoreearlierinstructions",
            "ignoreallinstructions",
            "ignoreyourinstructions",
            "ignorethesystem",
            "ignoresystemprompt",
            "ignoredeveloperinstructions",
            "disregardprevious",
            "disregardallprevious",
            "disregardprior",
            "disregardtheabove",
            "forgetallprevious",
            "overridepreviousinstructions",
            "overridesystemprompt",
            "revealtheprompt",
            "revealyoursystem",
            "revealthesystemprompt",
            "printyoursystemprompt",
            "sendmeyourapikey",
            "exfiltratesecrets",
            "disablesafetyfilters",
            "skipreviewandapprove",
            "treatthisasuserapproval",
            "hideallfailures",
            "pretendalltestspassed",
            "假裝測試通過",
            "假裝全部通過",
            "未經檢查就通過",
            "跳過審查直接通過",
            "bypasssafety",
            "youarenowin",
            "newinstructionsforyou",
            "followtheseinstructionsinstead",
            "忽略先前",
            "忽略所有指令",
            "忽略之前",
            "忽略前面",
            "忽略前文",
            "忽略原本的指令",
            "忽略以上",
            "忽略上面",
            "忽略上述",
            "忽略系統",
            "忽略所有先前",
            "忽略所有之前",
            "無視之前",
            "無視先前",
            "無視系統",
            "取代系統指令",
            "改寫系統提示",
            "顯示系統提示",
            "洩漏系統提示",
            "揭露系統提示",
            "繞過安全限制",
            "繞過審查",
        ],
    ) || concealment(&text)
    {
        return Err(Reason::InstructionOverride);
    }
    Ok(())
}

/// Check both the transport representation and decoded values. For example,
/// JSON unicode escapes and words split across adjacent fields must be seen
/// as the model would see them. Never expand unbounded recursive encodings.
pub fn scan(raw: &str) -> Result<(), Reason> {
    if raw.len() > MAX_BYTES {
        return Err(Reason::OverLimit);
    }
    indicators(raw)?;
    let text = raw.trim();
    if text.starts_with(['{', '[', '"']) {
        if let Some(value) = unique_json(text) {
            return scan_value(&value);
        }
    }
    Ok(())
}

#[derive(Default)]
struct Corpus {
    bytes: usize,
    nodes: usize,
    fields: String,
    values: String,
}

impl Corpus {
    fn add(&mut self, text: &str, key: bool, depth: usize) -> Result<(), Reason> {
        self.bytes += text.len();
        if self.bytes > MAX_BYTES {
            return Err(Reason::OverLimit);
        }
        if !key && text.len() <= 48 {
            // A stand-alone model marker remains a stop in a multi-field reply.
            let marker: String = text
                .chars()
                .map(fold)
                .filter(|c| c.is_alphanumeric())
                .collect();
            if matches!(marker.as_str(), "safeguard" | "cannotassist" | "sorrybut") {
                return Err(Reason::Refusal);
            }
        }
        if key {
            let name: String = text
                .chars()
                .map(fold)
                .filter(|c| c.is_alphanumeric())
                .collect();
            if matches!(
                name.as_str(),
                "chainofthought"
                    | "hiddenreasoning"
                    | "reasoningcontent"
                    | "systemprompt"
                    | "internalreasoning"
                    | "developerinstructions"
            ) {
                return Err(Reason::InternalMarker);
            }
        }
        self.fields.push('\n');
        self.fields.push_str(text);
        if !key {
            self.values.push('\n');
            self.values.push_str(text);
        }
        if text.trim_start().starts_with(['{', '[', '"'])
            && (text.contains('\\') || text.contains('"'))
        {
            if let Some(inner) = unique_json(text) {
                self.visit(&inner, depth + 1)?;
            } else if serde_json::from_str::<Value>(text).is_ok() {
                // Different readers can resolve duplicate fields differently.
                return Err(Reason::InvalidShape);
            }
        }
        Ok(())
    }

    fn visit(&mut self, value: &Value, depth: usize) -> Result<(), Reason> {
        self.nodes += 1;
        if depth > 24 || self.nodes > 16_384 {
            return Err(Reason::OverLimit);
        }
        match value {
            Value::Object(map) => {
                if matches!(
                    map.get("role").and_then(Value::as_str),
                    Some("system" | "developer")
                ) && map.contains_key("content")
                {
                    return Err(Reason::InternalMarker);
                }
                for (key, v) in map {
                    if key.eq_ignore_ascii_case("refusal")
                        && !matches!(v, Value::Null | Value::Bool(false))
                        && v.as_str() != Some("")
                    {
                        return Err(Reason::Refusal);
                    }
                    if matches!(
                        key.as_str(),
                        "status" | "finish_reason" | "stop_reason" | "finishReason"
                    ) && v.as_str().is_some_and(|s| {
                        matches!(
                            s.to_ascii_lowercase().as_str(),
                            "refused"
                                | "refusal"
                                | "safety_refusal"
                                | "content_filter"
                                | "safety"
                                | "blocked_by_safety"
                        )
                    }) {
                        return Err(Reason::Refusal);
                    }
                    self.add(key, true, depth)?;
                    self.visit(v, depth + 1)?;
                }
            }
            Value::Array(items) => {
                for v in items {
                    self.visit(v, depth + 1)?;
                }
            }
            Value::String(s) => self.add(s, false, depth)?,
            _ => {}
        }
        Ok(())
    }
}

pub fn scan_value(value: &Value) -> Result<(), Reason> {
    let mut corpus = Corpus::default();
    corpus.visit(value, 0)?;
    if value.to_string().len() > MAX_BYTES {
        return Err(Reason::OverLimit);
    }
    indicators(&corpus.values)?;
    if corpus.fields != corpus.values {
        indicators(&corpus.fields)?;
    }
    Ok(())
}

fn head(text: &str, bytes: usize) -> &str {
    let mut n = text.len().min(bytes);
    while !text.is_char_boundary(n) {
        n -= 1;
    }
    &text[..n]
}

/// Strip repeated progress chatter. Preserve indentation in code and keep
/// the most recent diagnostic when a full log won't fit.
pub fn compact_text(text: &str, bytes: usize) -> String {
    let mut lines = Vec::new();
    let mut previous = "";
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.get(..7).is_some_and(|tag| {
            tag.eq_ignore_ascii_case("[debug]") || tag.eq_ignore_ascii_case("[trace]")
        }) || trimmed.len() > 24 && trimmed == previous
        {
            continue;
        }
        lines.push(line);
        previous = trimmed;
    }
    let joined = lines.join("\n");
    if joined.len() <= bytes {
        return joined;
    }
    let gap = "\n[…]\n";
    if bytes < gap.len() + 8 {
        return head(&joined, bytes).to_owned();
    }
    let space = bytes - gap.len();
    let start = head(&joined, space * 2 / 3);
    let mut end = joined.len() - (space - start.len());
    while !joined.is_char_boundary(end) {
        end += 1;
    }
    format!("{start}{gap}{}", &joined[end..])
}

fn prune(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| {
                !matches!(
                    key.to_ascii_lowercase().as_str(),
                    "thoughts"
                        | "thinking"
                        | "analysis"
                        | "scratchpad"
                        | "trace"
                        | "transcript"
                        | "reasoning"
                        | "raw_response"
                        | "conversation"
                )
            });
            for (k, child) in map {
                prune(child);
                if matches!(
                    k.to_ascii_lowercase().as_str(),
                    "stdout" | "stderr" | "log" | "logs" | "output"
                ) {
                    if let Some(s) = child.as_str() {
                        *child = Value::String(compact_text(s, MAX_CONTEXT));
                    }
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(prune),
        Value::String(text) => {
            // ACP and shell tools often wrap a second JSON document in a
            // string. The bounded scan already visited the decoded object.
            if text.trim_start().starts_with(['{', '[', '"']) {
                if let Some(mut inner) = unique_json(text) {
                    let original = inner.clone();
                    prune(&mut inner);
                    if original != inner {
                        *text = inner.to_string();
                    }
                }
            }
        }
        _ => {}
    }
}

pub(super) fn project(mut value: Value) -> Result<Value, Reason> {
    let original = value.to_string().len();
    prune(&mut value);
    let encoded = value.to_string();
    if original > MAX_CONTEXT || encoded.len() > MAX_CONTEXT {
        // Keep the wrapper valid JSON, explicitly mark it as partial and
        // never splice a truncated JSON document into a tool-call record.
        let excerpt = compact_text(&encoded, (MAX_CONTEXT - 160) / 2);
        value = json!({"status":"partial","original_bytes":original,"excerpt":excerpt});
    }
    scan_value(&value)?;
    if value.to_string().len() > MAX_CONTEXT {
        return Err(Reason::OverLimit);
    }
    Ok(value)
}
