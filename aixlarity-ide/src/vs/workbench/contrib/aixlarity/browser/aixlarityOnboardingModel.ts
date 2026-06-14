/**
 * Beginner-facing simplification model: safety presets and starter prompts.
 *
 * Why presets? The raw controls expose sandbox (4 values) x permission (3
 * values) x persona (9 values) — a 100+ way decision before a beginner types
 * a first prompt. A preset collapses the two safety axes into three plain-
 * language postures while writing through to the exact same runtime values,
 * so nothing about the harness contract changes — only how it is presented.
 * Advanced controls stay one click away (progressive disclosure, same pattern
 * skills use for context).
 *
 * Pure data module: no DOM imports, so contract tests can load it in Node.
 */

export type SafetyPresetId = 'review' | 'assist' | 'auto';

export interface SafetyPreset {
	id: SafetyPresetId;
	label: string;
	description: string;
	icon: string;
	sandbox: string;
	permission: string;
}

export interface StarterPrompt {
	label: string;
	icon: string;
	prompt: string;
}

const PRESETS: SafetyPreset[] = [
	{
		id: 'review',
		label: 'Review Everything',
		description: 'The agent suggests; you approve each edit and command before it runs.',
		icon: 'eye',
		sandbox: 'workspace-write',
		permission: 'suggest',
	},
	{
		id: 'assist',
		label: 'Edit Freely, Ask to Run',
		description: 'File edits apply automatically; commands and risky actions ask first.',
		icon: 'edit',
		sandbox: 'workspace-write',
		permission: 'auto-edit',
	},
	{
		id: 'auto',
		label: 'Work Independently',
		description: 'Runs on its own inside this folder; destructive or external actions still ask.',
		icon: 'rocket',
		sandbox: 'workspace-write',
		permission: 'full-auto',
	},
];

export function safetyPresets(): SafetyPreset[] {
	return PRESETS.map(preset => ({ ...preset }));
}

/**
 * Reverse lookup so the simple control can describe whatever state the
 * advanced dropdowns (or a restored session) put the runtime in. Returns
 * undefined for combinations no preset covers — the UI shows "Custom" rather
 * than mislabeling a looser posture as a safer one.
 */
export function matchSafetyPreset(sandbox: string, permission: string): SafetyPreset | undefined {
	const normalizedSandbox = String(sandbox || '').trim().toLowerCase();
	const normalizedPermission = String(permission || '').trim().toLowerCase();
	return PRESETS.map(preset => ({ ...preset })).find(
		preset => preset.sandbox === normalizedSandbox && preset.permission === normalizedPermission
	);
}

export function safetyPresetSummaryLabel(sandbox: string, permission: string): string {
	return matchSafetyPreset(sandbox, permission)?.label ?? 'Custom Safety';
}

/**
 * First-run prompt chips. They fill the input instead of auto-sending: the
 * human-harness Context principle says people decide better when they form
 * the request before the agent acts, and a beginner should always see what
 * is about to be sent. Read-mostly intents keep the first experience safe.
 */
export function starterPrompts(): StarterPrompt[] {
	return [
		{
			label: 'Explain this project',
			icon: 'book',
			prompt: 'Explain what this project does and how the code is organized. Do not change any files.',
		},
		{
			label: 'Review my changes',
			icon: 'diff',
			prompt: 'Review my current uncommitted changes and point out bugs or risks before I commit. Do not change any files.',
		},
		{
			label: 'Fix a problem',
			icon: 'wrench',
			prompt: 'Look at the Problems diagnostics in the active file, pick the most important one, explain the root cause, and propose the smallest safe fix.',
		},
		{
			label: 'Add a missing test',
			icon: 'beaker',
			prompt: 'Find one important function in this project that lacks test coverage and add a focused test for it. Run the test afterwards.',
		},
	];
}
