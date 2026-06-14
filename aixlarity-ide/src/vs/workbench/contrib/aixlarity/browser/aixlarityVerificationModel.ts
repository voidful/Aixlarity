import type { AgentArtifactKind, AgentArtifactState, AgentTaskState } from './aixlarityArtifactModel.js';

export type TaskVerificationStatus = 'empty' | 'partial' | 'blocked' | 'ready';
export type TaskVerificationStepId = 'plan' | 'diff' | 'tests' | 'runtime' | 'review';
export type HumanHarnessDimensionId = 'context' | 'contrast' | 'consequence' | 'reversibility';

export interface TaskVerificationStep {
	id: TaskVerificationStepId;
	label: string;
	satisfied: boolean;
	blocked: boolean;
	detail: string;
}

export interface TaskVerificationPassport {
	taskId: string;
	status: TaskVerificationStatus;
	score: number;
	summary: string;
	steps: TaskVerificationStep[];
	humanHarness: HumanHarnessReadiness;
	missing: string[];
	blockers: string[];
	artifactCount: number;
	updatedAt: number;
}

export interface HumanHarnessDimension {
	id: HumanHarnessDimensionId;
	label: string;
	satisfied: boolean;
	blocked: boolean;
	detail: string;
	evidence: string[];
}

export interface HumanHarnessReadiness {
	status: TaskVerificationStatus;
	score: number;
	summary: string;
	dimensions: HumanHarnessDimension[];
	missing: string[];
	blockers: string[];
}

const STEP_LABELS: Record<TaskVerificationStepId, string> = {
	plan: 'Plan',
	diff: 'Diff',
	tests: 'Tests',
	runtime: 'Runtime',
	review: 'Review',
};

const HUMAN_HARNESS_LABELS: Record<HumanHarnessDimensionId, string> = {
	context: 'Context',
	contrast: 'Contrast',
	consequence: 'Consequence',
	reversibility: 'Reversibility',
};

export function createTaskVerificationPassport(task: AgentTaskState, artifacts: AgentArtifactState[]): TaskVerificationPassport {
	const taskArtifactIds = new Set(task.artifactIds);
	const taskArtifacts = artifacts.filter(artifact => artifact.taskId === task.id || taskArtifactIds.has(artifact.id));
	const sourceArtifacts = taskArtifacts.filter(artifact => artifact.kind !== 'human_harness_audit');
	const rejected = sourceArtifacts.filter(artifact => artifact.status === 'rejected');
	const openThreads = sourceArtifacts.reduce((count, artifact) => count + artifact.reviewThreads.filter(thread => thread.status !== 'resolved').length, 0);
	const needsReview = sourceArtifacts.filter(artifact => artifact.status === 'needs_review').length;
	const kinds = new Set(sourceArtifacts.map(artifact => artifact.kind));
	const hasKind = (...targets: AgentArtifactKind[]) => targets.some(kind => kinds.has(kind));
	const hasTestEvidence = sourceArtifacts.some(artifact =>
		artifact.kind === 'test_report'
		|| evidenceText(artifact).some(text => /\b(test|pytest|vitest|jest|cargo test|npm test|pnpm test|passed|green)\b/i.test(text))
	);
	const hasRuntimeEvidence = hasKind('browser_recording', 'screenshot', 'terminal_transcript');
	const humanHarness = createHumanHarnessReadiness(task, sourceArtifacts);
	const blockers: string[] = [];
	if (task.status === 'failed') {
		blockers.push('task failed');
	}
	if (rejected.length > 0) {
		blockers.push(`${rejected.length} rejected artifact${rejected.length === 1 ? '' : 's'}`);
	}
	if (openThreads > 0) {
		blockers.push(`${openThreads} open review thread${openThreads === 1 ? '' : 's'}`);
	}
	blockers.push(...humanHarness.blockers);

	const steps: TaskVerificationStep[] = [
		step('plan', hasKind('implementation_plan', 'task_list'), false, hasKind('implementation_plan', 'task_list') ? 'Plan evidence captured.' : 'Missing implementation plan or task list.'),
		step('diff', hasKind('code_diff', 'file_change'), false, hasKind('code_diff', 'file_change') ? 'Code change evidence captured.' : 'Missing diff or file-change artifact.'),
		step('tests', hasTestEvidence, false, hasTestEvidence ? 'Test evidence captured.' : 'Missing test report or test command evidence.'),
		step('runtime', hasRuntimeEvidence, false, hasRuntimeEvidence ? 'Runtime evidence captured.' : 'Missing browser, screenshot, terminal, or replay evidence.'),
		step('review', sourceArtifacts.length > 0 && rejected.length === 0 && openThreads === 0 && needsReview === 0, blockers.length > 0, reviewDetail(sourceArtifacts.length, needsReview, rejected.length, openThreads)),
	];
	const satisfiedCount = steps.filter(item => item.satisfied).length;
	const missing = steps.filter(item => !item.satisfied).map(item => item.label.toLowerCase());
	const harnessSatisfiedCount = humanHarness.dimensions.filter(item => item.satisfied).length;
	const totalChecks = steps.length + humanHarness.dimensions.length;
	const score = Math.round(((satisfiedCount + harnessSatisfiedCount) / totalChecks) * 100);
	const status: TaskVerificationStatus = sourceArtifacts.length === 0
		? 'empty'
		: blockers.length > 0
			? 'blocked'
			: satisfiedCount === steps.length && harnessSatisfiedCount === humanHarness.dimensions.length
				? 'ready'
				: 'partial';
	return {
		taskId: task.id,
		status,
		score,
		summary: verificationSummary(status, missing, blockers, humanHarness.missing),
		steps,
		humanHarness,
		missing,
		blockers,
		artifactCount: sourceArtifacts.length,
		updatedAt: Math.max(task.updatedAt, ...taskArtifacts.map(artifact => artifact.updatedAt), 0),
	};
}

export function createTaskVerificationMarkdown(passport: TaskVerificationPassport, task: AgentTaskState, artifacts: AgentArtifactState[]): string {
	const sourceArtifacts = artifacts.filter(artifact => artifact.kind !== 'human_harness_audit');
	const taskBoundary = [
		`Task ID: ${task.id}`,
		`Task: ${task.title}`,
		task.workspace ? `Workspace: ${task.workspace}` : '',
		task.provider ? `Provider: ${task.provider}` : '',
		task.model ? `Model: ${task.model}` : '',
		task.mode ? `Mode: ${task.mode}` : '',
		task.sandbox ? `Sandbox: ${task.sandbox}` : '',
		task.permission ? `Permission: ${task.permission}` : '',
		task.checkpoint ? 'Checkpoint: enabled' : '',
		`Prompt: ${singleLine(task.prompt, 400)}`,
	].filter(Boolean);
	const timeline = task.timeline
		.filter(item => /approval|checkpoint|review|diff|test|run|complete|fail|stop|submit|artifact/i.test(`${item.kind} ${item.label}`))
		.slice(-12)
		.map(item => `- ${new Date(item.timestamp).toISOString()} ${item.label}${item.detail ? `: ${singleLine(item.detail, 220)}` : ''}`);
	const lines = [
		'# Aixlarity Task Verification Passport',
		'',
		'Human Harness Audit',
		'',
		`Task: ${task.title}`,
		`Status: ${passport.status}`,
		`Score: ${passport.score}%`,
		`Human Harness Score: ${passport.humanHarness.score}%`,
		`Summary: ${passport.summary}`,
		'',
		'## Task Boundary',
		...taskBoundary,
		'',
		'## Product Checks',
		...passport.steps.map(step => `- ${step.satisfied ? '[x]' : '[ ]'} ${step.label}: ${step.detail}`),
		'',
		'## Human Harness',
		...passport.humanHarness.dimensions.flatMap(formatHumanHarnessDimension),
		'',
		'## Decision Trail',
		...(timeline.length > 0 ? timeline : ['- No approval, review, checkpoint, or runtime timeline events captured yet.']),
		'',
		'## Source Artifacts',
		...(sourceArtifacts.length > 0 ? sourceArtifacts.slice().sort((a, b) => a.createdAt - b.createdAt).flatMap(formatArtifactAuditLines) : ['- No source artifacts captured yet.']),
	];
	if (passport.blockers.length > 0) {
		lines.splice(10, 0, '', '## Blockers', ...passport.blockers.map(blocker => `- ${blocker}`));
	}
	const missing = [...passport.missing, ...passport.humanHarness.missing.map(item => `harness ${item}`)];
	if (missing.length > 0) {
		lines.splice(passport.blockers.length > 0 ? 14 + passport.blockers.length : 10, 0, '', '## Missing Evidence', ...missing.map(item => `- ${item}`));
	}
	return lines.join('\n');
}

export function createHumanHarnessReadiness(task: AgentTaskState, artifacts: AgentArtifactState[]): HumanHarnessReadiness {
	const allText = [
		task.title,
		task.prompt,
		task.workspace || '',
		task.provider || '',
		task.model || '',
		task.mode || '',
		task.sandbox || '',
		task.permission || '',
		...task.timeline.flatMap(item => [item.kind, item.label, item.detail || '']),
		...artifacts.flatMap(artifact => evidenceText(artifact)),
	].join('\n');
	const kindSet = new Set(artifacts.map(artifact => artifact.kind));
	const hasArtifactKind = (...kinds: AgentArtifactKind[]) => kinds.some(kind => kindSet.has(kind));
	const artifactsByKind = (...kinds: AgentArtifactKind[]) => artifacts.filter(artifact => kinds.includes(artifact.kind)).map(formatArtifactEvidenceLabel);
	const timelineEvidence = (pattern: RegExp) => task.timeline
		.filter(item => pattern.test(`${item.kind} ${item.label} ${item.detail || ''}`))
		.slice(-3)
		.map(item => `${item.label}${item.detail ? `: ${singleLine(item.detail, 120)}` : ''}`);
	const hasApprovalTrail = task.timeline.some(item => item.kind === 'approval_request' || item.kind === 'approval_response')
		|| /\bapproval(_request|_response)?\b|\bapproved\b|\bpermission\b|\bsandbox\b|\brisk\b/i.test(allText);
	const hasCheckpointTrail = !!task.checkpoint
		|| hasArtifactKind('checkpoint')
		|| task.timeline.some(item => /checkpoint|revert|rollback|resume|retry/i.test(`${item.kind} ${item.label} ${item.detail || ''}`))
		|| /\b(checkpoint|revert|rollback|restore|snapshot|before snapshot|history revert)\b/i.test(allText);
	const hasContrastReview = hasArtifactKind('contrast_review')
		|| artifacts.some(artifact => artifact.reviewThreads.length > 0)
		|| /\b(contrast review|diff review report|review gate|compare rounds|alternative|hunk-(approved|rejected|rewrite|comment))\b/i.test(allText);
	const hasHighRiskAuto = hasArtifactKind('code_diff', 'file_change')
		&& /\bfull[- ]?auto\b/i.test(`${task.permission || ''} ${task.mode || ''}`)
		&& !hasApprovalTrail;
	const contextEvidence = compactEvidence([
		...artifactsByKind('context_bundle', 'implementation_plan', 'task_list'),
		task.workspace ? `Workspace: ${task.workspace}` : '',
		task.provider ? `Provider: ${task.provider}` : '',
		task.mode ? `Mode: ${task.mode}` : '',
	]);
	const contrastEvidence = compactEvidence([
		...artifactsByKind('contrast_review'),
		...artifacts.filter(artifact => artifact.reviewThreads.length > 0).map(artifact => `${artifact.name}: ${artifact.reviewThreads.length} review thread(s)`),
		...timelineEvidence(/review|diff|hunk|compare|contrast/i),
	]);
	const consequenceEvidence = compactEvidence([
		...artifactsByKind('approval_decision'),
		task.sandbox ? `Sandbox: ${task.sandbox}` : '',
		task.permission ? `Permission: ${task.permission}` : '',
		...timelineEvidence(/approval|permission|sandbox|risk/i),
	]);
	const reversibilityEvidence = compactEvidence([
		...artifactsByKind('checkpoint'),
		task.checkpoint ? 'Task checkpoint flag captured' : '',
		...timelineEvidence(/checkpoint|revert|rollback|restore|snapshot|resume/i),
	]);
	const dimensions: HumanHarnessDimension[] = [
		humanDimension(
			'context',
			(hasArtifactKind('context_bundle') || hasArtifactKind('implementation_plan', 'task_list')) && !!task.prompt.trim(),
			false,
			hasArtifactKind('context_bundle')
				? 'Task goal, IDE context, and runtime boundary captured.'
				: hasArtifactKind('implementation_plan', 'task_list')
					? 'Task goal and plan context captured.'
					: 'Missing context passport, plan, or task-list artifact before execution.',
			contextEvidence
		),
		humanDimension(
			'contrast',
			hasContrastReview,
			false,
			hasArtifactKind('contrast_review')
				? 'Contrast review report and hunk gate evidence captured.'
				: hasContrastReview
					? 'Review thread, comparison, or hunk decision evidence captured.'
					: 'Missing contrast review, comparison report, or hunk decision evidence.',
			contrastEvidence
		),
		humanDimension(
			'consequence',
			hasArtifactKind('approval_decision') || hasApprovalTrail || !!task.sandbox || !!task.permission,
			hasHighRiskAuto,
			hasHighRiskAuto
				? 'Full-auto code changes need approval or risk evidence.'
				: 'Sandbox, permission, approval artifact, or risk evidence captured.',
			consequenceEvidence
		),
		humanDimension(
			'reversibility',
			hasCheckpointTrail,
			false,
			hasCheckpointTrail
				? 'Checkpoint, snapshot, or revert path captured.'
				: 'Missing checkpoint, snapshot, or revert evidence.',
			reversibilityEvidence
		),
	];
	const missing = dimensions.filter(item => !item.satisfied).map(item => item.label.toLowerCase());
	const blockers = dimensions.filter(item => item.blocked).map(item => item.detail);
	const score = Math.round((dimensions.filter(item => item.satisfied).length / dimensions.length) * 100);
	const status: TaskVerificationStatus = artifacts.length === 0
		? 'empty'
		: blockers.length > 0
			? 'blocked'
			: score === 100
				? 'ready'
				: 'partial';
	return {
		status,
		score,
		summary: humanHarnessSummary(status, missing, blockers),
		dimensions,
		missing,
		blockers,
	};
}

function step(id: TaskVerificationStepId, satisfied: boolean, blocked: boolean, detail: string): TaskVerificationStep {
	return {
		id,
		label: STEP_LABELS[id],
		satisfied,
		blocked,
		detail,
	};
}

function evidenceText(artifact: AgentArtifactState): string[] {
	return [
		artifact.name,
		artifact.summary,
		artifact.body || '',
		...artifact.evidence.flatMap(item => [item.label, item.value]),
	];
}

function humanDimension(id: HumanHarnessDimensionId, satisfied: boolean, blocked: boolean, detail: string, evidence: string[] = []): HumanHarnessDimension {
	return {
		id,
		label: HUMAN_HARNESS_LABELS[id],
		satisfied,
		blocked,
		detail,
		evidence: compactEvidence(evidence),
	};
}

function formatHumanHarnessDimension(item: HumanHarnessDimension): string[] {
	const lines = [`- ${item.satisfied ? '[x]' : '[ ]'} ${item.label}: ${item.detail}`];
	if (item.evidence.length > 0) {
		lines.push(`  Evidence: ${item.evidence.map(value => singleLine(value, 140)).join('; ')}`);
	}
	return lines;
}

function formatArtifactAuditLines(artifact: AgentArtifactState): string[] {
	const lines = [`- ${artifact.name} (${artifact.kind}, ${artifact.status}): ${singleLine(artifact.summary || 'No summary.', 220)}`];
	if (artifact.path) {
		lines.push(`  Path: ${artifact.path}`);
	}
	if (artifact.evidence.length > 0) {
		lines.push(`  Evidence: ${artifact.evidence.slice(0, 8).map(item => `${item.label}=${singleLine(item.value, 120)}`).join('; ')}`);
	}
	if (artifact.reviewThreads.length > 0) {
		const open = artifact.reviewThreads.filter(thread => thread.status !== 'resolved').length;
		lines.push(`  Review threads: ${artifact.reviewThreads.length - open}/${artifact.reviewThreads.length} resolved`);
	}
	return lines;
}

function formatArtifactEvidenceLabel(artifact: AgentArtifactState): string {
	return `${artifact.name} (${artifact.kind}, ${artifact.status})`;
}

function compactEvidence(items: string[]): string[] {
	const seen = new Set<string>();
	const result: string[] = [];
	for (const item of items) {
		const value = singleLine(item, 180);
		if (!value || seen.has(value)) {
			continue;
		}
		seen.add(value);
		result.push(value);
	}
	return result.slice(0, 8);
}

function singleLine(value: string | undefined, maxLength: number): string {
	const text = String(value || '').replace(/\s+/g, ' ').trim();
	if (text.length <= maxLength) {
		return text;
	}
	return `${text.slice(0, Math.max(0, maxLength - 12)).trimEnd()}...`;
}

function humanHarnessSummary(status: TaskVerificationStatus, missing: string[], blockers: string[]): string {
	if (status === 'ready') {
		return 'Human decision harness complete.';
	}
	if (status === 'blocked') {
		return `Human harness blocked: ${blockers.join(', ')}.`;
	}
	if (status === 'empty') {
		return 'No human harness evidence yet.';
	}
	return `Human harness missing: ${missing.join(', ')}.`;
}

function reviewDetail(artifactCount: number, needsReview: number, rejected: number, openThreads: number): string {
	if (artifactCount === 0) {
		return 'No artifacts to review yet.';
	}
	if (rejected > 0) {
		return `${rejected} artifact${rejected === 1 ? '' : 's'} rejected.`;
	}
	if (openThreads > 0) {
		return `${openThreads} open review thread${openThreads === 1 ? '' : 's'} remaining.`;
	}
	if (needsReview > 0) {
		return `${needsReview} artifact${needsReview === 1 ? '' : 's'} waiting for review.`;
	}
	return 'All reviewable artifacts are approved or informational.';
}

function verificationSummary(status: TaskVerificationStatus, missing: string[], blockers: string[], harnessMissing: string[] = []): string {
	if (status === 'ready') {
		return 'Ready to submit.';
	}
	if (status === 'blocked') {
		const allMissing = [...missing, ...harnessMissing.map(item => `harness ${item}`)];
		return `Blocked: ${blockers.join(', ')}.${allMissing.length > 0 ? ` Missing: ${allMissing.join(', ')}.` : ''}`;
	}
	if (status === 'empty') {
		return 'No verification evidence yet.';
	}
	const allMissing = [...missing, ...harnessMissing.map(item => `harness ${item}`)];
	return `Missing: ${allMissing.join(', ')}.`;
}
