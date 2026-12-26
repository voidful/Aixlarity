import assert from 'node:assert/strict';

import {
	buildDiffSnapshot,
	createDiffImpactMap,
	createDiffReviewReport,
	createDiffRiskProfile,
	createSnapshotCompareDiff,
	diffReviewGate,
	parseUnifiedDiff,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityDiffModel.ts';
import {
	canRememberApproval,
	createAgentEvidenceBundle,
	createApprovalConsequenceSummary,
	createApprovalDecisionArtifact,
	composeHunkRejectionInstruction,
	composeHunkRewriteInstruction,
	composeReviewFeedbackInstruction,
	defaultPermissionsTemplate,
	isWorkspaceMutationTrackable,
	createCheckpointEvidenceArtifact,
	createContrastReviewArtifact,
	createContextEvidenceArtifact,
	createDiagnosticsContextArtifact,
	createEvidenceBundleReadiness,
	createHumanHarnessAuditArtifact,
	createPersistedAgentWorkspaceState,
	createRuntimeApprovalConsequenceSummary,
	normalizeArtifactKind,
	serializeTaskState,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityArtifactModel.ts';
import {
	createAgentWorkspaceStateKey,
	isPersistedAgentWorkspaceState,
	shouldPreferLocalMissionState,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityMissionControlModel.ts';
import {
	AIXLARITY_PROVIDER_BUNDLE_SCHEMA,
	createProviderBundle,
	normalizeProviderImportProfile,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityProviderModel.ts';
import {
	createKnowledgeLedger,
	createKnowledgeLedgerBundle,
	normalizeKnowledgePolicy,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityKnowledgeModel.ts';
import {
	createHumanHarnessReadiness,
	createTaskVerificationMarkdown,
	createTaskVerificationPassport,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityVerificationModel.ts';
import {
	matchSafetyPreset,
	safetyPresets,
	safetyPresetSummaryLabel,
	starterPrompts,
} from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityOnboardingModel.ts';

const diffText = [
	'diff --git a/src/api.ts b/src/api.ts',
	'index 1111111..2222222 100644',
	'--- a/src/api.ts',
	'+++ b/src/api.ts',
	'@@ -1,2 +1,3 @@',
	' export function keep() {}',
	'-export const name = "gcd";',
	'+export const name = "aixlarity";',
	'+export class Harness {}',
	'diff --git a/package.json b/package.json',
	'index 3333333..4444444 100644',
	'--- a/package.json',
	'+++ b/package.json',
	'@@ -1 +1 @@',
	'-{"name":"old"}',
	'+{"name":"aixlarity"}',
].join('\n');

const parsed = parseUnifiedDiff(diffText);
assert.equal(parsed.files.length, 2);
assert.equal(parsed.additions, 3);
assert.equal(parsed.deletions, 2);
assert.equal(parsed.files[0].displayPath, 'src/api.ts');
assert.equal(parsed.files[0].hunks.length, 1);
assert.equal(parsed.files[0].hunks[0].rows.some(row => row.kind === 'change'), true);

const impactMap = createDiffImpactMap(parsed);
assert(impactMap.symbols.includes('Harness'));
assert(impactMap.riskFiles.includes('package.json'));
assert(impactMap.reviewCues.includes('Symbol-level API surface touched'));
assert(impactMap.testCommands.includes('npm run compile-check-ts-native'));

const artifact = {
	id: 'artifact-diff',
	taskId: 'task-1',
	name: 'API rename diff',
	kind: 'code_diff',
	status: 'needs_review',
	summary: 'Rename API surface.',
	path: 'src/api.ts',
	body: diffText,
	evidence: [{ label: 'Command', value: 'npm test' }],
	attachments: [],
	comments: [],
	reviewThreads: parsed.files.flatMap(file => file.hunks).map(hunk => ({
		id: `thread-${hunk.id}`,
		artifactId: 'artifact-diff',
		anchor: { kind: 'hunk', label: hunk.id, selector: hunk.id },
		status: 'resolved',
		comments: [{ id: `comment-${hunk.id}`, author: 'reviewer', body: '[hunk-approved] ok', createdAt: 1 }],
		createdAt: 1,
		updatedAt: 1,
	})),
	createdAt: 1,
	updatedAt: 2,
};

assert.equal(diffReviewGate(artifact, parsed).label, 'Review Gate: ready');
const blockedArtifact = {
	...artifact,
	reviewThreads: [{
		...artifact.reviewThreads[0],
		status: 'open',
		comments: [{ id: 'reject', author: 'reviewer', body: '[hunk-rejected] breaks contract', createdAt: 2 }],
	}],
};
assert.equal(diffReviewGate(blockedArtifact, parsed).blocked, true);

const snapshot = buildDiffSnapshot(artifact, parsed, 10);
const nextParsed = parseUnifiedDiff([
	'diff --git a/src/api.ts b/src/api.ts',
	'--- a/src/api.ts',
	'+++ b/src/api.ts',
	'@@ -1,3 +1,4 @@',
	' export function keep() {}',
	' export const name = "aixlarity";',
	' export class Harness {}',
	'+export const extra = true;',
].join('\n'));
const nextSnapshot = buildDiffSnapshot({ ...artifact, id: 'artifact-diff-2', name: 'Round 2', createdAt: 20 }, nextParsed, 20);
const roundDiff = createSnapshotCompareDiff(snapshot, nextSnapshot);
assert(roundDiff.includes('diff --git a/src/api.ts b/src/api.ts'));
assert(roundDiff.includes('+export const extra = true;'));

const risk = createDiffRiskProfile(parsed, artifact);
const report = createDiffReviewReport(artifact, parsed, snapshot, risk, impactMap);
assert(report.includes('Aixlarity Diff Review Report'));
assert(report.includes('Review Gate: ready'));
const contrastArtifact = createContrastReviewArtifact({
	id: 'contrast-1',
	taskId: 'task-1',
	sourceArtifactId: artifact.id,
	sourceArtifactName: artifact.name,
	reviewGate: diffReviewGate(artifact, parsed).label,
	riskLevel: risk.level,
	report,
	fileCount: parsed.files.length,
	hunkCount: parsed.files.reduce((count, file) => count + file.hunks.length, 0),
	beforeHash: snapshot.beforeHash,
	afterHash: snapshot.afterHash,
	createdAt: 35,
});
assert.equal(contrastArtifact.kind, 'contrast_review');
assert.equal(contrastArtifact.status, 'approved');
assert(contrastArtifact.body?.includes('Contrast Review Evidence'));
assert(contrastArtifact.body?.includes('Aixlarity Diff Review Report'));
assert.equal(normalizeArtifactKind('diff review report'), 'contrast_review');

// Contrast feedback loop: rejecting or rewriting a hunk composes a model-bound
// instruction carrying the file, hunk header, and reviewer reason so the agent can
// change direction. A reason-less reject still tells the agent the hunk was rejected,
// so the blocked review gate is never a silent dead-end.
const rewriteInstruction = composeHunkRewriteInstruction('src/api.ts', '@@ -1,2 +1,3 @@', 'prefer a named export');
assert(rewriteInstruction.includes('Rewrite only this hunk in src/api.ts'));
assert(rewriteInstruction.includes('@@ -1,2 +1,3 @@'));
assert(rewriteInstruction.includes('Reviewer note: prefer a named export'));
const rejectInstruction = composeHunkRejectionInstruction('src/api.ts', '@@ -1,2 +1,3 @@', 'this breaks the public contract');
assert(rejectInstruction.includes('I rejected this change in src/api.ts'));
assert(rejectInstruction.includes('@@ -1,2 +1,3 @@'));
assert(rejectInstruction.includes('Reason: this breaks the public contract'));
assert(rejectInstruction.includes('Revise your approach'));
const bareReject = composeHunkRejectionInstruction('src/api.ts', '@@ -1,2 +1,3 @@', '');
assert(!bareReject.includes('Reason:'));
assert(bareReject.includes('I rejected this change in src/api.ts'));
assert(bareReject.includes('Revise your approach'));

// Submitting an artifact review bundles the note + every OPEN review thread into one
// message so the agent sees all hunk-level verdicts at once; resolved threads are omitted.
const reviewFeedback = composeReviewFeedbackInstruction('API rename diff', 'tighten the naming', [
	{ id: 't1', artifactId: 'a', anchor: { kind: 'hunk', label: 'src/api.ts @@ -1', selector: 'h1' }, status: 'open', comments: [{ id: 'c1', author: 'user', body: '[hunk-rejected] breaks the public contract', createdAt: 1 }], createdAt: 1, updatedAt: 1 },
	{ id: 't2', artifactId: 'a', anchor: { kind: 'hunk', label: 'src/api.ts @@ -9', selector: 'h2' }, status: 'resolved', comments: [{ id: 'c2', author: 'user', body: '[hunk-approved] ok', createdAt: 1 }], createdAt: 1, updatedAt: 1 },
]);
assert(reviewFeedback.includes('tighten the naming'));
assert(reviewFeedback.includes('[hunk-rejected] breaks the public contract'));
assert(reviewFeedback.includes('src/api.ts @@ -1'));
assert(reviewFeedback.includes('Open review threads (1)'));
assert(!reviewFeedback.includes('[hunk-approved]'));

// Reversibility: the file watcher surfaces shell/MCP/CLI mutations in the changed-files
// row, but only real in-workspace edits — build/VCS churn and out-of-workspace paths are
// filtered out (and a prefix-sibling dir must not be mistaken for the workspace).
const wsRoot = '/work/proj';
assert.equal(isWorkspaceMutationTrackable('/work/proj/src/main.rs', wsRoot), true);
assert.equal(isWorkspaceMutationTrackable('/work/proj/node_modules/x/index.js', wsRoot), false);
assert.equal(isWorkspaceMutationTrackable('/work/proj/.git/HEAD', wsRoot), false);
assert.equal(isWorkspaceMutationTrackable('/work/proj/.aixlarity/state/mission_control.json', wsRoot), false);
assert.equal(isWorkspaceMutationTrackable('/other/place/file.txt', wsRoot), false);
assert.equal(isWorkspaceMutationTrackable('/work/proj-sibling/file.txt', wsRoot), false);
assert.equal(isWorkspaceMutationTrackable('/work/proj/a.txt', null), false);
assert.equal(isWorkspaceMutationTrackable('', wsRoot), false);

// The IDE "Edit permissions" affordance writes this starter when the file is absent;
// it must be valid JSON in the shape the runtime loader accepts (tool_rules of
// {pattern, action} with a valid action), so a freshly-created config is never invalid.
const permTemplate = JSON.parse(defaultPermissionsTemplate());
assert(Array.isArray(permTemplate.tool_rules) && permTemplate.tool_rules.length >= 1);
assert(['allow', 'ask', 'deny'].includes(permTemplate.tool_rules[0].action));
assert(typeof permTemplate.tool_rules[0].pattern === 'string' && permTemplate.tool_rules[0].pattern.length > 0);

const normalizedProvider = normalizeProviderImportProfile({
	label: 'My DeepSeek',
	family: 'openai-compatible',
	apiBase: 'https://api.deepseek.com/v1',
	apiKeyEnv: 'deepseek-key',
	model: 'deepseek-chat',
}, 'workspace', 0);
assert.equal(normalizedProvider.id, 'my-deepseek');
assert.equal(normalizedProvider.api_key_env, 'DEEPSEEK_KEY');
assert.equal(normalizedProvider.scope, 'workspace');
assert.throws(() => normalizeProviderImportProfile({
	id: 'unsafe',
	api_base: 'https://example.test/v1',
	api_key_env: 'UNSAFE_KEY',
	api_key: 'sk-secret',
	model: 'unsafe-model',
}, 'global', 1), /raw API key/);
const external = normalizeProviderImportProfile({ label: 'Codex CLI', family: 'external-cli', model: 'codex' }, 'global', 2);
assert.equal(external.api_key_env, '');
const bundle = createProviderBundle([
	{ id: 'openai-env', source_kind: 'environment', label: 'Env OpenAI' },
	{ ...normalizedProvider, source_kind: 'workspace' },
], null, 'my-deepseek', '2026-05-11T00:00:00.000Z');
assert.equal(bundle.schema, AIXLARITY_PROVIDER_BUNDLE_SCHEMA);
assert.equal(bundle.providers.length, 1);
assert(!JSON.stringify(bundle).includes('sk-secret'));

const task = {
	id: 'task-1',
	title: 'Ship review',
	prompt: 'review diff',
	status: 'running',
	progressLabel: 'Running tests',
	createdAt: 1,
	updatedAt: 2,
	artifactIds: ['artifact-diff', 'missing-artifact'],
	timeline: [{ id: 't1', kind: 'run', label: 'Run', timestamp: 1 }],
	seenEventKeys: new Set(['a', 'b']),
	turnCount: 1,
	toolCallCount: 2,
	tokenCount: 3,
};
const persistedTask = serializeTaskState(task, new Set(['artifact-diff']));
assert.equal(persistedTask.status, 'paused');
assert.deepEqual(persistedTask.artifactIds, ['artifact-diff']);

const bigAttachmentArtifact = {
	...artifact,
	kind: normalizeArtifactKind('Browser Recording'),
	id: 'artifact-browser',
	attachments: [{ mimeType: 'text/plain', dataBase64: 'x'.repeat(20) }],
};
const state = createPersistedAgentWorkspaceState({
	version: 1,
	workspace: '/workspace',
	tasks: [task],
	artifacts: [bigAttachmentArtifact],
	maxTasks: 20,
	maxArtifacts: 20,
	bodyLimit: 10_000,
	attachmentInlineLimit: 5,
	now: 42,
	truncateText: text => text,
});
assert.equal(state.savedAt, 42);
assert.equal(state.artifacts[0].attachments[0].dataBase64, undefined);
assert.equal(isPersistedAgentWorkspaceState(state, 1), true);
assert.equal(createAgentWorkspaceStateKey(1, 'workspace-id'), 'aixlarity.agentWorkspaceState.v1:workspace-id');
assert.equal(shouldPreferLocalMissionState({ ...state, savedAt: 50 }, { ...state, savedAt: 10, artifacts: [] }), true);

const evidenceBundle = createAgentEvidenceBundle({
	workspace: '/workspace',
	tasks: [task],
	artifacts: [artifact, bigAttachmentArtifact],
	selectedArtifact: artifact,
	bodyLimit: 10_000,
	attachmentInlineLimit: 100,
	nowIso: '2026-05-11T00:00:00.000Z',
	truncateText: text => text,
});
assert.equal(evidenceBundle.summary.selectedArtifactId, 'artifact-diff');
assert.equal(evidenceBundle.summary.taskCount, 1);
assert.equal(evidenceBundle.artifacts.length, 1);
assert.equal(evidenceBundle.summary.readiness.status, 'empty');
assert.equal(evidenceBundle.summary.readiness.score, 0);
assert(evidenceBundle.summary.readiness.missing.includes('Context'));
assert(evidenceBundle.summary.readiness.missing.includes('Reversibility'));

const approvalArtifact = createApprovalDecisionArtifact({
	callId: 'call-1',
	rpcId: 'rpc-1',
	taskId: 'task-1',
	toolName: 'shell',
	description: 'shell: npm test',
	argumentPreview: '{"command":"npm test"}',
	decision: 'allow',
	label: 'Allowed',
	sandbox: 'workspace-write',
	permission: 'suggest',
	impactSource: 'runtime',
	createdAt: 30,
	updatedAt: 40,
});
assert.equal(approvalArtifact.kind, 'approval_decision');
assert.equal(approvalArtifact.status, 'approved');
assert(approvalArtifact.body?.includes('Approval Decision Evidence'));
assert(approvalArtifact.body?.includes('## Consequence'));
assert(approvalArtifact.body?.includes('Command impact'));
assert(approvalArtifact.body?.includes('## Recovery'));
assert(approvalArtifact.body?.includes('Impact source: runtime gate verdict'));
assert(approvalArtifact.evidence.some(item => item.label === 'Impact source' && item.value === 'runtime gate verdict'));
assert.equal(normalizeArtifactKind('approval request'), 'approval_decision');

// Deny-with-reason: the reviewer note must survive into the audit artifact
// (body, evidence, and comments) so the denial rationale stays traceable.
const deniedArtifact = createApprovalDecisionArtifact({
	callId: 'call-2',
	toolName: 'shell',
	description: 'shell: git push origin main',
	argumentPreview: '{"command":"git push origin main"}',
	decision: 'deny',
	label: 'Denied',
	reason: 'Push from CI only — open a PR instead.',
	impactSource: 'estimate',
	createdAt: 31,
	updatedAt: 41,
});
assert.equal(deniedArtifact.status, 'rejected');
assert(deniedArtifact.body?.includes('Reviewer note: Push from CI only — open a PR instead.'));
assert(deniedArtifact.evidence.some(item => item.label === 'Reviewer note'));
assert(deniedArtifact.comments.some(comment => comment.includes('Push from CI only')));
assert(deniedArtifact.body?.includes('Impact source: IDE estimate (daemon did not assess)'));
const installApproval = createApprovalConsequenceSummary('shell', { command: 'npm install zod' }, 'workspace-write', 'ask');
assert.equal(installApproval.level, 'high');
assert.equal(installApproval.label, 'High impact');
assert(installApproval.reasons.includes('network or dependency side effect'));
const readApproval = createApprovalConsequenceSummary('read_file', { path: '/workspace/src/api.ts' }, 'read-only', 'ask');
assert.equal(readApproval.level, 'low');
assert.equal(readApproval.label, 'Low impact');
assert.equal(createApprovalConsequenceSummary('read_file', { path: '/workspace/src/api.ts' }, 'workspace-write', 'ask').level, 'low');

// High-risk command parity with the Rust gate (is_destructive_command /
// installs_with / is_remote_state_command): the IDE fallback estimate must reach
// 'high' for the same commands the runtime would, so it never under-warns when the
// daemon omits a verdict.
for (const command of [
	'rm -fr /tmp/x',
	'git clean -fd',
	'git checkout -- src/api.ts',
	'mkfs.ext4 /dev/sdb',
	'dd if=/dev/zero of=/dev/sdb',
	'npm publish',
	'brew upgrade git',
	'pip3 install requests',
	'docker push registry/app:latest',
	'gh release create v1.0.0',
]) {
	assert.equal(createApprovalConsequenceSummary('shell', { command }, 'workspace-write', 'ask').level, 'high', `expected high impact for: ${command}`);
}
// Bare-flag forms must not over-trip the destructive rule: a branch checkout is a
// routine medium-impact command, not a working-tree discard.
assert.equal(createApprovalConsequenceSummary('shell', { command: 'git checkout --track -b feat origin/feat' }, 'workspace-write', 'ask').level, 'medium');

// Runtime gate verdict mapping: approval_request RPCs carry impact_level and
// impact_reasons from the Rust classifier; the IDE must render that verdict
// with the same copy as the local estimate, and reject malformed input.
const runtimeHigh = createRuntimeApprovalConsequenceSummary('high', ['destructive operation', 'local command execution']);
assert.equal(runtimeHigh?.level, 'high');
assert.equal(runtimeHigh?.label, 'High impact');
assert(runtimeHigh?.reasons.includes('destructive operation'));
assert.equal(runtimeHigh?.recovery, installApproval.recovery);
const runtimeCommand = createRuntimeApprovalConsequenceSummary('MEDIUM', ['local command execution']);
assert.equal(runtimeCommand?.label, 'Command impact');
assert.equal(canRememberApproval(true, runtimeCommand), true);
assert.equal(canRememberApproval(false, runtimeCommand), false);
assert.equal(canRememberApproval(true, runtimeHigh), false);
assert.equal(canRememberApproval(true, undefined), false);
assert.equal(canRememberApproval('true', runtimeCommand), false);
const runtimeMutation = createRuntimeApprovalConsequenceSummary('medium', ['workspace mutation']);
assert.equal(runtimeMutation?.label, 'Workspace impact');
assert.equal(createRuntimeApprovalConsequenceSummary('low', [])?.label, 'Low impact');
assert.equal(createRuntimeApprovalConsequenceSummary('bogus', ['x']), undefined);
assert.equal(createRuntimeApprovalConsequenceSummary(undefined, undefined), undefined);
assert.equal(createRuntimeApprovalConsequenceSummary('high', 'not-an-array')?.reasons.length, 0);
const approvalBundle = createAgentEvidenceBundle({
	workspace: '/workspace',
	tasks: [{ ...task, artifactIds: [approvalArtifact.id] }],
	artifacts: [approvalArtifact],
	selectedArtifact: approvalArtifact,
	bodyLimit: 10_000,
	attachmentInlineLimit: 100,
	nowIso: '2026-05-11T00:00:00.000Z',
	truncateText: text => text,
});
assert.equal(approvalBundle.artifacts[0].kind, 'approval_decision');
assert.equal(approvalBundle.summary.readiness.status, 'partial');
assert.equal(approvalBundle.summary.readiness.score, 25);
assert.deepEqual(approvalBundle.summary.readiness.present, ['Consequence']);

const contextArtifact = createContextEvidenceArtifact({
	id: 'context-1',
	taskId: 'task-1',
	prompt: 'review diff',
	workspace: '/workspace',
	activeFile: '/workspace/src/api.ts',
	cursorLine: 12,
	selectedTextPreview: 'export class Harness {}',
	attachmentCount: 1,
	provider: 'OpenAI',
	mode: 'Planning',
	persona: 'CodeReviewer',
	skill: 'code-review',
	sandbox: 'workspace-write',
	permission: 'suggest',
	createdAt: 25,
});
assert.equal(contextArtifact.kind, 'context_bundle');
assert(contextArtifact.body?.includes('Context Evidence'));
assert(contextArtifact.body?.includes('Runtime Boundary'));
assert.equal(normalizeArtifactKind('IDE context'), 'context_bundle');
const contextHarness = createHumanHarnessReadiness({
	...task,
	prompt: 'review diff',
	artifactIds: [contextArtifact.id],
}, [contextArtifact]);
assert.equal(contextHarness.dimensions.find(item => item.id === 'context')?.satisfied, true);

const diagnosticsArtifact = createDiagnosticsContextArtifact({
	id: 'diagnostics-1',
	taskId: 'task-1',
	workspace: '/workspace',
	activeFile: '/workspace/src/api.ts',
	diagnostics: [
		'# IDE Problems',
		'- Error [ts] (TS2304) /workspace/src/api.ts:12:7 - Cannot find name Harness',
	].join('\n'),
	diagnosticCount: 1,
	createdAt: 28,
});
assert.equal(diagnosticsArtifact.kind, 'context_bundle');
assert.equal(diagnosticsArtifact.name, 'Diagnostics Context');
assert(diagnosticsArtifact.body?.includes('Diagnostics Context Evidence'));
assert(diagnosticsArtifact.body?.includes('Cannot find name Harness'));
const diagnosticsHarness = createHumanHarnessReadiness({
	...task,
	prompt: 'fix IDE Problems diagnostics',
	artifactIds: [diagnosticsArtifact.id],
}, [diagnosticsArtifact]);
assert.equal(diagnosticsHarness.dimensions.find(item => item.id === 'context')?.satisfied, true);

const checkpointArtifact = createCheckpointEvidenceArtifact({
	id: 'checkpoint-1',
	taskId: 'task-1',
	taskTitle: 'Ship review',
	checkpointPath: '/tmp/aixlarity/checkpoint.md',
	sandbox: 'workspace-write',
	permission: 'suggest',
	createdAt: 50,
});
assert.equal(checkpointArtifact.kind, 'checkpoint');
assert(checkpointArtifact.body?.includes('Reversibility Evidence'));
assert(checkpointArtifact.body?.includes('Local History revert'));
assert.equal(normalizeArtifactKind('rollback plan'), 'checkpoint');

const diffWithoutTestEvidence = {
	...artifact,
	evidence: [],
};
const runtimeWithoutTestEvidence = {
	...bigAttachmentArtifact,
	evidence: [{ label: 'Browser', value: 'recording captured' }],
};
const partialPassport = createTaskVerificationPassport(task, [diffWithoutTestEvidence, runtimeWithoutTestEvidence]);
assert.equal(partialPassport.status, 'partial');
assert(partialPassport.missing.includes('plan'));
assert(partialPassport.missing.includes('tests'));
assert(partialPassport.missing.includes('review'));

const planArtifact = {
	...artifact,
	id: 'artifact-plan',
	name: 'Implementation Plan',
	kind: 'implementation_plan',
	status: 'approved',
	summary: 'Plan approved.',
	body: 'Plan the change.',
	reviewThreads: [],
};
const testArtifact = {
	...artifact,
	id: 'artifact-test',
	name: 'Test Report',
	kind: 'test_report',
	status: 'approved',
	summary: 'All tests passed.',
	body: 'npm test passed',
	reviewThreads: [],
};
const browserArtifact = {
	...bigAttachmentArtifact,
	id: 'artifact-browser-ready',
	kind: 'browser_recording',
	status: 'approved',
	reviewThreads: [],
};
const approvedDiffArtifact = {
	...artifact,
	status: 'approved',
};
const taskWithApprovalEvidence = {
	...task,
	status: 'completed',
	artifactIds: [approvedDiffArtifact.id, approvalArtifact.id],
};
const approvalHarness = createHumanHarnessReadiness(taskWithApprovalEvidence, [approvedDiffArtifact, approvalArtifact]);
assert.equal(approvalHarness.dimensions.find(item => item.id === 'consequence')?.satisfied, true);

const readyArtifacts = [contextArtifact, planArtifact, approvedDiffArtifact, contrastArtifact, testArtifact, browserArtifact, checkpointArtifact];
const readyPassport = createTaskVerificationPassport({
	...task,
	status: 'completed',
	sandbox: 'workspace-write',
	permission: 'suggest',
	artifactIds: readyArtifacts.map(item => item.id),
}, readyArtifacts);
assert.equal(readyPassport.status, 'ready');
assert.equal(readyPassport.score, 100);
const readyMarkdown = createTaskVerificationMarkdown(readyPassport, task, readyArtifacts);
assert(readyMarkdown.includes('Aixlarity Task Verification Passport'));
assert(readyMarkdown.includes('Human Harness Audit'));
assert(readyMarkdown.includes('## Human Harness'));
assert(readyMarkdown.includes('## Task Boundary'));
assert(readyMarkdown.includes('## Decision Trail'));
assert(readyMarkdown.includes('Context Passport'));
assert(readyMarkdown.includes('Contrast Review'));
assert(readyMarkdown.includes('Reversibility Checkpoint'));
assert.equal(readyPassport.humanHarness.status, 'ready');
assert.equal(readyPassport.humanHarness.dimensions.length, 4);
assert.equal(readyPassport.humanHarness.dimensions.find(item => item.id === 'contrast')?.satisfied, true);
assert.equal(readyPassport.humanHarness.dimensions.find(item => item.id === 'reversibility')?.satisfied, true);
assert(readyPassport.humanHarness.dimensions.find(item => item.id === 'context')?.evidence.some(item => item.includes('Context Passport')));
const readyBundleArtifacts = [...readyArtifacts, approvalArtifact];
const readyBundle = createAgentEvidenceBundle({
	workspace: '/workspace',
	tasks: [{ ...task, status: 'completed', artifactIds: readyBundleArtifacts.map(item => item.id) }],
	artifacts: readyBundleArtifacts,
	bodyLimit: 10_000,
	attachmentInlineLimit: 100,
	nowIso: '2026-05-11T00:00:00.000Z',
	truncateText: text => text,
});
assert.equal(readyBundle.summary.readiness.status, 'ready');
assert.equal(readyBundle.summary.readiness.score, 100);
assert.deepEqual(readyBundle.summary.readiness.missing, []);
assert.deepEqual(
	readyBundle.summary.readiness.dimensions.map(item => [item.id, item.satisfied]),
	[
		['context', true],
		['contrast', true],
		['consequence', true],
		['reversibility', true],
	],
);

const auditArtifact = createHumanHarnessAuditArtifact({
	id: 'human-harness-audit-task-1',
	taskId: 'task-1',
	taskTitle: task.title,
	status: readyPassport.status,
	score: readyPassport.score,
	humanHarnessScore: readyPassport.humanHarness.score,
	summary: readyPassport.summary,
	body: readyMarkdown,
	artifactCount: readyPassport.artifactCount,
	missing: readyPassport.missing,
	blockers: readyPassport.blockers,
	createdAt: 60,
});
assert.equal(auditArtifact.kind, 'human_harness_audit');
assert.equal(auditArtifact.status, 'approved');
assert(auditArtifact.body?.includes('Human Harness Audit'));
assert.equal(normalizeArtifactKind('task verification passport'), 'human_harness_audit');

const auditOnlyPassport = createTaskVerificationPassport({
	...task,
	status: 'completed',
	artifactIds: [auditArtifact.id],
}, [auditArtifact]);
assert.equal(auditOnlyPassport.status, 'empty');
assert.equal(auditOnlyPassport.artifactCount, 0);
assert.equal(auditOnlyPassport.humanHarness.dimensions.find(item => item.id === 'contrast')?.satisfied, false);
assert.equal(createEvidenceBundleReadiness([auditArtifact]).status, 'empty');

const unsafeDiffArtifact = {
	...approvedDiffArtifact,
	evidence: [],
	reviewThreads: [],
	comments: [],
};
const unsafeHarness = createHumanHarnessReadiness({
	...task,
	status: 'completed',
	permission: 'full-auto',
	artifactIds: [unsafeDiffArtifact.id],
}, [unsafeDiffArtifact]);
assert.equal(unsafeHarness.status, 'blocked');
assert(unsafeHarness.blockers.some(blocker => blocker.includes('Full-auto')));

const blockedPassport = createTaskVerificationPassport(task, [{ ...artifact, status: 'rejected' }]);
assert.equal(blockedPassport.status, 'blocked');
assert(blockedPassport.blockers.some(blocker => blocker.includes('rejected')));

const knowledgePolicy = normalizeKnowledgePolicy({
	activationMode: 'glob',
	globPattern: 'src/**/*.ts',
	ledgerEnabled: true,
	rulesEnabled: true,
	memoryEnabled: false,
	reviewRequired: true,
});
const knowledgeLedger = createKnowledgeLedger({
	rules: [{ name: 'AGENTS.md', path: 'AGENTS.md', bytes: 120, preview: 'Use tests.' }],
	workflows: [{ name: 'review.toml', path: 'commands/review.toml', bytes: 80 }],
	memories: [{ name: 'MEMORY.md', path: '.aixlarity/MEMORY.md', bytes: 64 }],
	mcpServers: [{ name: 'mcp.json', path: '.aixlarity/mcp.json', bytes: 32 }],
}, knowledgePolicy);
assert.equal(knowledgeLedger.schema, 'aixlarity.knowledge_ledger.v1');
assert.equal(knowledgeLedger.summary.total, 4);
assert.equal(knowledgeLedger.summary.enabled, 3);
assert.equal(knowledgeLedger.entries.find(entry => entry.kind === 'rule')?.activationMode, 'glob');
assert.equal(knowledgeLedger.entries.find(entry => entry.kind === 'memory')?.enabled, false);
// Permission rules (.aixlarity/permissions.json) surface as always-enforced audit
// entries: the Rust gate enforces them regardless of the knowledge policy, so they
// are NOT silenced by the ledger toggle (you cannot disable a deny rule from the UI).
const permissionLedger = createKnowledgeLedger({
	permissions: [{ name: 'permissions.json', path: '.aixlarity/permissions.json', bytes: 96 }],
}, normalizeKnowledgePolicy({ ledgerEnabled: false }));
assert.equal(permissionLedger.summary.permissions, 1);
const permissionEntry = permissionLedger.entries.find(entry => entry.kind === 'permission');
assert(permissionEntry);
assert.equal(permissionEntry.enabled, true);
const disabledLedger = createKnowledgeLedger({ rules: [{ name: 'AGENTS.md', path: 'AGENTS.md' }] }, normalizeKnowledgePolicy({ ledgerEnabled: false }));
assert.equal(disabledLedger.summary.enabled, 0);
const knowledgeBundle = createKnowledgeLedgerBundle(knowledgeLedger, '2026-05-11T00:00:00.000Z');
assert.equal(knowledgeBundle.exportedAt, '2026-05-11T00:00:00.000Z');
assert.equal(knowledgeBundle.entries[0].reviewRequired, true);

// Onboarding model: presets must write through to real runtime values so the
// simple control never invents a safety posture the harness cannot enforce.
const presets = safetyPresets();
assert.equal(presets.length, 3);
const validSandboxes = new Set(['off', 'read-only', 'workspace-write', 'container']);
const validPermissions = new Set(['suggest', 'auto-edit', 'full-auto']);
for (const preset of presets) {
	assert(validSandboxes.has(preset.sandbox), `preset ${preset.id} sandbox`);
	assert(validPermissions.has(preset.permission), `preset ${preset.id} permission`);
	assert(preset.label.length > 0 && preset.description.length > 0);
	// Round-trip: applying a preset and reading the state back must find it.
	assert.equal(matchSafetyPreset(preset.sandbox, preset.permission)?.id, preset.id);
}
// The three presets cover distinct permission levels (review → assist → auto).
assert.equal(new Set(presets.map(preset => preset.permission)).size, 3);
// Unknown combinations must surface as Custom, never mislabeled as a preset.
assert.equal(matchSafetyPreset('off', 'full-auto'), undefined);
assert.equal(safetyPresetSummaryLabel('off', 'full-auto'), 'Custom Safety');
assert.equal(safetyPresetSummaryLabel('workspace-write', 'suggest'), 'Review Everything');
// Mutating the returned arrays must not corrupt the source definitions.
const mutated = safetyPresets();
mutated[0].sandbox = 'off';
assert.equal(safetyPresets()[0].sandbox, 'workspace-write');
const starters = starterPrompts();
assert(starters.length >= 3 && starters.length <= 6);
for (const starter of starters) {
	assert(starter.label.length > 0 && starter.label.length <= 40);
	assert(starter.prompt.length >= 20, `starter "${starter.label}" prompt too short to be self-contained`);
}

console.log(JSON.stringify({
	ok: true,
	checks: [
		'diff parser computes files, hunks, impact map, snapshots, reports, and review gates',
		'diff-hunk reject and rewrite reviews flow back to the agent as correctable instructions',
		'submitting an artifact review bundles open hunk verdicts into one feedback message to the agent',
		'file-watcher surfaces in-workspace shell/MCP mutations in the changed-files row while filtering build/VCS noise',
		'default permissions.json template is valid runtime-loadable JSON (tool_rules of pattern+action)',
		'approval consequence estimate reaches high impact for destructive, install, and remote-state commands (Rust gate parity)',
		'approval decision artifacts record whether the impact verdict came from the runtime gate or the IDE estimate',
		'provider import/export normalizes scopes and rejects raw API keys',
		'artifact persistence stores context, diagnostics, approval, and checkpoint evidence',
		'mission control state selection and storage keys are deterministic',
		'task verification passports compute product and human-harness readiness',
		'knowledge ledger policies produce reviewable, exportable, disableable learning state',
		'permission rules surface in the knowledge ledger as always-enforced audit entries',
		'onboarding safety presets and starter prompts stay aligned with runtime values',
	],
}, null, 2));
