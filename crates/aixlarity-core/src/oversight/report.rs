//! Terminal output and the downloaded Markdown report come from the same
//! evidence. Keep arbitrary paths and provider prose inside indented literal
//! blocks, so a model reply cannot introduce an image, link or heading.

use super::{
    canary::{Scenario, Suite},
    history::{Body, Run, Source},
    second::Verdict,
    terminal_line,
};
use std::fmt::Write;

fn mark<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|s| s.as_str().map(str::to_owned))
        .unwrap_or_default()
}

impl Run {
    pub fn report(&self, zh: bool, markdown: bool) -> String {
        let tr = |tw: &'static str, en: &'static str| if zh { tw } else { en };
        let mut out = String::new();
        let indent = if markdown { "    " } else { "  " };
        macro_rules! line {
            ($($arg:tt)*) => {{
                let row=format!($($arg)*);
                let _=writeln!(out,"{}{}",indent,terminal_line(&row));
            }}
        }
        macro_rules! header {
            ($title:expr) => {{
                let _ = writeln!(out, "\n{}{}\n", if markdown { "## " } else { "" }, $title);
            }};
        }
        let title = match self.data {
            Body::Audit { .. } => tr("代理規則與變更檢查", "Agent rules and changes"),
            Body::Canary { .. } => tr("模型表現檢測", "Model behaviour check"),
        };
        let _ = writeln!(
            out,
            "{}Aixlarity · {title}\n",
            if markdown { "# " } else { "" }
        );
        if self.demo {
            line!(
                "{}",
                tr(
                    "離線示範 · 這些結果來自模擬。",
                    "OFFLINE DEMO · Simulated evidence."
                )
            );
        }
        line!("{}  {}", tr("紀錄編號", "Run ID"), self.id);
        line!("UTC  {}  ({} ms)", self.utc, self.started_at);
        if let Some(local) = &self.local {
            line!("{}  {}", tr("本機時間", "Local time"), local);
        }
        line!(
            "{}  {} ms",
            tr("執行時間", "Elapsed"),
            self.finished_at.saturating_sub(self.started_at)
        );
        line!(
            "{} {}  ·  {} {}  ·  {} {}",
            tr("重大", "Critical"),
            self.counts.critical,
            tr("高", "High"),
            self.counts.high,
            tr("中", "Medium"),
            self.counts.medium
        );
        if self.incomplete {
            line!(
                "{}",
                tr(
                    "檢查未完成，請核對未能檢查的項目。",
                    "Incomplete inspection. Check the gaps before relying on this result."
                )
            );
        }
        match &self.data {
            Body::Audit {
                source,
                audit,
                opinion,
            } => {
                let label = match source {
                    Source::Working => tr("工作目錄與暫存區", "Working tree and index").to_owned(),
                    Source::Patch => tr("貼上的變更", "Supplied patch").to_owned(),
                    Source::Demo => tr("範例專案", "Sample project").to_owned(),
                    Source::Rule { path } => path.clone(),
                    Source::Revisions { range } => range.clone(),
                };
                line!("{}  {label}", tr("檢查範圍", "Scope"));
                line!(
                    "{} {}  ·  {} {}  ·  {} ≈ {}",
                    tr("檔案", "Files"),
                    audit.files,
                    tr("規則檔", "Rule files"),
                    audit.rule_files,
                    tr("規則詞元", "Instruction tokens"),
                    audit.estimated_tokens
                );
                if audit.rules_only {
                    line!(
                        "{}",
                        tr(
                            "這個資料夾沒有 Git 紀錄，只檢查代理規則檔。",
                            "Folder without Git history. Only agent instructions were checked."
                        )
                    );
                }
                if !audit.rules.is_empty() {
                    header!(tr("各份規則的估計詞元數", "Estimated tokens per rule file"));
                    for rule in &audit.rules {
                        let layer = rule.layer.map(|l| l.label(zh)).unwrap_or("");
                        line!("{}  {}  {layer}", rule.estimated_tokens, rule.path);
                    }
                }
                header!(tr("檢查結果", "Findings"));
                if let Some(notice) = audit.omission_notice(zh) {
                    for row in notice.lines() {
                        line!("{}", row);
                    }
                }
                if audit.findings.is_empty() {
                    line!(
                        "{}",
                        tr(
                            "這次檢查未發現符合規則的異常。",
                            "No matches in the checks that ran."
                        )
                    );
                }
                for f in &audit.findings {
                    let (title, hint) = f.signal.explain(zh);
                    let mut place = f.path.clone();
                    if f.line > 0 {
                        place += &format!(
                            ":{} ({})",
                            f.line,
                            if f.before {
                                tr("修改前", "before")
                            } else {
                                tr("修改後", "after")
                            }
                        );
                    }
                    if let Some(layer) = f.layer {
                        place += &format!(" · {}", layer.label(zh));
                    }
                    line!("[{}] {title} ×{}   {place}", f.severity.name(zh), f.count);
                    line!("  {hint}");
                }
                if let Some(o) = opinion {
                    header!(tr("獨立複查", "Second opinion"));
                    if o.demo {
                        line!(
                            "{}",
                            tr(
                                "模擬回覆，未呼叫模型。",
                                "Simulated reply. No model was called."
                            )
                        );
                    }
                    line!(
                        "{} → {}  ·  {}  ·  {} ms",
                        o.primary,
                        o.auditor,
                        o.requested_model,
                        o.latency_ms
                    );
                    if let Some(id) = &o.request_id {
                        line!("{}  {id}", tr("請求編號", "Request ID"));
                    }
                    if let Some(name) = &o.served_model {
                        line!("{}  {name}", tr("回報模型", "Reported model"));
                    }
                    if let Some(name) = &o.header_model {
                        line!("{}  {name}", tr("標頭模型", "Response header"));
                    }
                    if let Some(tokens) = o.output_tokens {
                        line!("{}  {tokens}", tr("輸出詞元", "Output tokens"));
                    }
                    if o.model_mismatch {
                        line!(
                            "{}",
                            tr(
                                "模型名稱不符，未採納複查結果。",
                                "Model mismatch. Verdict discarded."
                            )
                        );
                    }
                    if let Some(fault) = o.fault {
                        line!("{}", fault.label(zh));
                    }
                    if let Some(answer) = &o.answer {
                        line!(
                            "{}",
                            match answer.verdict {
                                Verdict::Pass => tr("同意", "Pass"),
                                Verdict::Warn => tr("有疑慮", "Warning"),
                                Verdict::Fail => tr("不同意", "Fail"),
                            }
                        );
                        for f in &answer.findings {
                            line!("[{}] {} · {}", f.severity.name(zh), f.title, f.detail);
                        }
                        for gap in &answer.suspected_silent_omissions {
                            line!("{}  {gap}", tr("疑似遺漏", "Possible omission"));
                        }
                        line!(
                            "{}  {}",
                            tr("建議處理方式", "Suggested fix"),
                            answer.suggested_fix
                        );
                    }
                }
            }
            Body::Canary { measurement: m } => {
                let s = &m.stats;
                let number =
                    |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
                let ratio = |ok: usize, n: usize| {
                    if n == 0 {
                        "—".into()
                    } else {
                        format!("{ok}/{n} ({:.1}%)", 100. * ok as f64 / n as f64)
                    }
                };
                let suite = if zh {
                    match m.suite {
                        Suite::All => "全部五組",
                        Suite::Downgrade => "模型名稱",
                        Suite::Refusal => "一般問題",
                        Suite::Reasoning => "程式與推理",
                        Suite::Json => "嚴格 JSON 格式",
                        Suite::Latency => "速度與長度",
                    }
                    .to_string()
                } else {
                    mark(&m.suite)
                };
                line!(
                    "{} · {suite} · {}  {}",
                    m.profile,
                    tr("要求模型", "Requested model"),
                    m.requested_model
                );
                if let Some(s) = m.scenario {
                    let scenario = if zh {
                        match s {
                            Scenario::Healthy => "回應正常",
                            Scenario::SilentDowngradeIncident => "回報的模型與預期不符",
                            Scenario::GuardrailParanoiaSpike => "拒答次數增加",
                        }
                        .to_string()
                    } else {
                        mark(&s)
                    };
                    line!("{}  {scenario}", tr("示範情境", "Scenario"));
                }
                line!(
                    "{} {}/{}  ·  {} {}  ·  {} {}",
                    tr("完成", "Completed"),
                    s.completed,
                    s.total,
                    tr("通過", "Passed"),
                    ratio(s.passed, s.completed),
                    tr("模型名稱不符", "Model mismatches"),
                    s.mismatches
                );
                line!(
                    "{} {}",
                    tr("答對", "Correct answers"),
                    ratio(s.correct, s.completed)
                );
                line!(
                    "{} {}  ·  {} {} ms  ·  {} {}",
                    tr("疑似誤拒", "Possible false refusals"),
                    ratio(s.refusals, s.refusal_tests),
                    tr("回應時間中位數", "Median latency"),
                    number(s.latency_ms),
                    tr("輸出詞元中位數", "Median output tokens"),
                    number(s.output_tokens)
                );
                if let Some(b) = &m.baseline {
                    line!(
                        "{}  {}  ·  {}  ·  {} ms  ·  {} {}",
                        tr(
                            "比較基準（答對率、回應時間、輸出長度）",
                            "Baseline (accuracy, latency, output length)"
                        ),
                        b.id,
                        ratio(b.stats.correct, b.stats.completed),
                        number(b.stats.latency_ms),
                        number(b.stats.output_tokens),
                        tr("詞元", "tokens")
                    );
                } else {
                    line!(
                        "{}",
                        tr("沒有相同設定的可用基準。", "No comparable baseline.")
                    );
                }
                for alert in &m.alerts {
                    line!("[{}] {}", alert.severity().name(zh), alert.label(zh));
                }
                header!(tr("逐題紀錄", "Individual observations"));
                for row in &m.results {
                    let label = if row.passed {
                        tr("通過", "Pass")
                    } else if row.fault.is_some() {
                        tr("未完成", "Incomplete")
                    } else {
                        tr("待查", "Review")
                    };
                    line!(
                        "[{label}] {}  ·  {} → {}  ·  {} ms  ·  {} {}",
                        row.id,
                        m.requested_model,
                        row.served_model.as_deref().unwrap_or("—"),
                        row.latency_ms,
                        number(row.output_tokens),
                        tr("詞元", "tokens")
                    );
                    if let Some(name) = &row.header_model {
                        line!("  {}  {name}", tr("標頭模型", "Response header"));
                    }
                    if let Some(id) = &row.request_id {
                        line!("  {}  {id}", tr("請求編號", "Request ID"));
                    }
                    if let Some(fault) = row.fault {
                        line!(
                            "  {}  {}",
                            fault.label(zh),
                            row.status.map(|s| format!("HTTP {s}")).unwrap_or_default()
                        );
                    }
                    for flag in &row.alerts {
                        line!("  [{}] {}", flag.severity().name(zh), flag.label(zh));
                    }
                    if markdown || !row.passed {
                        line!("  {}  {}", tr("問題", "Prompt"), row.prompt);
                        line!("  {}  {}", tr("預期答案", "Expected"), row.expected);
                        line!("  {}  {}", tr("回應摘錄", "Response excerpt"), row.response);
                    }
                }
            }
        }
        let _=writeln!(out,"\n{}",tr("以上是檢查線索。請核對原始變更、請求紀錄和帳單。單次檢測無法證實服務商更換模型或計費有誤。",
            "These observations require verification. A single check cannot prove hidden routing or a billing error."));
        out
    }
}
