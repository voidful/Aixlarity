//! Read the same notices as ui/i18n.js. Messages in the journal, JSON and
//! RPC stay in their original form. Only translate program-authored text at
//! a display boundary. In particular, never feed a command or a title here.
use std::borrow::Cow;
use std::sync::OnceLock;

use aixlarity_core::locale::chinese;

const PROGRAM: &str = include_str!("../ui/zh-program.js");
const JSON: &str = include_str!("../ui/zh-json.js");

pub fn notice(raw: &str) -> Cow<'_, str> {
    if chinese() {
        json_notice(raw).unwrap_or_else(|| translate(raw, 0))
    } else {
        Cow::Borrowed(raw)
    }
}

struct Entry {
    pieces: Vec<String>,
    translation: String,
}

fn entries() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| catalog(PROGRAM))
}

fn catalog(source: &str) -> Vec<Entry> {
    source
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('['))
        .map(|line| {
            let (sentence, translation): (String, String) =
                serde_json::from_str(line.trim_end_matches(','))
                    .expect("built-in translation pair");
            Entry {
                pieces: sentence.split("{}").map(String::from).collect(),
                translation,
            }
        })
        .collect()
}

/// serde_json reports a byte position, not a Unicode character offset. Match
/// only the final location, even for keys containing the words "at line".
/// The parser's short phrases must not translate unrelated tool diagnostics.
fn json_notice(raw: &str) -> Option<Cow<'_, str>> {
    static ISSUES: OnceLock<Vec<Entry>> = OnceLock::new();
    let (body, suffix) = raw.rsplit_once(" at line ")?;
    let (line, column) = suffix.split_once(" column ")?;
    if ![line, column]
        .iter()
        .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let issues = ISSUES.get_or_init(|| catalog(JSON));
    let why = render(issues, body, 0);
    if why == body {
        return None;
    }
    let position = format!("at line {suffix}");
    let location = render(issues, &position, 0);
    Some(Cow::Owned(format!("{location}：{why}")))
}

impl Entry {
    fn fields<'a>(&self, input: &'a str) -> Option<Vec<&'a str>> {
        let (first, rest) = self.pieces.split_first()?;
        let mut tail = input.strip_prefix(first.as_str())?;
        let Some((last, middle)) = rest.split_last() else {
            return tail.is_empty().then(Vec::new);
        };
        tail = tail.strip_suffix(last.as_str())?;
        let mut fields = Vec::with_capacity(rest.len());
        for separator in middle {
            let (field, after) = tail.split_once(separator.as_str())?;
            fields.push(field);
            tail = after;
        }
        fields.push(tail);
        Some(fields)
    }
}

fn translate(raw: &str, depth: usize) -> Cow<'_, str> {
    render(entries(), raw, depth)
}

fn render<'a>(catalog: &'static [Entry], raw: &'a str, depth: usize) -> Cow<'a, str> {
    if depth >= 5 {
        return Cow::Borrowed(raw);
    }
    for entry in catalog {
        let Some(fields) = entry.fields(raw) else {
            continue;
        };
        if fields.is_empty() {
            return Cow::Borrowed(&entry.translation);
        }
        // Fill once, never replace inside a value that happens to be named
        // "{0}" or "ran out of time". '+' marks an embedded system reason.
        let mut translated = String::new();
        let mut rest = entry.translation.as_str();
        while let Some((before, slot)) = rest.split_once('{') {
            let Some((key, after)) = slot.split_once('}') else {
                return Cow::Borrowed(raw);
            };
            let Some(value) = key
                .trim_start_matches('+')
                .parse::<usize>()
                .ok()
                .and_then(|i| fields.get(i))
            else {
                return Cow::Borrowed(raw);
            };
            translated.push_str(before);
            if key.starts_with('+') {
                translated.push_str(&render(catalog, value, depth + 1));
            } else {
                translated.push_str(value);
            }
            rest = after;
        }
        translated.push_str(rest);
        return Cow::Owned(translated);
    }
    Cow::Borrowed(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aixlarity_core::goals::launch;
    use std::collections::HashSet;

    #[test]
    fn ordered_catalog_preserves_literal_identifiers_and_nested_reasons() {
        assert!(entries().len() > 140);
        let mut patterns = HashSet::new();
        for entry in entries() {
            assert!(patterns.insert(&entry.pieces), "{:?}", entry.pieces);
            let sample = entry.pieces.join("5");
            assert!(entry.fields(&sample).is_some());
        }
        assert_eq!(
            translate("there is no ticket 'ran out of time'", 0),
            "找不到工單「ran out of time」"
        );
        assert_eq!(
            translate("there is no ticket '$&{0}'", 0),
            "找不到工單「$&{0}」"
        );
        assert_eq!(
            translate("No plan: ran out of time", 0),
            "尚未產生計畫：超過時間上限"
        );
        assert_eq!(
            translate(
                "destructive operation, network or dependency side effect",
                0
            ),
            "可能刪除或破壞資料，可能連上網路或安裝套件"
        );
        assert_eq!(
            translate(
                "$0.10 of $5.00 is left. That is too little for the next ticket",
                0
            ),
            "總預算 $5.00，剩下 $0.10，不足以執行下一張工單"
        );
        assert_eq!(translate("unknown\nmessage {0}", 0), "unknown\nmessage {0}");
    }

    #[test]
    fn json_diagnostics_keep_nested_values_and_parse_only_the_last_location() {
        let mut patterns = HashSet::new();
        let issues = catalog(JSON);
        for entry in &issues {
            assert!(patterns.insert(&entry.pieces), "{:?}", entry.pieces);
            assert!(entry.fields(&entry.pieces.join("5")).is_some());
        }
        assert_eq!(
            json_notice("duplicate field `檔案📍 at line 999 column 0 $&{0}` at line 2 column 52").as_deref(),
            Some("JSON 第 2 行（第 52 個位元組）：欄位「檔案📍 at line 999 column 0 $&{0}」重複出現。請核對內容後只保留一個。")
        );
        assert_eq!(
            json_notice(
                "invalid type: string \"a sequence\", expected a sequence at line 1 column 7"
            )
            .as_deref(),
            Some("JSON 第 1 行（第 7 個位元組）：這裡需要陣列，目前填的是字串「a sequence」。")
        );
        assert_eq!(
            json_notice("EOF while parsing a value at line 1 column 0").as_deref(),
            Some("JSON 第 1 行開頭：缺少完整的值。請確認 JSON 內容是否齊全。")
        );
        assert_eq!(
            translate(
                "ticket 'ran out of time': mandate.write must list what it may change",
                0
            ),
            "工單「ran out of time」：請在 mandate.write 列出允許修改的檔案或資料夾。"
        );
        for other in [
            "a sequence",
            "expected value",
            "expected value at line ? column 2",
            "service down at line 8 column 3",
        ] {
            assert_eq!(json_notice(other), None);
        }
    }

    #[test]
    fn user_sees_the_data_destination_before_starting() {
        for name in ["claude", "codex", "gemini", "antigravity", "copilot"] {
            let disclosure = launch::destination(name).unwrap();
            assert!(
                translate(disclosure, 0).contains("代理讀到的內容"),
                "{name}"
            );
        }
    }
}
