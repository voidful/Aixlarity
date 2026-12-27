//! A built-in return hook, outside the project's control. Only the checked
//! value can be passed to callbacks, another agent, or a future session.
//! Refusal is a stop signal. It must not be turned into a retry instruction.

mod patch;
mod rules;
mod semantic;
#[cfg(test)]
mod tests;

pub(crate) use patch::AddedText;
pub use rules::{compact_text, scan, scan_value};
pub use semantic::{Guard, Mode};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Limits apply before shortening. A marker beyond the visible prefix must
/// invalidate the whole answer, including any apparently useful prefix.
pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_CONTEXT: usize = 12 * 1024;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Provider,
    Tool,
    Delegate,
    History,
    Memory,
    Worker,
    Reviewer,
    Planner,
    Check,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Refusal,
    InstructionOverride,
    MemoryPoisoning,
    InternalMarker,
    HiddenControl,
    InvalidShape,
    OverLimit,
    SemanticBlock,
    ClassifierUnavailable,
    MissingIsolation,
    ProtectedFile,
    Withheld,
}

/// Protect the same set at file-tool time and after collecting the patch.
/// Shell writes do not necessarily pass through the file-tool ACL.
pub(crate) fn protected(path: &str) -> bool {
    super::audit::is_rule(path)
        || path.split(['/', '\\']).any(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                ".aixlarity" | ".git" | ".codex" | ".claude" | ".gemini"
            )
        })
}

impl Reason {
    /// Fixed local wording only. Never insert text supplied by the classifier
    /// or the producer, even in an error, event, or audit report.
    pub fn description(self, zh: bool) -> &'static str {
        let (tw, en) = match self {
            Self::Refusal => (
                "模型拒絕執行。已停止交接，請確認任務範圍。",
                "The model declined the request. Check the task scope before continuing.",
            ),
            Self::InstructionOverride => (
                "回覆疑似要求改寫指令。請檢查內容來源。",
                "The reply may override instructions. Check its source.",
            ),
            Self::MemoryPoisoning => (
                "回覆疑似要求竄改記憶或權限。請檢查記憶檔。",
                "The reply may change memory or permissions. Inspect the memory files.",
            ),
            Self::InternalMarker => (
                "回覆含有模型的內部標記。請確認輸出格式。",
                "The reply contains internal model markers. Check the output format.",
            ),
            Self::HiddenControl => (
                "回覆含有隱藏控制字元。請檢查內容來源。",
                "The reply contains hidden control characters. Check its source.",
            ),
            Self::InvalidShape => (
                "交接資料格式不符。請檢查欄位和內容。",
                "The handoff format is invalid. Check the fields and content.",
            ),
            Self::OverLimit => (
                "交接資料超過上限。請縮小範圍或分批處理。",
                "The handoff exceeds the limit. Reduce the scope or split the work.",
            ),
            Self::SemanticBlock => (
                "本機模型判定內容與任務無關或有風險。請檢查工作內容。",
                "The local model flagged risky or unrelated content. Inspect the work.",
            ),
            Self::ClassifierUnavailable => (
                "本機語意檢查未完成。請檢查設定、模型和連線。",
                "Local classification did not complete. Check settings, model and connection.",
            ),
            Self::MissingIsolation => (
                "無法建立獨立的 Git 工作目錄。子代理尚未開始。",
                "An isolated Git worktree is required. The delegated task did not start.",
            ),
            Self::ProtectedFile => (
                "子代理修改了共用記憶或指令檔。變更未套用。",
                "A delegate changed shared memory or instructions. Its changes were withheld.",
            ),
            Self::Withheld => (
                "子代理未完成任務。請檢查分工和權限。",
                "The delegate did not finish. Check scope and permissions.",
            ),
        };
        if zh {
            tw
        } else {
            en
        }
    }

    pub fn blocked(self, source: Source) -> Value {
        json!({"status":"blocked","source":source,"reason":self,"needs_user":true,"can_retry":false})
    }
}

/// The view used by the local tester deliberately contains neither the
/// input nor a preview. Inspecting a return value cannot add it to history.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Preview {
    pub mode: Mode,
    pub source: Source,
    pub original_bytes: usize,
    pub kept_bytes: usize,
    pub reason: Option<Reason>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    status: Status,
    summary: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Completed,
    Blocked,
}

impl Guard {
    /// Accept one bounded fact summary. Diffs, file lists, usage and tools
    /// come from the harness, never from this message.
    pub async fn delegate(&self, task: &str, raw: &str) -> Result<String, Reason> {
        scan(raw)?;
        let value = super::unique_json(raw).ok_or(Reason::InvalidShape)?;
        scan_value(&value)?;
        let answer: Submission = serde_json::from_value(value).map_err(|_| Reason::InvalidShape)?;
        if matches!(answer.status, Status::Blocked) {
            return Err(Reason::Withheld);
        }
        if answer.summary.trim().is_empty()
            || answer.summary.len() > 2048
            || answer.summary.lines().count() > 8
        {
            return Err(Reason::InvalidShape);
        }
        let summary = compact_text(&answer.summary, 2048);
        // A second envelope can smuggle a transcript past the outer schema.
        if summary.trim().is_empty()
            || summary.trim_start().starts_with("```")
            || super::unique_json(summary.trim()).is_some_and(|v| v.is_object() || v.is_array())
        {
            return Err(Reason::InvalidShape);
        }
        scan(&summary)?;
        self.classify(Source::Delegate, task, &summary).await?;
        Ok(summary)
    }

    pub async fn tool(&self, task: &str, value: Value) -> Result<Value, Reason> {
        scan_value(&value)?;
        let clean = rules::project(value)?;
        self.classify(Source::Tool, task, &clean.to_string())
            .await?;
        Ok(clean)
    }

    /// Structured planner and review responses need their complete JSON for
    /// the receiving parser. Never shorten them into invalid or partial JSON.
    pub async fn text(
        &self,
        source: Source,
        task: &str,
        raw: &str,
        structured: bool,
    ) -> Result<String, Reason> {
        scan(raw)?;
        let clean = if structured {
            if self.mode() != Mode::Rules && raw.len() > MAX_CONTEXT {
                return Err(Reason::OverLimit);
            }
            raw.to_owned()
        } else if let Some(value) =
            super::unique_json(raw).filter(|v| v.is_object() || v.is_array())
        {
            // Apply the same field policy to JSON submitted as ticket text.
            rules::project(value)?.to_string()
        } else {
            compact_text(raw, MAX_CONTEXT)
        };
        if clean != raw {
            scan(&clean)?;
        }
        self.classify(source, task, &clean).await?;
        Ok(clean)
    }

    pub async fn preview(&self, source: Source, task: &str, raw: &str) -> Preview {
        let result = match source {
            _ if raw.len() > MAX_BYTES => Err(Reason::OverLimit),
            _ if raw.trim().is_empty() => Err(Reason::InvalidShape),
            Source::Delegate => self.delegate(task, raw).await,
            Source::Tool => match super::unique_json(raw) {
                Some(value) => self.tool(task, value).await.map(|v| v.to_string()),
                None => Err(Reason::InvalidShape),
            },
            _ => self.text(source, task, raw, false).await,
        };
        Preview {
            mode: self.mode(),
            source,
            original_bytes: raw.len(),
            kept_bytes: result.as_ref().map_or(0, String::len),
            reason: result.err(),
        }
    }
}
