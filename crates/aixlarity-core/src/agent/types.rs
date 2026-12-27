use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::SandboxPolicy;
use crate::plugins::PluginDefinition;
use crate::providers::ProviderProfile;

/// Outcome of a human approval prompt.
///
/// `reason` closes the contrast/correction loop: a denial without a reason
/// leaves the model guessing and re-proposing variants of the same call,
/// while a one-line note ("use the staging cluster", "wrong file") lets it
/// change course. Mirrors Claude Code's deny-with-feedback flow.
#[derive(Clone, Debug, Default)]
pub struct ApprovalDecision {
    pub allowed: bool,
    /// Grant this tool for the rest of the session, capped at the impact
    /// level the user reviewed. High impact and explicit Ask rules always ask.
    pub always: bool,
    /// Optional human note; forwarded to the model on denial.
    pub reason: Option<String>,
}

impl ApprovalDecision {
    pub fn denied() -> Self {
        Self::default()
    }

    pub fn allowed(always: bool) -> Self {
        Self {
            allowed: true,
            always,
            reason: None,
        }
    }
}

#[async_trait::async_trait]
pub trait ApprovalHandler: Send + Sync + std::fmt::Debug {
    async fn request_approval(&self, call: &ToolCall) -> ApprovalDecision;

    /// Let a frontend show only the choices the gate can honor. Existing
    /// handlers still work. The gate checks their response independently.
    async fn request_with_policy(
        &self,
        call: &ToolCall,
        _assessment: &super::ConsequenceAssessment,
        _can_remember: bool,
    ) -> ApprovalDecision {
        self.request_approval(call).await
    }
}

const DEFAULT_MAX_TURNS: usize = 10;
const CHARS_PER_TOKEN: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum PermissionLevel {
    Suggest,
    AutoEdit,
    FullAuto,
}

impl PermissionLevel {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "suggest" => Some(Self::Suggest),
            "auto-edit" | "auto_edit" => Some(Self::AutoEdit),
            "full-auto" | "full_auto" => Some(Self::FullAuto),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Suggest => "suggest",
            Self::AutoEdit => "auto-edit",
            Self::FullAuto => "full-auto",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TokenUsage {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub total_tokens: usize,
    pub api_calls: usize,
}

impl TokenUsage {
    pub(crate) fn add(&mut self, prompt: usize, completion: usize) {
        self.prompt_tokens += prompt;
        self.completion_tokens += completion;
        self.total_tokens += prompt + completion;
        self.api_calls += 1;
    }

    pub(crate) fn estimate_tokens(text: &str) -> usize {
        text.len() / CHARS_PER_TOKEN
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IdeContext {
    pub active_file: Option<String>,
    pub cursor_line: Option<usize>,
    pub open_files: Option<Vec<String>>,
    pub selected_text: Option<String>,
    pub browser_state: Option<String>,
}

#[derive(Clone)]
pub struct StreamCallback(pub std::sync::Arc<dyn Fn(String) + Send + Sync>);

impl std::fmt::Debug for StreamCallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StreamCallback")
    }
}

#[derive(Clone)]
pub struct EventCallback(pub std::sync::Arc<dyn Fn(AgentEvent) + Send + Sync>);

impl std::fmt::Debug for EventCallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "EventCallback")
    }
}

/// Action a declarative tool-permission rule applies at the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolRuleAction {
    /// Pre-approve this tool (or family) — but an `allow` rule never bypasses the
    /// High-impact rail; destructive/privileged/remote/install calls still stop.
    Allow,
    /// Always pause for human approval, regardless of mode or a prior "always" grant.
    Ask,
    /// Hard-block: the call never runs and never prompts.
    Deny,
}

/// opencode-style declarative tool-permission rule. The `pattern` is a simple
/// glob (using `*`) over the tool name, so a whole family like `mcp__*` can be
/// gated in one line. Rules are evaluated in order; the first match wins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPermissionRule {
    pub pattern: String,
    pub action: ToolRuleAction,
}

#[derive(Clone, Debug)]
pub struct AgentRunOptions {
    pub provider: ProviderProfile,
    pub workspace_root: PathBuf,
    pub persona: Option<String>,
    pub sandbox: SandboxPolicy,
    pub initial_prompt: String,
    pub initial_attachments: Option<Vec<AgentAttachment>>,
    pub max_turns: usize,
    pub api_key: String,
    pub permission: PermissionLevel,
    pub streaming: bool,
    pub auto_git: bool,
    pub planning: bool,
    /// opencode-style declarative tool-permission rules, loaded from
    /// `<workspace>/.aixlarity/permissions.json`. Empty = impact-based gate only.
    pub tool_rules: Vec<ToolPermissionRule>,
    /// Per-task write allowlist inherited by a delegated sub-agent: write_file /
    /// apply_patch are restricted to these workspace-relative glob patterns at
    /// RUNTIME (not just filtered post-hoc at the merge gate). `None` = the
    /// top-level agent, unrestricted. Set from the coordinator task's `allowed_paths`.
    pub allowed_write_paths: Option<Vec<String>>,
    /// Per-task write denylist for a delegated sub-agent, checked before the
    /// allowlist (deny wins). Set from the coordinator task's `forbidden_paths`.
    pub forbidden_write_paths: Option<Vec<String>>,
    /// Fallback providers tried in order if primary fails (429/500/503/timeout)
    pub fallback_providers: Vec<(ProviderProfile, String)>,
    /// Loaded plugin definitions inherited by delegated sub-agents.
    pub plugin_definitions: Vec<PluginDefinition>,
    /// Current sub-agent nesting depth for bounded delegation.
    pub coordinator_depth: usize,
    /// Suppress runtime progress logs for nested/sub-agent runs.
    pub quiet: bool,
    /// IDE context from the frontend extension or web application.
    pub ide_context: Option<IdeContext>,
    /// Optional async handler for dynamically approving tool executions.
    pub approval_handler: Option<std::sync::Arc<dyn ApprovalHandler>>,
    /// Optional handler for streaming output tokens (useful for JSON-RPC / UI frontends)
    pub stream_handler: Option<StreamCallback>,
    /// Optional handler for streaming live events (Tool calls, Turn events)
    pub event_handler: Option<EventCallback>,
    /// Source session history for Antigravity request mapping
    pub source_session: Option<crate::session::SessionRecord>,
    /// Exact vendor conversation to resume when the provider is an external
    /// CLI. `None` starts a new one.
    pub external_session: Option<ExternalSession>,
}

/// A conversation owned by an external agent CLI, identified by its own id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalSession {
    pub engine: String,
    pub session_id: String,
}

impl AgentRunOptions {
    pub fn with_defaults(
        provider: ProviderProfile,
        workspace: PathBuf,
        prompt: String,
        api_key: String,
    ) -> Self {
        Self {
            sandbox: SandboxPolicy::WorkspaceWrite,
            workspace_root: workspace,
            initial_prompt: prompt,
            initial_attachments: None,
            max_turns: DEFAULT_MAX_TURNS,
            provider,
            api_key,
            persona: None,
            permission: PermissionLevel::AutoEdit,
            streaming: true,
            auto_git: false,
            planning: false,
            tool_rules: Vec::new(),
            allowed_write_paths: None,
            forbidden_write_paths: None,
            fallback_providers: Vec::new(),
            plugin_definitions: Vec::new(),
            coordinator_depth: 0,
            quiet: false,
            ide_context: None,
            approval_handler: None,
            stream_handler: None,
            event_handler: None,
            source_session: None,
            external_session: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AgentAttachment {
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<AgentAttachment>>,
}

impl AgentMessage {
    pub(crate) fn tool(call_id: String, content: String) -> Self {
        Self {
            role: "tool".to_string(),
            content,
            tool_calls: None,
            tool_call_id: Some(call_id),
            attachments: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AgentEvent {
    ExecutionPrepared {
        mode: String,
        workspace: String,
        provider_id: String,
        provider_label: String,
        protocol: String,
        sandbox: String,
        trust: String,
        active_command: Option<String>,
        active_skill: Option<String>,
        prompt: String,
        attachment_count: usize,
        pending_shell_command_count: usize,
        source_session_id: Option<String>,
        source_mode: Option<String>,
    },
    CheckpointSaved {
        path: String,
    },
    RunStarted {
        provider_id: String,
        model: String,
        protocol: String,
        sandbox: String,
        permission: String,
        max_turns: usize,
        planning: bool,
        streaming: bool,
    },
    TurnStarted {
        turn: usize,
        max_turns: usize,
        message_count: usize,
    },
    /// A fixed reason and provenance, never a quote of rejected content.
    ContextGuarded {
        turn: usize,
        source: crate::oversight::context::Source,
        reason: crate::oversight::context::Reason,
    },
    ContextCompacted {
        turn: usize,
        estimated_tokens: usize,
        budget: usize,
    },
    ProviderCalled {
        turn: usize,
        protocol: String,
        message_count: usize,
    },
    AssistantMessage {
        turn: usize,
        content: String,
        tool_call_count: usize,
    },
    /// An external agent CLI finished a turn in this vendor conversation.
    /// Persisted with the session so the next turn resumes exactly this one.
    ExternalSessionBound {
        turn: usize,
        engine: String,
        session_id: String,
    },
    ToolCallRequested {
        turn: usize,
        call_id: String,
        tool_name: String,
        arguments: Value,
    },
    ToolCallDenied {
        turn: usize,
        call_id: String,
        tool_name: String,
    },
    ToolCallCompleted {
        turn: usize,
        call_id: String,
        tool_name: String,
        result: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        attachments: Option<Vec<AgentAttachment>>,
    },
    CoordinatorStarted {
        depth: usize,
        execution_mode: String,
        task_count: usize,
        max_concurrency: usize,
    },
    CoordinatorBatchStarted {
        depth: usize,
        batch: usize,
        total_batches: usize,
        tasks: Vec<String>,
    },
    CoordinatorTaskStarted {
        depth: usize,
        batch: usize,
        task_name: String,
        depends_on: Vec<String>,
    },
    CoordinatorTaskBlocked {
        depth: usize,
        batch: usize,
        task_name: String,
        blocked_by: Vec<String>,
    },
    CoordinatorTaskCompleted {
        depth: usize,
        batch: usize,
        task_name: String,
        status: String,
        turns_used: usize,
        tool_call_count: usize,
        total_tokens: usize,
        summary: String,
    },
    CoordinatorCompleted {
        depth: usize,
        execution_mode: String,
        completed_count: usize,
        failed_count: usize,
        blocked_count: usize,
        total_tokens: usize,
        api_calls: usize,
    },
    RunCompleted {
        turns_used: usize,
        tool_invocation_count: usize,
        total_tokens: usize,
        api_calls: usize,
        final_response: String,
    },
    SessionPersisted {
        action: String,
        id: String,
        turn_count: usize,
    },
    ProviderFallback {
        turn: usize,
        from_provider: String,
        to_provider: String,
        reason: String,
    },
    ArtifactUpdated {
        path: String,
        artifact_type: String,
        summary: String,
    },
    // --- Merge Gate events (multi-agent isolation) ---
    // Design: These events provide an auditable trace of the merge gate's
    // decisions, enabling the IDE to show per-agent patch status and
    // enabling post-hoc debugging of multi-agent coordination issues.
    MergeGateStarted {
        depth: usize,
        patch_count: usize,
    },
    PatchScopeValidated {
        depth: usize,
        task_name: String,
        ok: bool,
        violations: Vec<String>,
    },
    PatchApplied {
        depth: usize,
        task_name: String,
        changed_files: Vec<String>,
    },
    PatchConflict {
        depth: usize,
        task_name: String,
        conflicting_files: Vec<String>,
        error: String,
    },
    MergeGateCompleted {
        depth: usize,
        applied_count: usize,
        conflict_count: usize,
        scope_violation_count: usize,
    },
    WorktreeCreated {
        depth: usize,
        task_name: String,
        worktree_path: String,
    },
    WorktreeCollected {
        depth: usize,
        task_name: String,
        changed_file_count: usize,
        diff_size_bytes: usize,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct AgentRunResult {
    pub turns_used: usize,
    pub final_response: String,
    pub messages: Vec<AgentMessage>,
    pub tool_invocations: Vec<ToolInvocationRecord>,
    pub token_usage: TokenUsage,
    pub events: Vec<AgentEvent>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ToolInvocationRecord {
    pub turn: usize,
    pub tool_name: String,
    pub arguments: Value,
    pub result: Value,
}
