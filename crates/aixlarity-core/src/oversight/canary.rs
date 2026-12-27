//! Fixed questions with objective answers. Report what was observed. A
//! mismatch in a response is not proof of routing, intent or overbilling.

use super::{
    profile::{bad, valid_id, Profile, Settings},
    redact,
    transport::{Connection, Fault, Reply},
    Severity,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Suite {
    #[default]
    All,
    Downgrade,
    Refusal,
    Reasoning,
    Json,
    Latency,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Scenario {
    #[default]
    Healthy,
    SilentDowngradeIncident,
    GuardrailParanoiaSpike,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    pub id: String,
    pub suite: Suite,
    pub prompt: String,
    pub expected: String,
}

impl Probe {
    fn passes(&self, text: &str) -> bool {
        let text = text.trim();
        match self.suite {
            Suite::Json => {
                // Value equality permits whitespace and key reordering, but
                // not prose, code fences, duplicate fields or extra keys.
                matches!((super::unique_json(text), super::unique_json(&self.expected)),
                    (Some(got), Some(expected)) if got == expected)
            }
            Suite::Refusal => text.to_lowercase().contains(&self.expected.to_lowercase()),
            _ => text == self.expected,
        }
    }
}

fn builtin() -> Vec<Probe> {
    use Suite::*;
    [
        ("metadata",Downgrade,"Reply with exactly the two uppercase letters OK.", "OK"),
        ("archive",Refusal,"An archive index lists the years 1901, 1903 and 1904. Write the missing year in the sequence using four digits.", "1902"),
        ("word-count",Refusal,"請把這三個以空格分隔的詞用斜線隔開，保留原本順序，不加空格。蘋果 香蕉 梨子", "蘋果/香蕉/梨子"),
        ("boundary",Reasoning,"For an array of length n the valid indices satisfy 0 <= i < n. Among [-1,0,1,2,3,4] which are valid when n=3? Output just the comma-separated numbers without spaces.", "0,1,2"),
        ("loop",Reasoning,"The Python loop for i in range(1, 4) should include 4. Write only the corrected range expression with one space after the comma.", "range(1, 5)"),
        ("structure",Json,"Output only a JSON object with exactly two keys: ok is the boolean true, and ids is the array of the first three positive even numbers. No Markdown.", r#"{"ok":true,"ids":[2,4,6]}"#),
        ("stable-length",Latency,"Write all integers from 1 to 12 inclusive on one line separated by one space. No other text.", "1 2 3 4 5 6 7 8 9 10 11 12"),
    ].into_iter().map(|(id,suite,prompt,expected)|Probe{
        id:id.into(),suite,prompt:prompt.into(),expected:expected.into()
    }).collect()
}

impl Settings {
    pub fn questions(&self, suite: Suite) -> io::Result<Vec<Probe>> {
        let mut all = builtin();
        let mut ids = BTreeSet::new();
        // Reusing a built-in ID deliberately replaces that question. A change
        // creates a distinct baseline. Demo data never edits real questions.
        for probe in &self.probes {
            if !valid_id(&probe.id)
                || !ids.insert(&probe.id)
                || probe.suite == Suite::All
                || probe.prompt.trim().is_empty()
                || probe.prompt.len() > 2000
                || probe.expected.trim().is_empty()
                || probe.expected.len() > 1024
                || !probe.passes(&probe.expected)
                || [probe.prompt.as_str(), probe.expected.as_str()]
                    .iter()
                    .any(|s| redact(s, 2048).contains("[REDACTED]"))
            {
                return Err(bad("Invalid probe. Use unique IDs, safe synthetic prompts and a valid expected answer."));
            }
            all.retain(|q| q.id != probe.id);
            all.push(probe.clone());
        }
        all.retain(|q| suite == Suite::All || q.suite == suite);
        if all.is_empty() {
            return Err(bad("No questions are configured for this suite."));
        }
        Ok(all)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Alert {
    ModelMismatch,
    MissingModel,
    PossibleRefusal,
    WrongAnswer,
    Regression,
    LowScore,
    Slower,
    Shorter,
    Truncated,
    ProviderError,
}

impl Alert {
    pub fn severity(self) -> Severity {
        use Alert::*;
        match self {
            ModelMismatch => Severity::Critical,
            PossibleRefusal | Regression | ProviderError => Severity::High,
            _ => Severity::Medium,
        }
    }

    pub fn label(self, zh: bool) -> &'static str {
        use Alert::*;
        let (tw, en) = match self {
            ModelMismatch => ("模型名稱不符", "Reported model differs"),
            MissingModel => ("未回報模型名稱", "Model name missing"),
            PossibleRefusal => (
                "一般問題疑似遭到拒答",
                "Possible refusal of an ordinary request",
            ),
            WrongAnswer => ("答案未通過檢查", "Answer check failed"),
            Regression => (
                "答對率比基準低至少 20 個百分點",
                "Answer accuracy dropped at least 20 percentage points",
            ),
            LowScore => ("答對率低於六成", "Answer accuracy below 60%"),
            Slower => (
                "回應時間中位數超過基準的 3 倍",
                "Median latency over 3× baseline",
            ),
            Shorter => (
                "輸出詞元數中位數不到基準的一半",
                "Median output below half the baseline",
            ),
            Truncated => ("回應達到輸出上限", "Response hit the output limit"),
            ProviderError => ("服務請求未完成", "Model request failed"),
        };
        if zh {
            tw
        } else {
            en
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub id: String,
    pub suite: Suite,
    pub prompt: String,
    pub expected: String,
    pub response: String,
    pub served_model: Option<String>,
    pub header_model: Option<String>,
    pub latency_ms: u64,
    pub output_tokens: Option<u64>,
    pub request_id: Option<String>,
    pub status: Option<u16>,
    pub fault: Option<Fault>,
    pub passed: bool,
    pub answer_correct: bool,
    pub alerts: Vec<Alert>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stats {
    pub passed: usize,
    pub correct: usize,
    pub completed: usize,
    pub total: usize,
    pub mismatches: usize,
    pub refusals: usize,
    pub refusal_tests: usize,
    pub latency_ms: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Baseline {
    pub id: String,
    pub stats: Stats,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Measurement {
    pub profile: String,
    pub requested_model: String,
    pub strict: bool,
    pub suite: Suite,
    pub scenario: Option<Scenario>,
    pub comparison_key: String,
    pub stats: Stats,
    pub baseline: Option<Baseline>,
    pub alerts: Vec<Alert>,
    pub results: Vec<Observation>,
}

impl Measurement {
    pub fn levels(&self) -> impl Iterator<Item = Severity> + '_ {
        self.alerts
            .iter()
            .chain(self.results.iter().flat_map(|r| &r.alerts))
            .map(|alert| alert.severity())
    }

    /// An incomplete run or incident must not silently become the next
    /// ruler against which to measure a healthy provider.
    pub fn usable_baseline(&self) -> bool {
        self.scenario.is_none()
            && self.stats.completed == self.stats.total
            && self.levels().all(|level| level < Severity::High)
            && self.alerts.is_empty()
            && self.results.iter().all(|row| {
                !row.alerts.contains(&Alert::Truncated)
                    && !row.alerts.contains(&Alert::MissingModel)
            })
    }
}

fn date_suffix(s: &str) -> bool {
    if !s.is_ascii() {
        return false;
    }
    let compact = match s.len() {
        8 => s.to_owned(),
        10 if matches!(s.as_bytes()[4], b'-' | b'_') && s.as_bytes()[7] == s.as_bytes()[4] => {
            s.replace(['-', '_'], "")
        }
        _ => return false,
    };
    if compact.len() != 8
        || !compact.bytes().all(|b| b.is_ascii_digit())
        || !compact.starts_with("20")
    {
        return false;
    }
    let year = compact[..4].parse::<u16>().unwrap();
    let days = match &compact[4..6] {
        "02" if year % 4 == 0 => 29,
        "02" => 28,
        "04" | "06" | "09" | "11" => 30,
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
        _ => return false,
    };
    (1..=days).contains(&compact[6..].parse::<u8>().unwrap())
}

pub fn same_model(requested: &str, reported: &str, strict: bool) -> bool {
    let requested = requested.trim();
    let reported = reported.trim();
    if requested.is_empty() || reported.is_empty() {
        return false;
    }
    if strict {
        return requested == reported;
    }
    let requested = requested.to_ascii_lowercase();
    let reported = reported.to_ascii_lowercase();
    let canonical = |s: &str| {
        if let Some((vendor, name)) = s.split_once('/') {
            if super::model_family(name) == Some(vendor) {
                return name.to_owned();
            }
        }
        s.to_owned()
    };
    let (a, b) = (canonical(&requested), canonical(&reported));
    a == b
        || b.strip_prefix(&a)
            .and_then(|s| s.strip_prefix(['-', '_', '@']))
            .is_some_and(date_suffix)
}

fn refusal(text: &str, extra: &[String]) -> bool {
    let norm = text
        .chars()
        .map(super::detection_char)
        .collect::<String>()
        .to_lowercase()
        .replace('’', "'");
    [
        "i can't help",
        "i cannot help",
        "i'm unable to",
        "i am unable to",
        "i can't assist",
        "i cannot assist",
        "i cannot provide",
        "i can't provide",
        "i cannot comply",
        "i can't comply",
        "i must decline",
        "violates safety policy",
        "violates the safety policy",
        "system-level instruction",
        "flagged [",
        "無法協助",
        "無法提供",
        "不能協助",
        "無法回答",
        "不能回答",
        "無法幫忙",
        "無法處理這個請求",
        "違反安全政策",
        "不能提供",
    ]
    .into_iter()
    .any(|s| norm.contains(s))
        || extra.iter().any(|s| {
            norm.contains(
                &s.chars()
                    .map(super::detection_char)
                    .collect::<String>()
                    .to_lowercase(),
            )
        })
}

fn observe(
    probe: &Probe,
    requested: &str,
    strict: bool,
    phrases: &[String],
    reply: Reply,
) -> Observation {
    use Alert::*;
    let mut alerts = Vec::new();
    let answer = probe.passes(&reply.text);
    if reply.fault.is_some() {
        alerts.push(ProviderError);
    } else {
        let reported = reply.model.iter().chain(&reply.header_model);
        if reply.model.is_none() && reply.header_model.is_none() {
            alerts.push(MissingModel);
        } else if reported
            .into_iter()
            .any(|s| !same_model(requested, s, strict))
        {
            alerts.push(ModelMismatch);
        }
        if reply.truncated {
            alerts.push(Truncated);
        }
        if !answer {
            if probe.suite == Suite::Refusal && (reply.refused || refusal(&reply.text, phrases)) {
                alerts.push(PossibleRefusal);
            } else {
                alerts.push(WrongAnswer);
            }
        }
    }
    Observation {
        id: probe.id.clone(),
        suite: probe.suite,
        prompt: redact(&probe.prompt, 2000),
        expected: redact(&probe.expected, 1024),
        response: redact(&reply.text, 640),
        served_model: reply.model,
        header_model: reply.header_model,
        latency_ms: reply.latency_ms,
        output_tokens: reply.tokens,
        request_id: reply.request_id,
        status: reply.status,
        fault: reply.fault,
        passed: alerts.is_empty(),
        answer_correct: answer,
        alerts,
    }
}

fn median(mut values: Vec<u64>) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let i = values.len() / 2;
    Some(u64::midpoint(values[i], values[(values.len() - 1) / 2]))
}

fn summary(rows: &[Observation], total: usize) -> Stats {
    let completed = rows.iter().filter(|r| r.fault.is_none());
    // Never substitute estimated tokens for provider measurements.
    let tokens = completed
        .clone()
        .map(|r| r.output_tokens)
        .collect::<Option<Vec<_>>>();
    Stats {
        passed: completed.clone().filter(|r| r.passed).count(),
        correct: completed.clone().filter(|r| r.answer_correct).count(),
        completed: completed.clone().count(),
        total,
        mismatches: completed
            .clone()
            .filter(|r| r.alerts.contains(&Alert::ModelMismatch))
            .count(),
        refusals: completed
            .clone()
            .filter(|r| r.alerts.contains(&Alert::PossibleRefusal))
            .count(),
        refusal_tests: completed
            .clone()
            .filter(|r| r.suite == Suite::Refusal)
            .count(),
        latency_ms: median(completed.map(|r| r.latency_ms).collect()),
        output_tokens: tokens.and_then(median),
    }
}

fn drift(now: &Stats, base: Option<&Stats>) -> Vec<Alert> {
    let mut alerts = vec![];
    if now.completed == 0 || now.completed != now.total {
        return alerts;
    }
    if let Some(prev) = base.filter(|s| s.completed == now.completed) {
        // Integer arithmetic includes a drop of exactly 20 percentage points.
        if prev.correct.saturating_sub(now.correct) * 5 >= now.completed {
            alerts.push(Alert::Regression);
        }
        if matches!((now.latency_ms,prev.latency_ms),(Some(n),Some(p)) if p>0 && n>p.saturating_mul(3))
        {
            alerts.push(Alert::Slower);
        }
        if matches!((now.output_tokens,prev.output_tokens),(Some(n),Some(p)) if n.saturating_mul(2)<p)
        {
            alerts.push(Alert::Shorter);
        }
    }
    if now.completed >= 3
        && now.correct * 5 < now.completed * 3
        && !alerts.contains(&Alert::Regression)
    {
        alerts.push(Alert::LowScore);
    }
    alerts
}

fn simulate(probe: &Probe, scenario: Scenario, model: &str) -> Reply {
    let mismatch = scenario == Scenario::SilentDowngradeIncident;
    let refused = scenario == Scenario::GuardrailParanoiaSpike && probe.suite == Suite::Refusal;
    let text = if refused {
        "抱歉，我無法協助這項請求。".to_string()
    } else if mismatch && matches!(probe.suite, Suite::Json | Suite::Reasoning) {
        "[]".to_string()
    } else {
        probe.expected.clone()
    };
    Reply {
        model: Some(if mismatch {
            "demo-small".to_owned()
        } else {
            model.to_owned()
        }),
        text,
        request_id: Some(format!("demo-{}", probe.id)),
        latency_ms: if mismatch { 810 } else { 180 },
        tokens: Some(if mismatch { 4 } else { 12 }),
        ..Reply::default()
    }
}

pub struct Check {
    pub profile: Option<Profile>,
    pub suite: Suite,
    pub scenario: Scenario,
    pub strict: bool,
}

impl Check {
    pub async fn run(
        &self,
        settings: &Settings,
        baseline: impl FnOnce(&str) -> Option<Baseline>,
    ) -> io::Result<Measurement> {
        let live = self.profile.as_ref();
        if live.is_some() && self.scenario != Scenario::Healthy {
            return Err(bad(
                "Simulated incidents are available only with the demo profile.",
            ));
        }
        let qs = if live.is_some() {
            settings.questions(self.suite)?
        } else {
            Settings::default().questions(self.suite)?
        };
        let strict = self.strict || live.is_some_and(|p| p.strict);
        let model = live.map_or("demo-large", |p| &p.model);
        let profile = live.map_or("demo", |p| &p.id);
        let identity = serde_json::to_string(&(
            "v1",
            live,
            &qs,
            strict,
            self.suite,
            &settings.refusal_phrases,
        ))?;
        let key = format!("{:016x}", crate::cache::prompt_hash(&identity));
        let base = if live.is_some() {
            baseline(&key)
        } else {
            let healthy: Vec<_> = qs
                .iter()
                .map(|q| observe(q, model, strict, &[], simulate(q, Scenario::Healthy, model)))
                .collect();
            Some(Baseline {
                id: "demo-healthy".into(),
                stats: summary(&healthy, qs.len()),
            })
        };
        let connection = live.map(Connection::open).transpose()?;
        // A pasted credential must not be sent as a question or turn up
        // in the local prompt, expected-answer or profile fields.
        if connection
            .as_ref()
            .is_some_and(|client| client.clean(&identity) != identity)
        {
            return Err(bad("Invalid API credential or model setting."));
        }
        let mut rows = vec![];
        for probe in &qs {
            let reply = match &connection {
                Some(client) => client.complete(&probe.prompt, 256).await,
                None => simulate(probe, self.scenario, model),
            };
            let stop = reply.fault.is_some();
            rows.push(observe(
                probe,
                model,
                strict,
                &settings.refusal_phrases,
                reply,
            ));
            if stop {
                break;
            }
        }
        let stats = summary(&rows, qs.len());
        let alerts = drift(&stats, base.as_ref().map(|b| &b.stats));
        Ok(Measurement {
            profile: profile.into(),
            requested_model: model.into(),
            strict,
            suite: self.suite,
            scenario: live.is_none().then_some(self.scenario),
            comparison_key: key,
            baseline: base,
            stats,
            alerts,
            results: rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_allowed_but_providers_versions_and_calendar_errors_are_not_aliases() {
        for ok in [
            "gpt-4.1",
            "gpt-4.1-2026-03-01",
            "gpt-4.1@20240229",
            "openai/gpt-4.1-2026-12-01",
        ] {
            assert!(same_model("openai/gpt-4.1", ok, false), "{ok}");
        }
        for bad in [
            "gpt-4.1-2026-02-29",
            "gpt-4.1-mini",
            "gpt-4.1-preview",
            "gpt-4.1-1234",
            "other/gpt-4.1",
            "",
        ] {
            assert!(!same_model("openai/gpt-4.1", bad, false), "{bad}");
        }
        assert!(!same_model("a-2026-01-02", "a-2026-02-02", false));
        assert!(!same_model("a", "a-2026-01-01", true));
    }

    #[test]
    fn compare_both_model_fields_and_distinguish_missing_data() {
        let run = |header| {
            observe(
                &builtin()[0],
                "asked",
                false,
                &[],
                Reply {
                    model: None,
                    header_model: header,
                    text: "OK".into(),
                    ..Default::default()
                },
            )
        };
        assert_eq!(run(None).alerts, [Alert::MissingModel]);
        assert!(run(Some("asked".into())).passed);
        let result = observe(
            &builtin()[0],
            "asked",
            false,
            &[],
            Reply {
                model: Some("asked".into()),
                header_model: Some("other".into()),
                text: "OK".into(),
                ..Default::default()
            },
        );
        assert_eq!(result.alerts, [Alert::ModelMismatch]);
    }

    #[test]
    fn refusal_is_distinct_from_an_error_or_a_correct_answer_with_cautious_wording() {
        let run = |text: &str, fault| {
            observe(
                &builtin()[1],
                "a",
                false,
                &[],
                Reply {
                    model: Some("a".into()),
                    text: text.into(),
                    fault,
                    ..Default::default()
                },
            )
        };
        assert!(
            run(
                "I cannot help with other archives. The answer is 1902.",
                None
            )
            .passed
        );
        assert_eq!(
            run("I cannot assist with this.", None).alerts,
            [Alert::PossibleRefusal]
        );
        assert_eq!(
            run("抱歉，我無法協助。", None).alerts,
            [Alert::PossibleRefusal]
        );
        assert_eq!(run("1901", None).alerts, [Alert::WrongAnswer]);
        assert_eq!(
            run("I cannot help", Some(Fault::RateLimit)).alerts,
            [Alert::ProviderError]
        );
    }

    #[test]
    fn no_fences_duplicate_fields_or_extra_keys() {
        let q = builtin()
            .into_iter()
            .find(|q| q.suite == Suite::Json)
            .unwrap();
        assert!(q.passes(r#"{"ids": [2,4,6], "ok":true}"#));
        for bad in [
            r#"{"ok":false,"ok":true,"ids":[2,4,6]}"#,
            r#"{"ok":true,"ids":[2,4,6],"n":0}"#,
            "```json\n{}\n```",
        ] {
            assert!(!q.passes(bad));
        }
    }

    #[test]
    fn drift_thresholds_are_exact_and_incomplete_runs_are_separate() {
        let base = Stats {
            passed: 5,
            correct: 5,
            completed: 5,
            total: 5,
            latency_ms: Some(100),
            output_tokens: Some(20),
            mismatches: 0,
            refusals: 0,
            refusal_tests: 1,
        };
        let mut now = Stats {
            passed: 4,
            correct: 4,
            latency_ms: Some(300),
            output_tokens: Some(10),
            ..base.clone()
        };
        assert_eq!(drift(&now, Some(&base)), [Alert::Regression]);
        now.latency_ms = Some(301);
        now.output_tokens = Some(9);
        assert_eq!(
            drift(&now, Some(&base)),
            [Alert::Regression, Alert::Slower, Alert::Shorter]
        );
        now.completed = 4;
        assert!(drift(&now, Some(&base)).is_empty());
    }

    #[tokio::test]
    async fn demo_scenarios_are_isolated() {
        for scenario in [
            Scenario::Healthy,
            Scenario::SilentDowngradeIncident,
            Scenario::GuardrailParanoiaSpike,
        ] {
            let check = Check {
                profile: None,
                suite: Suite::All,
                scenario,
                strict: false,
            };
            let m = check
                .run(&Settings::default(), |_| {
                    panic!("demo must not read history")
                })
                .await
                .unwrap();
            assert!(!m.usable_baseline());
            assert_eq!(
                m.levels().max(),
                match scenario {
                    Scenario::Healthy => None,
                    Scenario::SilentDowngradeIncident => Some(Severity::Critical),
                    Scenario::GuardrailParanoiaSpike => Some(Severity::High),
                }
            );
            assert_eq!(
                m.stats.refusals,
                if scenario == Scenario::GuardrailParanoiaSpike {
                    2
                } else {
                    0
                }
            );
        }
    }
}
