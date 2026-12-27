// Aixlarity — Output rendering
//
// All output structs derive Serialize for clean JSON output via serde_json.
// This replaces the previous hand-written JsonValue builder (400+ lines → ~120).

use std::path::PathBuf;

use crate::agent::{AgentEvent, AgentRunResult, TokenUsage, ToolInvocationRecord};
use crate::commands::CustomCommand;
use crate::config::display_path;
use crate::local_format;
use crate::locale::{chinese, label as fixed, text as tr};
use crate::prompt::{PromptAssembly, PromptAttachment};
use crate::providers::{ProviderProfile, ProviderSource};
use crate::session::{CheckpointRecord, SessionListEntry, SessionRecord};
use crate::skills::SkillDefinition;
use serde::Serialize;

// ---------------------------------------------------------------------------
// AppOutput — the single type returned by every App::handle() method
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct AppOutput {
    lines: Vec<String>,
    json_value: serde_json::Value,
    jsonl_values: Vec<serde_json::Value>,
}

impl AppOutput {
    pub fn new<T: Serialize>(lines: Vec<String>, data: &T) -> Self {
        let json_value = serde_json::to_value(data).unwrap_or(serde_json::Value::Null);
        Self {
            lines,
            json_value: json_value.clone(),
            jsonl_values: vec![json_value],
        }
    }

    pub fn new_with_jsonl<T: Serialize>(
        lines: Vec<String>,
        data: &T,
        jsonl_values: Vec<serde_json::Value>,
    ) -> Self {
        Self {
            lines,
            json_value: serde_json::to_value(data).unwrap_or(serde_json::Value::Null),
            jsonl_values,
        }
    }

    pub fn render(&self) -> String {
        self.lines.join("\n")
    }

    pub fn render_json(&self) -> String {
        serde_json::to_string(&self.json_value).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn render_jsonl(&self) -> String {
        self.jsonl_values
            .iter()
            .map(|value| serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// ---------------------------------------------------------------------------
// Serializable view structs (replace hand-built JsonValue trees)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub(crate) struct OverviewJson {
    pub app: String,
    pub workspace: String,
    pub detected_by: String,
    pub trust: String,
    pub current_provider: ProviderJson,
    pub default_sandbox: String,
    pub counts: CountsJson,
}

#[derive(Serialize)]
pub(crate) struct CountsJson {
    pub providers: usize,
    pub instructions: usize,
    pub commands: usize,
    pub skills: usize,
    pub sessions: usize,
}

#[derive(Serialize, Clone)]
pub struct ProviderJson {
    pub id: String,
    pub label: String,
    pub family: String,
    pub protocol: String,
    pub model: String,
    pub api_base: String,
    pub api_key_env: String,
    pub best_for: String,
    pub supports_multimodal: bool,
    pub supports_grounding: bool,
    pub source: String,
    pub source_kind: String,
    pub scope: String,
    pub strengths: Vec<String>,
}

impl From<&ProviderProfile> for ProviderJson {
    fn from(p: &ProviderProfile) -> Self {
        Self {
            id: p.id.clone(),
            label: p.label.clone(),
            family: p.family.as_str().to_string(),
            protocol: p.protocol.as_str().to_string(),
            model: p.model.clone(),
            api_base: p.api_base.clone(),
            api_key_env: p.api_key_env.clone(),
            best_for: p.best_for.clone(),
            supports_multimodal: p.supports_multimodal,
            supports_grounding: p.supports_grounding,
            source: p.source.label(),
            source_kind: p.source.kind().to_string(),
            scope: p.source.scope().to_string(),
            strengths: p.strengths.clone(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct ProviderListJson {
    pub current: ProviderJson,
    pub active_global: Option<String>,
    pub active_workspace: Option<String>,
    pub providers: Vec<ProviderJson>,
}

#[derive(Serialize)]
pub(crate) struct ProviderDetailJson {
    pub provider: ProviderJson,
    pub active_global: Option<String>,
    pub active_workspace: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct ProviderDoctorJson {
    pub profile: ProviderJson,
    pub active_scope: String,
    pub api_key_present: bool,
    pub masked_api_key: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct ProviderModelsJson {
    pub id: String,
    pub models: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct TrustStatusJson {
    pub path: String,
    pub status: String,
    pub matched_rule: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct TrustSetJson {
    pub path: String,
    pub rule: String,
}

#[derive(Serialize)]
pub(crate) struct ReloadJson {
    pub workspace: String,
    pub trust: String,
    pub commands: usize,
    pub skills: usize,
}

#[derive(Serialize)]
pub(crate) struct CatalogListJson {
    pub workspace: String,
    pub trust: String,
    pub commands: Vec<CatalogCommandJson>,
    pub skills: Vec<CatalogSkillJson>,
}

#[derive(Serialize)]
pub(crate) struct CatalogCommandJson {
    pub name: String,
    pub description: String,
    pub source_path: String,
}

impl From<&CustomCommand> for CatalogCommandJson {
    fn from(command: &CustomCommand) -> Self {
        Self {
            name: command.name.clone(),
            description: command.description.clone(),
            source_path: display_path(&command.source_path),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct CatalogSkillJson {
    pub name: String,
    pub summary: String,
    pub source_path: String,
}

impl From<&SkillDefinition> for CatalogSkillJson {
    fn from(skill: &SkillDefinition) -> Self {
        Self {
            name: skill.name.clone(),
            summary: skill.summary.clone(),
            source_path: display_path(&skill.source_path),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct CheckpointListJson {
    pub checkpoints: Vec<CheckpointEntryJson>,
}

#[derive(Serialize)]
pub(crate) struct CheckpointEntryJson {
    pub file_name: String,
    pub summary: String,
}

impl From<&CheckpointRecord> for CheckpointEntryJson {
    fn from(c: &CheckpointRecord) -> Self {
        Self {
            file_name: c.file_name.clone(),
            summary: c.summary.clone(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct SessionListJson {
    pub sessions: Vec<SessionEntryJson>,
}

#[derive(Serialize)]
pub(crate) struct SessionEntryJson {
    pub id: String,
    pub parent_id: Option<String>,
    pub workspace: String,
    pub created_at_secs: u64,
    pub updated_at_secs: u64,
    pub turn_count: usize,
    pub latest_provider_id: String,
    pub latest_summary: String,
}

impl From<&SessionListEntry> for SessionEntryJson {
    fn from(s: &SessionListEntry) -> Self {
        Self {
            id: s.id.clone(),
            parent_id: s.parent_id.clone(),
            workspace: display_path(&s.workspace_root),
            created_at_secs: s.created_at_secs,
            updated_at_secs: s.updated_at_secs,
            turn_count: s.turn_count,
            latest_provider_id: s.latest_provider_id.clone(),
            latest_summary: s.latest_summary.clone(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct ExecJson {
    pub mode: String,
    pub workspace: String,
    pub provider: ProviderJson,
    pub sandbox: String,
    pub trust: String,
    pub active_command: Option<String>,
    pub active_skill: Option<String>,
    pub attachments: Vec<AttachmentJson>,
    pub pending_shell_commands: Vec<String>,
    /// Truncated preview of the assembled prompt — the full prompt is NOT sent
    /// to JSON consumers to keep each execution record small.
    pub prompt: String,
    pub checkpoint_path: Option<String>,
    pub source_session: Option<SessionSourceJson>,
    pub persisted_session: Option<PersistedSessionJson>,
    pub events: Vec<AgentEvent>,
    pub result: Option<ExecResultJson>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum AttachmentJson {
    FileText {
        path: String,
        preview: String,
    },
    DirectoryListing {
        path: String,
        entries: Vec<String>,
    },
    BinaryReference {
        path: String,
        media_type: &'static str,
    },
}

impl From<&PromptAttachment> for AttachmentJson {
    fn from(value: &PromptAttachment) -> Self {
        match value {
            PromptAttachment::FileText { path, preview } => Self::FileText {
                path: display_path(path),
                preview: preview.clone(),
            },
            PromptAttachment::DirectoryListing { path, entries } => Self::DirectoryListing {
                path: display_path(path),
                entries: entries.clone(),
            },
            PromptAttachment::BinaryReference { path, media_type } => Self::BinaryReference {
                path: display_path(path),
                media_type,
            },
        }
    }
}

#[derive(Serialize)]
pub(crate) struct SessionSourceJson {
    pub mode: String,
    pub id: String,
}

#[derive(Serialize)]
pub(crate) struct PersistedSessionJson {
    pub action: String,
    pub id: String,
    pub turn_count: usize,
}

#[derive(Serialize)]
pub(crate) struct ExecResultJson {
    pub final_response: String,
    pub turns_used: usize,
    pub message_count: usize,
    pub tool_invocation_count: usize,
    /// Lightweight summaries only — full arguments/results are stripped to
    /// prevent multi-MB payloads from accumulating in long-running clients.
    pub tool_invocations: Vec<ToolInvocationJson>,
    pub token_usage: TokenUsage,
    // NOTE: events are NOT duplicated here — they already exist at ExecJson.events.
    // The previous duplication was a major memory leak source.
}

#[derive(Serialize)]
pub(crate) struct ToolInvocationJson {
    pub turn: usize,
    pub tool_name: String,
    /// Compact summary of tool arguments — full values stripped to save memory.
    pub arguments_summary: String,
    /// Compact summary of tool result — full values stripped to save memory.
    pub result_summary: String,
}

impl From<&ToolInvocationRecord> for ToolInvocationJson {
    fn from(value: &ToolInvocationRecord) -> Self {
        let args_str = serde_json::to_string(&value.arguments).unwrap_or_default();
        let result_str = serde_json::to_string(&value.result).unwrap_or_default();
        Self {
            turn: value.turn,
            tool_name: value.tool_name.clone(),
            arguments_summary: truncate_text(&args_str, 200),
            result_summary: truncate_text(&result_str, 200),
        }
    }
}

// ---------------------------------------------------------------------------
// Helper functions
// ---------------------------------------------------------------------------

pub(crate) fn render_exec_output(
    assembly: &PromptAssembly,
    checkpoint_path: Option<PathBuf>,
    source_session: Option<(String, String)>,
    persisted_session: Option<(String, SessionRecord)>,
    execution_events: &[AgentEvent],
    print_prompt: bool,
    agent_result: Option<&AgentRunResult>,
) -> AppOutput {
    let mut lines = vec![
        if agent_result.is_some() {
            tr("執行結果", "Execution result").to_string()
        } else {
            tr("執行計畫", "Execution plan").to_string()
        },
        local_format!(
            "工作區：{}",
            "Workspace: {}",
            display_path(&assembly.workspace_root)
        ),
        local_format!(
            "服務商：{}（{}）",
            "Provider: {} ({})",
            assembly.provider.id,
            assembly.provider.label
        ),
        local_format!("沙箱：{}", "Sandbox: {}", fixed(assembly.sandbox.as_str())),
        local_format!("信任狀態：{}", "Trust: {}", fixed(&assembly.trust_label)),
    ];
    if !assembly.attachments.is_empty() {
        lines.push(local_format!(
            "附件數：{}",
            "Attachments: {}",
            assembly.attachments.len()
        ));
    }
    if !assembly.pending_shell_commands.is_empty() {
        lines.push(local_format!(
            "待執行的終端機指令：{}",
            "Pending shell commands: {}",
            assembly.pending_shell_commands.len()
        ));
    }

    if let Some((mode, session_id)) = &source_session {
        lines.push(local_format!(
            "工作階段來源：{}（{}）",
            "Session source: {} ({})",
            session_id,
            fixed(mode)
        ));
    }
    if let Some(path) = &checkpoint_path {
        lines.push(local_format!(
            "已儲存檢查點：{}",
            "Checkpoint saved: {}",
            display_path(path)
        ));
    }
    if let Some((action, record)) = &persisted_session {
        lines.push(local_format!(
            "工作階段{}：{}（{} 回合）",
            "Session {}: {} ({} turns)",
            fixed(action),
            record.id,
            record.turn_count()
        ));
    }
    if print_prompt {
        lines.push(String::new());
        lines.push(tr("提示詞預覽", "Prompt preview").to_string());
        lines.push(assembly.final_prompt.clone());
    }
    if let Some(result) = agent_result {
        lines.push(String::new());
        lines.push(tr("助理回覆", "Assistant response").to_string());
        if result.final_response.trim().is_empty() {
            lines.push(tr("（沒有回覆內容）", "(empty response)").to_string());
        } else {
            lines.push(result.final_response.clone());
        }
        lines.push(String::new());
        lines.push(local_format!(
            "執行摘要：{} 回合，呼叫工具 {} 次。共使用 {} 個 token，呼叫 API {} 次",
            "Runtime summary: {} turns, {} tool calls, {} total tokens across {} API calls",
            result.turns_used,
            result.tool_invocations.len(),
            result.token_usage.total_tokens,
            result.token_usage.api_calls
        ));
    }

    let json_data = ExecJson {
        mode: if agent_result.is_some() {
            "live".to_string()
        } else {
            "plan".to_string()
        },
        workspace: display_path(&assembly.workspace_root),
        provider: ProviderJson::from(&assembly.provider),
        sandbox: assembly.sandbox.as_str().to_string(),
        trust: assembly.trust_label.clone(),
        active_command: assembly.active_command.clone(),
        active_skill: assembly.active_skill.clone(),
        attachments: assembly
            .attachments
            .iter()
            .map(AttachmentJson::from)
            .collect(),
        pending_shell_commands: assembly.pending_shell_commands.clone(),
        // Send only a truncated preview of the prompt to prevent 400-500KB
        // payloads from accumulating across many execution records.
        prompt: truncate_text(&assembly.final_prompt, 500),
        checkpoint_path: checkpoint_path.as_ref().map(|path| display_path(path)),
        source_session: source_session.as_ref().map(|(mode, id)| SessionSourceJson {
            mode: mode.clone(),
            id: id.clone(),
        }),
        persisted_session: persisted_session.as_ref().map(|(action, record)| {
            PersistedSessionJson {
                action: action.clone(),
                id: record.id.clone(),
                turn_count: record.turn_count(),
            }
        }),
        events: execution_events
            .iter()
            .map(|e| {
                let mut ev = e.clone();
                match &mut ev {
                    AgentEvent::ExecutionPrepared { prompt, .. } => {
                        *prompt = truncate_text(prompt, 500);
                    }
                    AgentEvent::ToolCallRequested { arguments, .. } => {
                        *arguments = serde_json::Value::String(truncate_text(
                            &serde_json::to_string(&*arguments).unwrap_or_default(),
                            500,
                        ));
                    }
                    AgentEvent::ToolCallCompleted {
                        result,
                        attachments,
                        ..
                    } => {
                        *result = serde_json::Value::String(truncate_text(
                            &serde_json::to_string(&*result).unwrap_or_default(),
                            500,
                        ));
                        *attachments = None;
                    }
                    _ => {}
                }
                ev
            })
            .collect(),
        result: agent_result.map(|result| ExecResultJson {
            final_response: result.final_response.clone(),
            turns_used: result.turns_used,
            message_count: result.messages.len(),
            tool_invocation_count: result.tool_invocations.len(),
            tool_invocations: result
                .tool_invocations
                .iter()
                .map(ToolInvocationJson::from)
                .collect(),
            token_usage: result.token_usage.clone(),
        }),
    };

    let jsonl_values = json_data
        .events
        .iter()
        .map(|event| serde_json::to_value(event).unwrap_or(serde_json::Value::Null))
        .collect();

    AppOutput::new_with_jsonl(lines, &json_data, jsonl_values)
}

// Custom provider descriptions are user data, even if they match a built-in.
fn builtin_strength(description: &str) -> &str {
    match description {
        "Great default for coding-agent workflows" => "適合日常的程式開發任務",
        "Natural fit for AGENTS.md-style repository instructions" => {
            "適合採用 AGENTS.md 等儲存庫指示檔的專案"
        }
        "Strong foundation for edit-and-verify loops" => "適合反覆修改程式碼並驗證結果",
        "Large context for repo-wide prompt assembly" => "可將儲存庫內多個檔案的內容組合成提示詞",
        "Strong multimodal support" => "支援多模態輸入",
        "Grounding-friendly design" => "適合依據外部資料產生回覆",
        "Very strong code review quality" => "適合審查程式碼",
        "Pairs well with reusable skill packs" => "可搭配重複使用的技能套件",
        "Good at long-form reasoning across files" => "適合分析跨檔案的複雜問題",
        "Keeps Claude Code's own permission checks on" => "保留 Claude Code 的權限檢查",
        "Resumes the exact conversation of each session" => "可接續各工作階段原本的對話",
        "Always runs inside a Codex sandbox" => "一律在 Codex 沙箱內執行",
        "Keeps Gemini CLI's own approval mode on" => "保留 Gemini CLI 的核准模式",
        "Compatible with OPENAI_* and CODEANY_* environment variables" => {
            "相容於 OPENAI_* 和 CODEANY_* 環境變數"
        }
        "Helpful for headless scripting and provider swaps" => {
            "適合在沒有圖形介面的環境執行指令碼及切換服務商"
        }
        "Picks up common Gemini environment variables automatically" => {
            "自動讀取常用的 Gemini 環境變數"
        }
        "Good fit for large prompt assemblies and multimodal review" => {
            "適合組合長篇提示詞及審查多模態內容"
        }
        "Picks up common Anthropic environment variables automatically" => {
            "自動讀取常用的 Anthropic 環境變數"
        }
        "Useful for review-heavy and skill-driven sessions" => {
            "適合需要大量審查和運用技能的工作階段"
        }
        _ => description,
    }
}

pub(crate) fn render_provider_output(
    title: &str,
    provider: &ProviderProfile,
    active_global: Option<&str>,
    active_workspace: Option<&str>,
) -> AppOutput {
    let mut lines = vec![
        title.to_string(),
        local_format!("識別碼：{}", "ID: {}", provider.id),
        local_format!("名稱：{}", "Label: {}", provider.label),
        local_format!("模型系列：{}", "Family: {}", provider.family.as_str()),
        local_format!("模型：{}", "Model: {}", provider.model),
        local_format!("API 基底網址：{}", "API base: {}", provider.api_base),
    ];
    if !provider.strengths.is_empty() {
        for s in &provider.strengths {
            let description = if chinese()
                && matches!(
                    provider.source,
                    ProviderSource::BuiltIn | ProviderSource::Environment
                ) {
                builtin_strength(s)
            } else {
                s
            };
            lines.push(format!("  - {description}"));
        }
    }

    let json = ProviderDetailJson {
        provider: ProviderJson::from(provider),
        active_global: active_global.map(|s| s.to_string()),
        active_workspace: active_workspace.map(|s| s.to_string()),
    };

    AppOutput::new(lines, &json)
}

pub(crate) fn truncate_text(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    let mut out: String = value.chars().take(limit.saturating_sub(3)).collect();
    out.push_str("...");
    out
}
