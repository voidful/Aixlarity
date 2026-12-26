export type AgentTaskStatus = 'queued' | 'running' | 'waiting_review' | 'paused' | 'completed' | 'failed' | 'stopped';
export type AgentArtifactStatus = 'draft' | 'needs_review' | 'approved' | 'rejected';
export type AgentArtifactKind =
    | 'task_list'
    | 'implementation_plan'
    | 'walkthrough'
    | 'code_diff'
    | 'contrast_review'
    | 'screenshot'
    | 'browser_recording'
    | 'terminal_transcript'
    | 'test_report'
    | 'file_change'
    | 'checkpoint'
    | 'approval_decision'
    | 'context_bundle'
    | 'human_harness_audit'
    | 'other';

export interface AgentTaskTimelineEvent {
    id: string;
    kind: string;
    label: string;
    detail?: string;
    status?: AgentTaskStatus;
    timestamp: number;
}

export interface AgentArtifactAttachmentRef {
    mimeType: string;
    filePath?: string;
    dataBase64?: string;
}

export interface AgentReviewThreadComment {
    id: string;
    author: string;
    body: string;
    createdAt: number;
}

export interface AgentReviewAnchor {
    kind: string;
    label: string;
    path?: string;
    line?: number;
    column?: number;
    startLine?: number;
    endLine?: number;
    selector?: string;
    url?: string;
    timeMs?: number;
    region?: any;
}

export interface AgentReviewThreadState {
    id: string;
    artifactId: string;
    anchor: AgentReviewAnchor;
    status: 'open' | 'resolved';
    comments: AgentReviewThreadComment[];
    createdAt: number;
    updatedAt: number;
}

export interface AgentArtifactState {
    id: string;
    taskId?: string;
    name: string;
    kind: AgentArtifactKind;
    status: AgentArtifactStatus;
    summary: string;
    path?: string;
    body?: string;
    evidence: Array<{ label: string; value: string }>;
    attachments: AgentArtifactAttachmentRef[];
    comments: string[];
    reviewThreads: AgentReviewThreadState[];
    createdAt: number;
    updatedAt: number;
}

export interface AgentTaskState {
    id: string;
    rpcId?: string;
    conversationId?: string;
    backendSessionId?: string | null;
    title: string;
    prompt: string;
    workspace?: string;
    provider?: string;
    model?: string;
    mode?: string;
    sandbox?: string;
    permission?: string;
    checkpoint?: boolean;
    status: AgentTaskStatus;
    progressLabel: string;
    createdAt: number;
    updatedAt: number;
    artifactIds: string[];
    timeline: AgentTaskTimelineEvent[];
    seenEventKeys: Set<string>;
    turnCount: number;
    toolCallCount: number;
    tokenCount: number;
    lastError?: string;
}

export interface PersistedAgentWorkspaceState {
    version: number;
    savedAt: number;
    workspace: string;
    tasks: any[];
    artifacts: any[];
}

/** Only a current runtime verdict can offer a grant for later calls. A
 * display-side estimate or an older daemon can still allow this one call. */
export function canRememberApproval(allowed: unknown, verdict?: ApprovalConsequenceSummary): boolean {
    return allowed === true && (verdict?.level === 'low' || verdict?.level === 'medium');
}

export interface PendingApprovalState {
    canRemember?: boolean;
    toolCallId?: string;
    callId: string;
    rpcId?: string;
    taskId?: string;
    toolName: string;
    description: string;
    arguments: any;
    consequence?: ApprovalConsequenceSummary;
    /** Provenance of the impact verdict: 'runtime' (Rust gate) or 'estimate' (IDE fallback). */
    impactSource?: 'runtime' | 'estimate';
    createdAt: number;
}

export interface ApprovalDecisionArtifactOptions {
    callId: string;
    rpcId?: string;
    taskId?: string;
    toolName: string;
    description: string;
    argumentPreview: string;
    consequence?: ApprovalConsequenceSummary;
    decision?: string;
    label?: string;
    /** Optional human note explaining the decision (forwarded to the agent on deny). */
    reason?: string;
    sandbox?: string;
    permission?: string;
    /** Provenance of the impact verdict: 'runtime' (Rust gate) or 'estimate' (IDE fallback). */
    impactSource?: 'runtime' | 'estimate';
    createdAt: number;
    updatedAt?: number;
}

export type ApprovalImpactLevel = 'low' | 'medium' | 'high';

export interface ApprovalConsequenceSummary {
    level: ApprovalImpactLevel;
    label: string;
    detail: string;
    recovery: string;
    reasons: string[];
}

export interface CheckpointEvidenceArtifactOptions {
    id: string;
    taskId?: string;
    taskTitle?: string;
    checkpointPath?: string;
    sandbox?: string;
    permission?: string;
    createdAt: number;
}

export interface ContextEvidenceArtifactOptions {
    id: string;
    taskId?: string;
    prompt: string;
    workspace?: string;
    activeFile?: string | null;
    cursorLine?: number | null;
    selectedTextPreview?: string | null;
    attachmentCount?: number;
    provider?: string;
    model?: string;
    mode?: string;
    persona?: string;
    skill?: string;
    sandbox?: string;
    permission?: string;
    createdAt: number;
}

export interface DiagnosticsContextArtifactOptions {
    id: string;
    taskId?: string;
    workspace?: string;
    activeFile?: string | null;
    diagnostics: string;
    diagnosticCount: number;
    createdAt: number;
}

export interface ContrastReviewArtifactOptions {
    id: string;
    taskId?: string;
    sourceArtifactId?: string;
    sourceArtifactName?: string;
    reviewGate: string;
    riskLevel: string;
    report: string;
    fileCount: number;
    hunkCount: number;
    beforeHash?: string;
    afterHash?: string;
    createdAt: number;
}

export interface HumanHarnessAuditArtifactOptions {
    id: string;
    taskId: string;
    taskTitle: string;
    status: string;
    score: number;
    humanHarnessScore: number;
    summary: string;
    body: string;
    artifactCount: number;
    missing: string[];
    blockers: string[];
    createdAt: number;
}

export function normalizeArtifactKind(kind: string | undefined): AgentArtifactKind {
    const value = String(kind || '').toLowerCase().replace(/[-\s]+/g, '_');
    if (value.includes('context') || value.includes('ide_context') || value.includes('workspace_context')) return 'context_bundle';
    if (value.includes('contrast') || value.includes('diff_review') || value.includes('review_report') || value.includes('compare_review')) return 'contrast_review';
    if (value.includes('human_harness_audit') || value.includes('harness_audit') || value.includes('verification_passport') || value.includes('task_verification')) return 'human_harness_audit';
    if (value.includes('checkpoint') || value.includes('rollback') || value.includes('revert')) return 'checkpoint';
    if (value.includes('task')) return 'task_list';
    if (value.includes('implementation') || value.includes('plan')) return 'implementation_plan';
    if (value.includes('walkthrough') || value.includes('summary')) return 'walkthrough';
    if (value.includes('diff')) return 'code_diff';
    if (value.includes('screen')) return 'screenshot';
    if (value.includes('record') || value.includes('video')) return 'browser_recording';
    if (value.includes('terminal') || value.includes('shell')) return 'terminal_transcript';
    if (value.includes('test')) return 'test_report';
    if (value.includes('approval') || value.includes('permission')) return 'approval_decision';
    if (value.includes('file')) return 'file_change';
    return 'other';
}

export function createApprovalDecisionArtifact(options: ApprovalDecisionArtifactOptions): AgentArtifactState {
    const decision = String(options.decision || 'pending');
    const resolved = decision !== 'pending';
    const status: AgentArtifactStatus = !resolved
        ? 'needs_review'
        : decision === 'deny'
            ? 'rejected'
            : 'approved';
    const consequence = options.consequence || createApprovalConsequenceSummary(options.toolName, options.argumentPreview, options.sandbox, options.permission);
    // Provenance: was the displayed verdict the runtime gate's own, or the IDE's
    // fallback estimate? Recording it makes post-hoc consequence review unambiguous.
    const impactSourceLabel = options.impactSource === 'runtime'
        ? 'runtime gate verdict'
        : options.impactSource === 'estimate'
            ? 'IDE estimate (daemon did not assess)'
            : '';
    const evidence = [
        { label: 'Call ID', value: options.callId },
        { label: 'Tool', value: options.toolName },
        { label: 'Decision', value: decision },
        { label: 'Reviewer note', value: options.reason || '' },
        { label: 'Impact', value: consequence.label },
        { label: 'Impact source', value: impactSourceLabel },
        { label: 'Recovery', value: consequence.recovery },
        { label: 'Sandbox', value: options.sandbox || '' },
        { label: 'Permission', value: options.permission || '' },
        { label: 'RPC', value: options.rpcId || '' },
    ].filter(item => item.value);
    const body = [
        '# Approval Decision Evidence',
        '',
        `Call ID: ${options.callId}`,
        `Tool: ${options.toolName}`,
        `Decision: ${decision}`,
        options.label ? `Label: ${options.label}` : '',
        options.reason ? `Reviewer note: ${options.reason}` : '',
        options.sandbox ? `Sandbox: ${options.sandbox}` : '',
        options.permission ? `Permission: ${options.permission}` : '',
        options.rpcId ? `RPC: ${options.rpcId}` : '',
        '',
        '## Consequence',
        `${consequence.label}: ${consequence.detail}`,
        consequence.reasons.length > 0 ? `Signals: ${consequence.reasons.join(', ')}` : '',
        impactSourceLabel ? `Impact source: ${impactSourceLabel}` : '',
        '',
        '## Recovery',
        consequence.recovery,
        '',
        '## Description',
        options.description || 'Approval requested.',
        '',
        '## Argument Preview',
        options.argumentPreview || '(no arguments)',
    ].filter(line => line !== '').join('\n');
    return {
        id: `approval-${options.callId}`.replace(/[^a-zA-Z0-9_.:-]+/g, '-').slice(0, 180),
        taskId: options.taskId,
        name: resolved ? `Approval ${options.label || decision}: ${options.toolName}` : `Approval Request: ${options.toolName}`,
        kind: 'approval_decision',
        status,
        summary: resolved ? `Approval ${options.label || decision} for ${options.description}.` : `Waiting for approval: ${options.description}.`,
        body,
        evidence,
        attachments: [],
        comments: resolved
            ? [`Decision: ${options.label || decision}`, ...(options.reason ? [`Reviewer note: ${options.reason}`] : [])]
            : [],
        reviewThreads: [],
        createdAt: options.createdAt,
        updatedAt: options.updatedAt ?? options.createdAt,
    };
}

export function createApprovalConsequenceSummary(toolName: string, args: any, sandbox?: string, permission?: string): ApprovalConsequenceSummary {
    const operationText = `${toolName}\n${stringifyApprovalArgs(args)}`.toLowerCase();
    const boundaryText = `${sandbox || ''}\n${permission || ''}`.toLowerCase();
    const text = `${operationText}\n${boundaryText}`;
    const reasons: string[] = [];
    const addReason = (condition: boolean, reason: string) => {
        if (condition && !reasons.includes(reason)) {
            reasons.push(reason);
        }
    };

    // High-risk command sets are mirrored from the Rust gate's classifiers in
    // crates/aixlarity-core/src/agent/permissions.rs (is_destructive_command,
    // installs_with, is_remote_state_command) so this display-side fallback never
    // UNDER-estimates relative to the runtime verdict it stands in for when the
    // daemon omits one. Broader-than-Rust matches (bare `delete`, any-tool scan)
    // are kept deliberately: over-warning is the safe direction for a fallback.
    const destructive = /\brm\s+-rf\b|\brm\s+-fr\b|\bgit\s+reset\s+--hard\b|\bgit\s+clean\s+-fd\b|\bgit\s+checkout\s+--(?=\s|$)|\bdelete\b|\bdrop\s+table\b|\btruncate\b|\bmkfs\b|\bdd\s+if=/.test(operationText);
    const networkOrInstall = /\b(curl|wget)\b|\b(npm|pnpm|yarn|pip3?|cargo|brew)\s+(install|add|update|upgrade|publish)\b/.test(operationText);
    const privileged = /\bsudo\b|\bchmod\b|\bchown\b|\bdanger-full-access\b|\bfull-auto\b/.test(text);
    const remoteState = /\bgit\s+push\b|\bdocker\s+push\b|\bgh\s+release\b|\bdeploy\b|\bkubectl\s+(apply|delete|scale|rollout)\b|\bterraform\s+(apply|destroy)\b/.test(operationText);
    const command = /\b(shell|exec|command|bash|zsh|powershell|terminal)\b/.test(operationText);
    const mutating = /\b(apply_patch|write|edit|create|update|move|rename)\b/.test(operationText);

    addReason(destructive, 'destructive operation');
    addReason(networkOrInstall, 'network or dependency side effect');
    addReason(privileged, 'privileged or unsandboxed execution');
    addReason(remoteState, 'remote or deployed state change');
    addReason(command, 'local command execution');
    addReason(mutating, 'workspace mutation');

    if (destructive || networkOrInstall || privileged || remoteState) {
        return consequenceSummaryForImpact('high', reasons);
    }
    if (command || mutating) {
        return consequenceSummaryForImpact('medium', reasons);
    }
    return consequenceSummaryForImpact('low', reasons);
}

/**
 * Build a consequence summary from the runtime's own gate verdict
 * (approval_request RPC `impact_level` / `impact_reasons`). The Rust gate is
 * the classifier that actually paused this call, so when its verdict is
 * present it wins over the display-side estimate above. Returns undefined for
 * absent or malformed input so callers can fall back to the local estimate.
 */
export function createRuntimeApprovalConsequenceSummary(level: unknown, reasons: unknown): ApprovalConsequenceSummary | undefined {
    const normalized = String(level || '').toLowerCase();
    if (normalized !== 'low' && normalized !== 'medium' && normalized !== 'high') {
        return undefined;
    }
    const reasonList = Array.isArray(reasons)
        ? reasons.map(item => String(item || '').trim()).filter(Boolean).slice(0, 6)
        : [];
    return consequenceSummaryForImpact(normalized, reasonList);
}

/**
 * Single source for impact copy so the local estimate and the runtime verdict
 * render identically. The reason strings shared with the Rust classifier
 * ("local command execution", "workspace mutation", ...) drive the medium
 * label split.
 */
function consequenceSummaryForImpact(level: ApprovalImpactLevel, reasons: string[]): ApprovalConsequenceSummary {
    if (level === 'high') {
        return {
            level,
            label: 'High impact',
            detail: 'This approval can change files, dependencies, remote state, privileges, or data outside a simple read/review path.',
            recovery: 'Approve only after checking the exact command and rollback route; use Git or Local History before continuing.',
            reasons,
        };
    }
    if (level === 'medium') {
        const command = reasons.includes('local command execution');
        return {
            level,
            label: command ? 'Command impact' : 'Workspace impact',
            detail: command ? 'This approval lets the agent run a local command in the current execution boundary.' : 'This approval lets the agent change workspace content.',
            recovery: 'Review the resulting transcript or diff, then use Local History or the artifact snapshots if the result is wrong.',
            reasons,
        };
    }
    return {
        level,
        label: 'Low impact',
        detail: 'This approval appears limited to inspection or low side-effect context gathering.',
        recovery: 'Deny if the request does not match the task; otherwise continue and review the captured evidence.',
        reasons,
    };
}

function stringifyApprovalArgs(args: any): string {
    if (typeof args === 'string') {
        return args;
    }
    try {
        return JSON.stringify(args || {});
    } catch {
        return String(args || '');
    }
}

export function createCheckpointEvidenceArtifact(options: CheckpointEvidenceArtifactOptions): AgentArtifactState {
    const checkpointPath = options.checkpointPath || 'prompt checkpoint';
    const evidence = [
        { label: 'Checkpoint', value: checkpointPath },
        { label: 'Rollback route', value: 'Use checkpoint context plus Local History transactions to recover or compare.' },
        { label: 'Sandbox', value: options.sandbox || '' },
        { label: 'Permission', value: options.permission || '' },
    ].filter(item => item.value);
    const body = [
        '# Reversibility Evidence',
        '',
        `Task: ${options.taskTitle || options.taskId || 'workspace task'}`,
        `Checkpoint: ${checkpointPath}`,
        options.sandbox ? `Sandbox: ${options.sandbox}` : '',
        options.permission ? `Permission: ${options.permission}` : '',
        '',
        '## Recovery Paths',
        '- Resume from the checkpointed prompt context when the agent needs to revisit the plan.',
        '- Use Local History revert for file-level tool transactions captured by the harness.',
        '- Use Visual Diff Review snapshots to compare AI change rounds before accepting edits.',
        '',
        '## Harness Rationale',
        'Reversibility lowers approval pressure only when the rollback path is visible before risky work proceeds.',
    ].filter(line => line !== '').join('\n');
    return {
        id: options.id,
        taskId: options.taskId,
        name: 'Reversibility Checkpoint',
        kind: 'checkpoint',
        status: 'draft',
        summary: `Rollback path captured for ${checkpointPath}.`,
        path: options.checkpointPath,
        body,
        evidence,
        attachments: [],
        comments: [],
        reviewThreads: [],
        createdAt: options.createdAt,
        updatedAt: options.createdAt,
    };
}

/**
 * Process-evidence artifacts are auto-captured by the harness around the work:
 * task-start context (Context Passport), task-end Walkthrough, approval-decision
 * records, reversibility checkpoints, and human-harness audit exports. They remain
 * durable evidence — kept in the artifact store, openable, exportable, and fed to
 * the verification passport — but they are NOT review deliverables, so they must
 * stay out of the review surfaces: the artifact chip/pill rows and the "Ready To
 * Review" queue. Those carry only things a human actively reviews or approves
 * (plans, diffs, tests, screenshots, browser/terminal evidence, file changes).
 * The task card surfaces context in its header and the walkthrough in its timeline.
 */
export function isProcessEvidenceKind(kind: string): boolean {
    return kind === 'context_bundle'
        || kind === 'walkthrough'
        || kind === 'approval_decision'
        || kind === 'checkpoint'
        || kind === 'human_harness_audit';
}

export function createContextEvidenceArtifact(options: ContextEvidenceArtifactOptions): AgentArtifactState {
    const evidence = [
        { label: 'Workspace', value: options.workspace || '' },
        { label: 'Active file', value: options.activeFile || '' },
        { label: 'Cursor line', value: options.cursorLine ? String(options.cursorLine) : '' },
        { label: 'Selection', value: options.selectedTextPreview ? 'captured preview' : '' },
        { label: 'Attachments', value: options.attachmentCount ? String(options.attachmentCount) : '' },
        { label: 'Provider', value: options.provider || '' },
        { label: 'Model', value: options.model || '' },
        { label: 'Mode', value: options.mode || '' },
        { label: 'Persona', value: options.persona || '' },
        { label: 'Skill', value: options.skill || '' },
        { label: 'Sandbox', value: options.sandbox || '' },
        { label: 'Permission', value: options.permission || '' },
    ].filter(item => item.value);
    const body = [
        '# Context Evidence',
        '',
        '## User Goal',
        options.prompt || '(empty prompt)',
        '',
        '## IDE Context',
        options.workspace ? `Workspace: ${options.workspace}` : '',
        options.activeFile ? `Active file: ${options.activeFile}` : '',
        options.cursorLine ? `Cursor line: ${options.cursorLine}` : '',
        options.selectedTextPreview ? `Selection preview:\n\n${options.selectedTextPreview}` : 'Selection preview: none',
        options.attachmentCount ? `Attachments: ${options.attachmentCount}` : '',
        '',
        '## Runtime Boundary',
        options.provider ? `Provider: ${options.provider}` : '',
        options.model ? `Model: ${options.model}` : '',
        options.mode ? `Mode: ${options.mode}` : '',
        options.persona ? `Persona: ${options.persona}` : '',
        options.skill ? `Skill: ${options.skill}` : '',
        options.sandbox ? `Sandbox: ${options.sandbox}` : '',
        options.permission ? `Permission: ${options.permission}` : '',
        '',
        '## Harness Rationale',
        'Context evidence lets a human reviewer verify what the agent saw before approving plan, tool, and diff decisions.',
    ].filter(line => line !== '').join('\n');
    return {
        id: options.id,
        taskId: options.taskId,
        name: 'Context Passport',
        kind: 'context_bundle',
        status: 'draft',
        summary: options.activeFile ? `Context captured for ${options.activeFile}.` : 'Task context captured before execution.',
        path: options.activeFile || options.workspace,
        body,
        evidence,
        attachments: [],
        comments: [],
        reviewThreads: [],
        createdAt: options.createdAt,
        updatedAt: options.createdAt,
    };
}

/**
 * Compose the model-bound instruction sent when a reviewer asks the agent to
 * rewrite a single diff hunk. Pure so the Contrast feedback loop is testable
 * without the IDE view.
 */
export function composeHunkRewriteInstruction(filePath: string, header: string, note: string): string {
    return [
        `Rewrite only this hunk in ${filePath}.`,
        `Hunk: ${header}`,
        note ? `Reviewer note: ${note}` : '',
        'Return an updated diff and explain the risk delta.',
    ].filter(Boolean).join('\n');
}

/**
 * Compose the model-bound instruction sent when a reviewer REJECTS a diff hunk.
 * This closes the Contrast pillar's feedback loop: the rejection — and its reason
 * when given — flows back to the agent so it can change direction, mirroring how a
 * tool-call denial returns its reason. With no note it still tells the agent the
 * hunk was rejected, so a blocked review gate is never a silent dead-end.
 */
export function composeHunkRejectionInstruction(filePath: string, header: string, note: string): string {
    return [
        `I rejected this change in ${filePath}.`,
        `Hunk: ${header}`,
        note ? `Reason: ${note}` : '',
        'Do not reapply this hunk as proposed. Revise your approach to address the rejection, or explain why the change is necessary.',
    ].filter(Boolean).join('\n');
}

/**
 * Compose the consolidated feedback sent to the agent when a reviewer submits an
 * artifact/diff review. Beyond the reviewer's free-text note it folds in every OPEN
 * review thread (per-hunk rejections and comments) so the agent receives the full set
 * of verdicts in one turn — closing the Contrast loop, GitHub "request changes" style.
 * Resolved threads are omitted. Pure so the bundling is testable without the IDE view.
 */
export function composeReviewFeedbackInstruction(artifactName: string, feedback: string, reviewThreads: AgentReviewThreadState[]): string {
    const openThreads = (reviewThreads || []).filter(thread => thread.status !== 'resolved');
    const threadLines = openThreads
        .map(thread => {
            const anchor = thread.anchor?.label || thread.anchor?.path || 'artifact';
            const latest = thread.comments.length ? thread.comments[thread.comments.length - 1].body.trim() : '';
            return latest ? `- ${anchor}: ${latest}` : '';
        })
        .filter(Boolean);
    return [
        `Please revise artifact "${artifactName}" using this review feedback.`,
        feedback ? `\nReviewer note:\n${feedback}` : '',
        threadLines.length ? `\nOpen review threads (${threadLines.length}):\n${threadLines.join('\n')}` : '',
        '\nAddress each point above, then resubmit the artifact for review.',
    ].filter(Boolean).join('\n');
}

/**
 * Whether an externally-detected file mutation (from a shell/MCP/CLI tool, caught by
 * the IDE file watcher) belongs in the changed-files row: inside the workspace and not
 * build/VCS noise. Keeps churn like `npm install` and git internals out of the
 * Reversibility surface while still surfacing real edits the write_file path missed.
 * Pure so the filtering is testable without the IDE view.
 */
export function isWorkspaceMutationTrackable(fsPath: string, workspaceRoot: string | null | undefined): boolean {
    if (!fsPath || !workspaceRoot) {
        return false;
    }
    const rootWithSep = workspaceRoot.endsWith('/') || workspaceRoot.endsWith('\\') ? workspaceRoot : `${workspaceRoot}/`;
    if (fsPath !== workspaceRoot && !fsPath.startsWith(rootWithSep)) {
        return false;
    }
    return !/[\\/](?:\.git|node_modules|dist|out|build|target|\.next|\.venv|__pycache__)[\\/]/.test(fsPath)
        && !/[\\/]\.aixlarity[\\/](?:state|sessions|history)[\\/]/.test(fsPath);
}

/**
 * Starter content for `.aixlarity/permissions.json`, written when a user opens the
 * tool-permission rules from the IDE and the file does not exist yet. A safe default
 * (ask before any MCP tool) the user can then edit. The `description` key is ignored by
 * the runtime loader (`parse_tool_rules` only reads `tool_rules`).
 */
export function defaultPermissionsTemplate(): string {
    return `${JSON.stringify({
        description: 'Aixlarity tool-permission rules. Evaluated in order; first match wins. "pattern" is a glob over the tool name (e.g. "mcp__*", "mcp__github__*", "webfetch"). "action": "allow" skips the approval prompt (High-impact calls still stop), "ask" always prompts, "deny" hard-blocks.',
        tool_rules: [
            { pattern: 'mcp__*', action: 'ask' },
        ],
    }, null, 2)}\n`;
}

export function createContrastReviewArtifact(options: ContrastReviewArtifactOptions): AgentArtifactState {
    const gate = options.reviewGate || 'Review Gate: pending';
    const status: AgentArtifactStatus = /\bready\b/i.test(gate)
        ? 'approved'
        : 'needs_review';
    const evidence = [
        { label: 'Source artifact', value: options.sourceArtifactName || options.sourceArtifactId || '' },
        { label: 'Review Gate', value: gate },
        { label: 'Risk', value: options.riskLevel || '' },
        { label: 'Files', value: String(options.fileCount) },
        { label: 'Hunks', value: String(options.hunkCount) },
        { label: 'Before Snapshot', value: options.beforeHash || '' },
        { label: 'After Snapshot', value: options.afterHash || '' },
    ].filter(item => item.value);
    const body = [
        '# Contrast Review Evidence',
        '',
        `Source: ${options.sourceArtifactName || options.sourceArtifactId || 'transient diff'}`,
        `Review Gate: ${gate}`,
        `Risk: ${options.riskLevel || 'unknown'}`,
        `Files: ${options.fileCount}`,
        `Hunks: ${options.hunkCount}`,
        options.beforeHash ? `Before Snapshot: ${options.beforeHash}` : '',
        options.afterHash ? `After Snapshot: ${options.afterHash}` : '',
        '',
        '## Review Report',
        options.report || '(no review report)',
        '',
        '## Harness Rationale',
        'Contrast evidence records the before/after comparison and hunk review gate so a human can judge the proposed change against alternatives before approving it.',
    ].filter(line => line !== '').join('\n');
    return {
        id: options.id,
        taskId: options.taskId,
        name: `Contrast Review: ${options.sourceArtifactName || options.sourceArtifactId || 'diff'}`,
        kind: 'contrast_review',
        status,
        summary: `${gate} with ${options.fileCount} file(s), ${options.hunkCount} hunk(s), and ${options.riskLevel || 'unknown'} risk.`,
        body,
        evidence,
        attachments: [],
        comments: [],
        reviewThreads: [],
        createdAt: options.createdAt,
        updatedAt: options.createdAt,
    };
}

export function createHumanHarnessAuditArtifact(options: HumanHarnessAuditArtifactOptions): AgentArtifactState {
    const status: AgentArtifactStatus = options.status === 'ready'
        ? 'approved'
        : options.status === 'empty'
            ? 'draft'
            : 'needs_review';
    const evidence = [
        { label: 'Task', value: options.taskTitle },
        { label: 'Verification Status', value: options.status },
        { label: 'Verification Score', value: `${options.score}%` },
        { label: 'Human Harness Score', value: `${options.humanHarnessScore}%` },
        { label: 'Source Artifacts', value: String(options.artifactCount) },
        { label: 'Missing', value: options.missing.join(', ') },
        { label: 'Blockers', value: options.blockers.join(', ') },
    ].filter(item => item.value);
    return {
        id: options.id,
        taskId: options.taskId,
        name: 'Human Harness Audit',
        kind: 'human_harness_audit',
        status,
        summary: `${options.summary} Source artifacts: ${options.artifactCount}.`,
        body: options.body,
        evidence,
        attachments: [],
        comments: options.blockers.length > 0 ? [`Blockers: ${options.blockers.join(', ')}`] : [],
        reviewThreads: [],
        createdAt: options.createdAt,
        updatedAt: options.createdAt,
    };
}

export function createDiagnosticsContextArtifact(options: DiagnosticsContextArtifactOptions): AgentArtifactState {
    const evidence = [
        { label: 'Diagnostics', value: String(options.diagnosticCount) },
        { label: 'Workspace', value: options.workspace || '' },
        { label: 'Active file', value: options.activeFile || '' },
    ].filter(item => item.value);
    const body = [
        '# Diagnostics Context Evidence',
        '',
        options.workspace ? `Workspace: ${options.workspace}` : '',
        options.activeFile ? `Active file: ${options.activeFile}` : '',
        `Diagnostics: ${options.diagnosticCount}`,
        '',
        '## IDE Problems',
        options.diagnostics || '(no diagnostics captured)',
        '',
        '## Harness Rationale',
        'Diagnostics evidence preserves the Problems panel context that shaped the agent request, so reviewers can verify whether the fix plan answered the actual IDE signals.',
    ].filter(line => line !== '').join('\n');
    return {
        id: options.id,
        taskId: options.taskId,
        name: 'Diagnostics Context',
        kind: 'context_bundle',
        status: 'draft',
        summary: `${options.diagnosticCount} IDE diagnostic${options.diagnosticCount === 1 ? '' : 's'} captured from Problems.`,
        path: options.activeFile || options.workspace,
        body,
        evidence,
        attachments: [],
        comments: [],
        reviewThreads: [],
        createdAt: options.createdAt,
        updatedAt: options.createdAt,
    };
}

export function normalizeArtifactStatus(status: any): AgentArtifactStatus {
    const value = String(status || '');
    if (value === 'draft' || value === 'needs_review' || value === 'approved' || value === 'rejected') {
        return value;
    }
    return 'draft';
}

export function normalizeTaskStatus(status: any): AgentTaskStatus {
    const value = String(status || '');
    if (value === 'queued' || value === 'running' || value === 'waiting_review' || value === 'paused' || value === 'completed' || value === 'failed' || value === 'stopped') {
        return value;
    }
    return 'paused';
}

export function normalizeRestoredTaskStatus(status: any): AgentTaskStatus {
    const value = normalizeTaskStatus(status);
    return (value === 'running' || value === 'queued' || value === 'waiting_review') ? 'paused' : value;
}

export function normalizeAttachmentRefs(attachments: any[] | undefined): AgentArtifactAttachmentRef[] {
    if (!Array.isArray(attachments)) return [];
    return attachments.map(att => ({
        mimeType: att.mime_type || att.mimeType || 'application/octet-stream',
        filePath: att.file_path || att.filePath,
        dataBase64: att.data_base64 || att.dataBase64,
    }));
}

export function normalizeReviewThreads(raw: any, artifactId: string): AgentReviewThreadState[] {
    const threads = Array.isArray(raw) ? raw : [];
    return threads
        .map(thread => normalizeReviewThread(thread, artifactId))
        .sort((a, b) => b.updatedAt - a.updatedAt)
        .slice(0, 400);
}

export function normalizeReviewThread(raw: any, artifactId: string): AgentReviewThreadState {
    const now = Date.now();
    const anchorRaw = raw?.anchor || {};
    const anchor: AgentReviewAnchor = {
        kind: String(anchorRaw.kind || 'artifact'),
        label: String(anchorRaw.label || anchorRaw.target || 'Entire artifact'),
        path: anchorRaw.path ? String(anchorRaw.path) : undefined,
        line: anchorRaw.line !== undefined ? Number(anchorRaw.line) : undefined,
        column: anchorRaw.column !== undefined ? Number(anchorRaw.column) : undefined,
        startLine: anchorRaw.startLine !== undefined ? Number(anchorRaw.startLine) : undefined,
        endLine: anchorRaw.endLine !== undefined ? Number(anchorRaw.endLine) : undefined,
        selector: anchorRaw.selector ? String(anchorRaw.selector) : undefined,
        url: anchorRaw.url ? String(anchorRaw.url) : undefined,
        timeMs: anchorRaw.timeMs !== undefined ? Number(anchorRaw.timeMs) : undefined,
        region: anchorRaw.region,
    };
    const status = String(raw?.status || 'open') === 'resolved' ? 'resolved' : 'open';
    const comments = Array.isArray(raw?.comments) ? raw.comments : [];
    return {
        id: String(raw?.id || `thread-${now}-${Math.random().toString(36).slice(2, 7)}`),
        artifactId: String(raw?.artifactId || raw?.artifact_id || artifactId),
        anchor,
        status,
        comments: comments.map((comment: any) => ({
            id: String(comment?.id || `comment-${now}-${Math.random().toString(36).slice(2, 7)}`),
            author: String(comment?.author || 'user'),
            body: String(comment?.body || comment?.comment || comment || ''),
            createdAt: Number(comment?.createdAt || comment?.created_at_ms || now),
        })).filter((comment: AgentReviewThreadComment) => comment.body).slice(-80),
        createdAt: Number(raw?.createdAt || raw?.created_at_ms || now),
        updatedAt: Number(raw?.updatedAt || raw?.updated_at_ms || now),
    };
}

export function restoredTaskProgressLabel(task: any, status: AgentTaskStatus): string {
    const label = String(task?.progressLabel || '');
    if (status === 'paused' && (task?.status === 'running' || task?.status === 'queued' || task?.status === 'waiting_review')) {
        return 'Task was restored from a previous IDE session. Use Resume to continue with fresh verification.';
    }
    return label || 'Task restored from prior IDE state.';
}

export function serializeTaskState(task: AgentTaskState, artifactIds?: Set<string>): any {
    const status = (task.status === 'running' || task.status === 'queued' || task.status === 'waiting_review') ? 'paused' : task.status;
    return {
        id: task.id,
        conversationId: task.conversationId,
        backendSessionId: task.backendSessionId ?? null,
        title: task.title,
        prompt: task.prompt,
        workspace: task.workspace,
        provider: task.provider,
        model: task.model,
        mode: task.mode,
        sandbox: task.sandbox,
        permission: task.permission,
        checkpoint: task.checkpoint,
        status,
        progressLabel: status === task.status ? task.progressLabel : 'Task was interrupted by IDE shutdown. Use Resume to continue.',
        createdAt: task.createdAt,
        updatedAt: task.updatedAt,
        artifactIds: task.artifactIds.filter(id => !artifactIds || artifactIds.has(id)),
        timeline: task.timeline.slice(-120),
        seenEventKeys: Array.from(task.seenEventKeys).slice(-400),
        turnCount: task.turnCount,
        toolCallCount: task.toolCallCount,
        tokenCount: task.tokenCount,
        lastError: task.lastError,
    };
}

export interface SerializeArtifactOptions {
    forPersistence: boolean;
    bodyLimit: number;
    attachmentInlineLimit: number;
    truncateText: (text: string, maxChars: number, label: string) => string;
}

function serializeArtifactState(artifact: AgentArtifactState, options: SerializeArtifactOptions): any {
    return {
        id: artifact.id,
        taskId: artifact.taskId,
        name: artifact.name,
        kind: artifact.kind,
        status: artifact.status,
        summary: artifact.summary,
        path: artifact.path,
        body: artifact.body ? options.truncateText(artifact.body, options.bodyLimit, 'artifact body') : undefined,
        evidence: artifact.evidence,
        attachments: artifact.attachments.map(attachment => ({
            mimeType: attachment.mimeType,
            filePath: attachment.filePath,
            dataBase64: !options.forPersistence || (attachment.dataBase64 && attachment.dataBase64.length <= options.attachmentInlineLimit)
                ? attachment.dataBase64
                : undefined,
        })),
        comments: artifact.comments.slice(-50),
        reviewThreads: artifact.reviewThreads.slice(0, 400),
        createdAt: artifact.createdAt,
        updatedAt: artifact.updatedAt,
    };
}

export interface WorkspaceStateOptions {
    version: number;
    workspace: string;
    tasks: AgentTaskState[];
    artifacts: AgentArtifactState[];
    maxTasks: number;
    maxArtifacts: number;
    bodyLimit: number;
    attachmentInlineLimit: number;
    now?: number;
    truncateText: (text: string, maxChars: number, label: string) => string;
}

export function createPersistedAgentWorkspaceState(options: WorkspaceStateOptions): PersistedAgentWorkspaceState {
    const artifacts = options.artifacts
        .sort((a, b) => b.updatedAt - a.updatedAt)
        .slice(0, options.maxArtifacts)
        .map(artifact => serializeArtifactState(artifact, {
            forPersistence: true,
            bodyLimit: options.bodyLimit,
            attachmentInlineLimit: options.attachmentInlineLimit,
            truncateText: options.truncateText,
        }));
    const artifactIds = new Set(artifacts.map((artifact: any) => artifact.id));
    const tasks = options.tasks
        .sort((a, b) => b.updatedAt - a.updatedAt)
        .slice(0, options.maxTasks)
        .map(task => serializeTaskState(task, artifactIds));
    return {
        version: options.version,
        savedAt: options.now ?? Date.now(),
        workspace: options.workspace,
        tasks,
        artifacts,
    };
}

export interface EvidenceBundleOptions {
    workspace: string;
    tasks: AgentTaskState[];
    artifacts: AgentArtifactState[];
    selectedArtifact?: AgentArtifactState;
    bodyLimit: number;
    attachmentInlineLimit: number;
    nowIso?: string;
    truncateText: (text: string, maxChars: number, label: string) => string;
}

export type EvidenceBundleReadinessStatus = 'ready' | 'partial' | 'empty';
export type EvidenceBundleDimensionId = 'context' | 'contrast' | 'consequence' | 'reversibility';

export interface EvidenceBundleDimensionSummary {
    id: EvidenceBundleDimensionId;
    label: string;
    satisfied: boolean;
    artifactCount: number;
    artifactNames: string[];
}

export interface EvidenceBundleReadinessSummary {
    status: EvidenceBundleReadinessStatus;
    score: number;
    present: string[];
    missing: string[];
    dimensions: EvidenceBundleDimensionSummary[];
}

const evidenceBundleDimensionSpecs: Array<{ id: EvidenceBundleDimensionId; label: string; matches: (artifact: AgentArtifactState) => boolean }> = [
    { id: 'context', label: 'Context', matches: artifactHasContextEvidence },
    { id: 'contrast', label: 'Contrast', matches: artifactHasContrastEvidence },
    { id: 'consequence', label: 'Consequence', matches: artifactHasConsequenceEvidence },
    { id: 'reversibility', label: 'Reversibility', matches: artifactHasReversibilityEvidence },
];

export function createEvidenceBundleReadiness(artifacts: AgentArtifactState[]): EvidenceBundleReadinessSummary {
    // Derived audit artifacts can explain readiness, but they should not prove it by themselves.
    const sourceArtifacts = artifacts.filter(artifact => artifact.kind !== 'human_harness_audit');
    const dimensions = evidenceBundleDimensionSpecs.map(spec => {
        const matching = sourceArtifacts.filter(spec.matches);
        return {
            id: spec.id,
            label: spec.label,
            satisfied: matching.length > 0,
            artifactCount: matching.length,
            artifactNames: matching.slice(0, 3).map(artifact => artifact.name),
        };
    });
    const present = dimensions.filter(item => item.satisfied).map(item => item.label);
    const missing = dimensions.filter(item => !item.satisfied).map(item => item.label);
    const score = Math.round((present.length / dimensions.length) * 100);
    return {
        status: present.length === dimensions.length ? 'ready' : present.length > 0 ? 'partial' : 'empty',
        score,
        present,
        missing,
        dimensions,
    };
}

function artifactEvidenceText(artifact: AgentArtifactState): string {
    return [
        artifact.name,
        artifact.kind,
        artifact.status,
        artifact.summary,
        artifact.path || '',
        artifact.body || '',
        ...artifact.evidence.flatMap(item => [item.label, item.value]),
        ...artifact.comments,
    ].join('\n').toLowerCase();
}

function artifactHasContextEvidence(artifact: AgentArtifactState): boolean {
    if (artifact.kind === 'context_bundle') {
        return true;
    }
    return /\b(context evidence|diagnostics context|context passport|ide problems)\b/.test(artifactEvidenceText(artifact));
}

function artifactHasContrastEvidence(artifact: AgentArtifactState): boolean {
    if (artifact.kind === 'contrast_review') {
        return true;
    }
    return /\b(contrast review evidence|before snapshot|after snapshot|review gate)\b/.test(artifactEvidenceText(artifact));
}

function artifactHasConsequenceEvidence(artifact: AgentArtifactState): boolean {
    if (artifact.kind === 'approval_decision') {
        return true;
    }
    const labels = artifact.evidence.map(item => item.label.toLowerCase());
    return (labels.includes('impact') && labels.includes('recovery'))
        || /approval decision evidence|## consequence/.test(artifactEvidenceText(artifact));
}

function artifactHasReversibilityEvidence(artifact: AgentArtifactState): boolean {
    if (artifact.kind === 'checkpoint') {
        return true;
    }
    return /\b(reversibility evidence|rollback route|local history revert|checkpoint)\b/.test(artifactEvidenceText(artifact));
}

export function createAgentEvidenceBundle(options: EvidenceBundleOptions): any {
    const selectedArtifactIds = options.selectedArtifact ? new Set([options.selectedArtifact.id]) : undefined;
    const selectedArtifacts = options.artifacts
        .filter(item => !selectedArtifactIds || selectedArtifactIds.has(item.id))
        .sort((a, b) => b.updatedAt - a.updatedAt);
    const readiness = createEvidenceBundleReadiness(selectedArtifacts);
    const artifacts = selectedArtifacts
        .map(item => serializeArtifactState(item, {
            forPersistence: false,
            bodyLimit: options.bodyLimit,
            attachmentInlineLimit: options.attachmentInlineLimit,
            truncateText: options.truncateText,
        }));
    const artifactIds = new Set(artifacts.map((item: any) => item.id));
    const tasks = options.tasks
        .filter(task => !selectedArtifactIds || task.artifactIds.some(id => artifactIds.has(id)))
        .sort((a, b) => b.updatedAt - a.updatedAt)
        .map(task => serializeTaskState(task, artifactIds));
    return {
        schema: 'aixlarity.agent_evidence_bundle.v1',
        exportedAt: options.nowIso ?? new Date().toISOString(),
        workspace: options.workspace,
        summary: {
            taskCount: tasks.length,
            artifactCount: artifacts.length,
            selectedArtifactId: options.selectedArtifact?.id,
            readiness,
        },
        tasks,
        artifacts,
    };
}
