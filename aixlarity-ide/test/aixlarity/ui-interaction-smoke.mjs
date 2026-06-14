import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { _electron } from '@playwright/test';

const testDir = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(testDir, '../..');
const repoRoot = path.resolve(root, '..');
const electronPath = resolveElectronPath(root);
const aixlarityBin = resolveAixlarityBinary(repoRoot);
const screenshotsDir = path.join(root, '.build', 'aixlarity-ui-smoke');

function resolveElectronPath(rootPath) {
	const product = JSON.parse(fs.readFileSync(path.join(rootPath, 'product.json'), 'utf8'));
	if (process.platform === 'darwin') {
		return path.join(rootPath, '.build', 'electron', `${product.nameLong}.app`, 'Contents', 'MacOS', product.nameShort);
	}
	if (process.platform === 'win32') {
		return path.join(rootPath, '.build', 'electron', `${product.nameShort}.exe`);
	}
	return path.join(rootPath, '.build', 'electron', product.applicationName);
}

function resolveAixlarityBinary(repoRootPath) {
	const suffix = process.platform === 'win32' ? '.exe' : '';
	const candidates = [
		path.join(repoRootPath, 'target', 'release', `aixlarity${suffix}`),
		path.join(repoRootPath, 'target', 'debug', `aixlarity${suffix}`),
	];
	return candidates.find(candidate => fs.existsSync(candidate)) ?? candidates[0];
}

function tempDir(prefix) {
	return fs.mkdtempSync(path.join(os.tmpdir(), prefix));
}

function step(label) {
	console.error(`[ui-smoke] ${label}`);
}

function readLogText(dir) {
	const chunks = [];
	const visit = file => {
		if (!fs.existsSync(file)) {
			return;
		}
		const stat = fs.statSync(file);
		if (stat.isDirectory()) {
			for (const entry of fs.readdirSync(file)) {
				visit(path.join(file, entry));
			}
		} else if (stat.isFile() && stat.size <= 2_000_000) {
			chunks.push(fs.readFileSync(file, 'utf8'));
		}
	};
	visit(dir);
	return chunks.join('\n');
}

async function withTimeout(task, ms, label, onTimeout) {
	let timer;
	const timeout = new Promise((_, reject) => {
		timer = setTimeout(() => {
			const detail = onTimeout?.();
			reject(new Error(`${label} timed out after ${ms}ms.${detail ? `\n${detail}` : ''}`));
		}, ms);
	});
	try {
		const promise = typeof task === 'function' ? task() : task;
		return await Promise.race([promise, timeout]);
	} finally {
		clearTimeout(timer);
	}
}

function cleanupSmokeProcesses(markers) {
	if (process.platform === 'win32') {
		return;
	}
	for (const marker of markers.filter(Boolean)) {
		spawnSync('pkill', ['-f', marker], { stdio: 'ignore' });
	}
}

function removeSmokeDirs(dirs) {
	for (const dir of dirs.filter(Boolean)) {
		fs.rmSync(dir, { recursive: true, force: true });
	}
}

async function assertDaemonBinaryResolved(logsPath, expectedBinary) {
	const expected = fs.realpathSync(expectedBinary);
	let text = '';
	for (let attempt = 0; attempt < 60; attempt++) {
		text = readLogText(logsPath);
		if (text.includes(`[Aixlarity] Resolved binary path: ${expected}`) || text.includes(`[Aixlarity] Resolved binary path: ${expectedBinary}`)) {
			assert(!text.includes('PycharmProjects/ClaudeCode'), 'Daemon resolver must not fall back to a different local project path.');
			return;
		}
		await new Promise(resolve => setTimeout(resolve, 250));
	}
	throw new Error(`Aixlarity daemon did not resolve to ${expectedBinary}. Recent logs:\n${text.slice(-4000)}`);
}

function writeSeedWorkspace(workspace) {
	const now = Date.now();
	fs.mkdirSync(path.join(workspace, '.aixlarity', 'state'), { recursive: true });
	fs.mkdirSync(path.join(workspace, '.aixlarity', 'commands'), { recursive: true });
	fs.mkdirSync(path.join(workspace, 'src'), { recursive: true });
	fs.writeFileSync(path.join(workspace, 'src', 'demo.ts'), 'export const name = "gcd";\n');
	fs.writeFileSync(path.join(workspace, 'AGENTS.md'), '# Project Rules\n\nUse Aixlarity naming.\n');
	fs.writeFileSync(path.join(workspace, '.aixlarity', 'commands', 'review.toml'), 'name = "review"\nprompt = "Review {{args}}"\n');
	fs.writeFileSync(path.join(workspace, '.aixlarity', 'MEMORY.md'), '# Memory\n\nProject was renamed to Aixlarity.\n');
	fs.writeFileSync(path.join(workspace, '.aixlarity', 'mcp.json'), JSON.stringify({ servers: {} }, null, 2));

	const diff = [
		'diff --git a/src/demo.ts b/src/demo.ts',
		'index 1111111..2222222 100644',
		'--- a/src/demo.ts',
		'+++ b/src/demo.ts',
		'@@ -1 +1 @@',
		'-export const name = "gcd";',
		'+export const name = "aixlarity";',
	].join('\n');
	const diffRound2 = [
		'diff --git a/src/demo.ts b/src/demo.ts',
		'index 2222222..3333333 100644',
		'--- a/src/demo.ts',
		'+++ b/src/demo.ts',
		'@@ -1 +1,2 @@',
		' export const name = "aixlarity";',
		'+export const tagline = "open agent IDE";',
	].join('\n');

	const state = {
		schema: 'aixlarity.mission_control_state.v1',
		version: 1,
		savedAt: now,
		workspace,
		tasks: [{
			id: 'task-ui-smoke',
			title: 'UI Smoke Task',
			workspace,
			status: 'waiting_review',
			progressLabel: 'Waiting for UI review.',
			artifactIds: ['diff-ui-smoke', 'diff-ui-smoke-round2', 'approval-ui-smoke', 'browser-ui-smoke', 'terminal-ui-smoke'],
			createdAt: now,
			updatedAt: now,
			timeline: [],
		}],
		artifacts: [{
			id: 'diff-ui-smoke',
			taskId: 'task-ui-smoke',
			name: 'UI Smoke Diff',
			kind: 'code_diff',
			status: 'needs_review',
			summary: 'Review the UI smoke rename diff.',
			path: path.join(workspace, 'src', 'demo.ts'),
			body: diff,
			evidence: [{ label: 'Smoke', value: 'Playwright Electron UI' }],
			attachments: [],
			comments: [],
			reviewThreads: [{
				id: 'thread-ui-seed',
				artifactId: 'diff-ui-smoke',
				anchor: { kind: 'line', label: 'src/demo.ts:1', path: 'src/demo.ts', line: 1 },
				status: 'open',
				comments: [{ id: 'comment-ui-seed', author: 'user', body: 'seeded anchored thread', createdAt: now }],
				createdAt: now,
				updatedAt: now,
			}],
			createdAt: now,
			updatedAt: now,
		}, {
			id: 'diff-ui-smoke-round2',
			taskId: 'task-ui-smoke',
			name: 'UI Smoke Diff Round 2',
			kind: 'code_diff',
			status: 'needs_review',
			summary: 'Review the second UI smoke diff round.',
			path: path.join(workspace, 'src', 'demo.ts'),
			body: diffRound2,
			evidence: [{ label: 'Smoke', value: 'Playwright Electron UI' }],
			attachments: [],
			comments: [],
			reviewThreads: [],
			createdAt: now + 1,
			updatedAt: now + 1,
		}, {
			id: 'approval-ui-smoke',
			taskId: 'task-ui-smoke',
			name: 'Approval Request: shell',
			kind: 'approval_decision',
			status: 'needs_review',
			summary: 'Waiting for approval: shell: echo aixlarity-ui-smoke.',
			body: [
				'# Approval Decision Evidence',
				'',
				'Tool: shell',
				'Decision: pending',
				'',
				'## Consequence',
				'Command impact: This approval lets the agent run a local command in the current execution boundary.',
				'',
				'## Recovery',
				'Review the resulting transcript or diff, then use Local History or the artifact snapshots if the result is wrong.',
			].join('\n'),
			evidence: [
				{ label: 'Tool', value: 'shell' },
				{ label: 'Decision', value: 'pending' },
				{ label: 'Impact', value: 'Command impact' },
				{ label: 'Recovery', value: 'Review the resulting transcript or diff, then use Local History or the artifact snapshots if the result is wrong.' },
			],
			attachments: [],
			comments: [],
			reviewThreads: [],
			createdAt: now + 2,
			updatedAt: now + 2,
		}, {
			id: 'browser-ui-smoke',
			taskId: 'task-ui-smoke',
			name: 'Browser Recording',
			kind: 'browser_recording',
			status: 'needs_review',
			summary: 'Managed browser captured DOM, console, network, and screenshot evidence.',
			body: 'Action Timeline\n- navigate http://localhost:3000\nConsole Events\n- no errors\nNetwork\n- GET / 200',
			evidence: [
				{ label: 'URL', value: 'http://localhost:3000' },
				{ label: 'Console Events', value: '0 errors' },
				{ label: 'Network Requests', value: '1' },
			],
			attachments: [],
			comments: [],
			reviewThreads: [],
			createdAt: now,
			updatedAt: now,
		}, {
			id: 'terminal-ui-smoke',
			taskId: 'task-ui-smoke',
			name: 'Terminal Transcript',
			kind: 'terminal_transcript',
			status: 'needs_review',
			summary: 'Replayable command transcript with cwd, exit code, stdout, and stderr.',
			body: '$ echo aixlarity-ui-smoke\nstdout: aixlarity-ui-smoke\nexit code: 0',
			evidence: [
				{ label: 'Command', value: 'echo aixlarity-ui-smoke' },
				{ label: 'CWD', value: workspace },
				{ label: 'Exit code', value: '0' },
			],
			attachments: [],
			comments: [],
			reviewThreads: [],
			createdAt: now,
			updatedAt: now,
		}],
	};

	fs.writeFileSync(
		path.join(workspace, '.aixlarity', 'state', 'mission_control.json'),
		JSON.stringify(state, null, 2)
	);
	fs.writeFileSync(
		path.join(workspace, '.aixlarity', 'state', 'audit.jsonl'),
		`${JSON.stringify({
			schema: 'aixlarity.audit_event.v1',
			event_id: 'audit-ui-seed',
			kind: 'artifact_review',
			artifact_id: 'diff-ui-smoke',
			artifact_name: 'UI Smoke Diff',
			artifact_kind: 'code_diff',
			status: 'needs_review',
			comment: 'seeded review event',
			created_at_ms: now,
			workspace,
		})}\n`
	);
}

function seedLocalHistoryWithDaemon(workspace, homeDir) {
	const request = {
		jsonrpc: '2.0',
		id: 'seed-history',
		method: 'history/track',
		params: {
			path: path.join(workspace, 'src', 'demo.ts'),
			source: 'agent',
			cwd: workspace,
		},
	};
	const result = spawnSync(aixlarityBin, ['serve'], {
		cwd: workspace,
		env: { ...process.env, HOME: homeDir, USERPROFILE: homeDir },
		input: `${JSON.stringify(request)}\n`,
		encoding: 'utf8',
		timeout: 10_000,
	});
	if (result.status !== 0 || !result.stdout.includes('"status":"success"')) {
		throw new Error(`Failed to seed Local History through daemon.\nstdout:\n${result.stdout}\nstderr:\n${result.stderr}`);
	}
}

async function openAixlarityView(page) {
	step('open view: clicking registered view container');
	const clickedContainer = await withTimeout(() => page.evaluate(() => {
		const candidates = Array.from(document.querySelectorAll('[aria-label], [title]'));
		const target = candidates.find(item => {
			const label = `${item.getAttribute('aria-label') || ''} ${item.getAttribute('title') || ''}`;
			return label.includes('Aixlarity Agent');
		});
		if (!target) {
			return false;
		}
		setTimeout(() => target.click(), 0);
		return true;
	}), 10_000, 'Click Aixlarity view container');
	if (clickedContainer) {
		step('open view: waiting for agent container');
		await page.waitForSelector('.aixlarity-agent-container', { timeout: 60_000 });
		return;
	}

	const commandShortcut = process.platform === 'darwin' ? 'Meta+Shift+P' : 'Control+Shift+P';
	step('open view: pressing command palette shortcut');
	await page.keyboard.press(commandShortcut);
	step('open view: waiting for command input');
	const input = page.locator('.quick-input-widget input');
	await input.waitFor({ timeout: 30_000 });
	step('open view: entering command');
	await input.fill('Aixlarity: Open Agent Chat');
	step('open view: confirming command');
	await withTimeout(() => page.evaluate(() => {
		const rows = Array.from(document.querySelectorAll('.quick-input-list .monaco-list-row'));
		const row = rows.find(item => item.textContent?.includes('Aixlarity: Open Agent Chat'));
		if (!row) {
			throw new Error('Aixlarity: Open Agent Chat quick-pick row not found.');
		}
		setTimeout(() => row.click(), 0);
	}), 10_000, 'Confirm Aixlarity open command');
	step('open view: waiting for agent container');
	await page.waitForSelector('.aixlarity-agent-container', { timeout: 60_000 });
}

async function primeSeededMissionState(page) {
	step('prime mission: opening Work tab');
	await clickFleetPill(page);
	step('prime mission: waiting for manager title');
	await page.waitForSelector('.aixlarity-manager-title', { timeout: 60_000 });
	try {
		await waitForSeededDiff(page, 15_000);
		step('prime mission: seeded diff visible without manual refresh');
		return;
	} catch {
		// Continue to a manual refresh when the daemon restore path has not completed yet.
	}
	const refresh = page.locator('.aixlarity-manager-actions button').filter({ hasText: /Refresh|Refreshing/ }).first();
	for (let attempt = 0; attempt < 3; attempt++) {
		step(`prime mission: refresh attempt ${attempt + 1}`);
		await refresh.click({ force: true, timeout: 10_000 });
		step(`prime mission: refresh click ${attempt + 1} accepted`);
		try {
			await waitForSeededDiff(page, 10_000);
			step('prime mission: seeded diff visible');
			return;
		} catch {
			// The manager restore path is async; retrying here keeps the smoke test focused on UI behavior.
		}
	}
	step('prime mission: checking seeded diff after retries');
	await assertVisibleText(page, '.aixlarity-fleet-manager', 'UI Smoke Diff');
}

async function waitForSeededDiff(page, timeout) {
	await assertVisibleText(page, '.aixlarity-fleet-manager', 'UI Smoke Diff', timeout);
}

async function clickFleetPill(page) {
	await withTimeout(() => page.evaluate(() => {
		const pills = Array.from(document.querySelectorAll('.aixlarity-conv-pill'));
		const pill = pills.find(item => item.getAttribute('data-aixlarity-nav') === 'fleet' || item.textContent?.includes('Work'));
		if (!pill) {
			throw new Error('Work pill not found.');
		}
		setTimeout(() => pill.click(), 0);
	}), 10_000, 'Click Work pill');
}

async function clickSelector(page, selector, label) {
	await withTimeout(() => page.evaluate(cssSelector => {
		const element = document.querySelector(cssSelector);
		if (!(element instanceof HTMLElement)) {
			throw new Error(`${cssSelector} not found.`);
		}
		setTimeout(() => element.click(), 0);
	}, selector), 10_000, label);
}

async function clickSelectorNow(page, selector, label) {
	await withTimeout(() => page.evaluate(cssSelector => {
		const element = document.querySelector(cssSelector);
		if (!(element instanceof HTMLElement)) {
			throw new Error(`${cssSelector} not found.`);
		}
		element.click();
	}, selector), 10_000, label);
}

async function clickButtonText(page, rootSelector, text, label) {
	await withTimeout(() => page.evaluate(({ rootSelector: cssSelector, text: buttonText }) => {
		const root = document.querySelector(cssSelector);
		if (!root) {
			throw new Error(`${cssSelector} not found.`);
		}
		const buttons = Array.from(root.querySelectorAll('button'));
		const button = buttons.find(item => item.textContent?.includes(buttonText));
		if (!(button instanceof HTMLElement)) {
			throw new Error(`Button "${buttonText}" not found in ${cssSelector}.`);
		}
		setTimeout(() => button.click(), 0);
	}, { rootSelector, text }), 10_000, label);
}

async function clickCardButton(page, cardSelector, cardTexts, buttonText, label) {
	await withTimeout(() => page.evaluate(({ cardSelector: cssSelector, cardTexts: requiredTexts, buttonText: actionText }) => {
		const cards = Array.from(document.querySelectorAll(cssSelector));
		const card = cards.find(item => requiredTexts.every(text => item.textContent?.includes(text)));
		if (!card) {
			throw new Error(`Card containing "${requiredTexts.join('", "')}" not found.`);
		}
		const buttons = Array.from(card.querySelectorAll('button'));
		const button = buttons.find(item => item.textContent?.includes(actionText));
		if (!(button instanceof HTMLElement)) {
			throw new Error(`Button "${actionText}" not found in matched card.`);
		}
		setTimeout(() => button.click(), 0);
	}, { cardSelector, cardTexts, buttonText }), 10_000, label);
}

async function fillSelector(page, selector, value, label) {
	await withTimeout(() => page.evaluate(({ selector: cssSelector, value: inputValue }) => {
		const element = document.querySelector(cssSelector);
		if (!(element instanceof HTMLInputElement) && !(element instanceof HTMLTextAreaElement)) {
			throw new Error(`${cssSelector} input not found.`);
		}
		element.value = inputValue;
		element.dispatchEvent(new Event('input', { bubbles: true }));
		element.dispatchEvent(new Event('change', { bubbles: true }));
	}, { selector, value }), 10_000, label);
}

async function assertVisibleText(page, selector, text, timeout = 30_000) {
	const deadline = Date.now() + timeout;
	let currentText = '';
	while (Date.now() < deadline) {
		currentText = await readSelectorText(page, selector).catch(() => '');
		if (currentText.toLowerCase().includes(text.toLowerCase())) {
			return;
		}
		await new Promise(resolve => setTimeout(resolve, 250));
	}
	throw new Error(`Missing UI text "${text}" in "${selector}". Current text:\n${currentText.slice(0, 4000)}`);
}

async function readSelectorText(page, selector) {
	return await withTimeout(() => page.evaluate(cssSelector => document.querySelector(cssSelector)?.textContent || '', selector), 5_000, `Read text from ${selector}`);
}

async function run() {
	if (!fs.existsSync(electronPath)) {
		throw new Error(`Cannot find Electron app at ${electronPath}. Run npm run electron from aixlarity-ide first.`);
	}
	if (!fs.existsSync(aixlarityBin)) {
		throw new Error(`Cannot find Aixlarity binary at ${aixlarityBin}. Run cargo build -p aixlarity first.`);
	}

	fs.rmSync(screenshotsDir, { recursive: true, force: true });
	fs.mkdirSync(screenshotsDir, { recursive: true });

	const workspace = tempDir('aixlarity-ui-workspace-');
	const userDataDir = tempDir('aixlarity-ui-user-');
	const extensionsDir = tempDir('aixlarity-ui-ext-');
	const logsPath = tempDir('aixlarity-ui-logs-');
	const crashesPath = tempDir('aixlarity-ui-crash-');
	const cleanupMarkers = [userDataDir, workspace, logsPath];
	const cleanupDirs = [workspace, userDataDir, extensionsDir, logsPath, crashesPath];
	step(`workspace=${workspace}`);
	step(`logs=${logsPath}`);
	writeSeedWorkspace(workspace);
	seedLocalHistoryWithDaemon(workspace, userDataDir);

	let app;
	let handledSignal = false;
	const handleSignal = signal => {
		if (handledSignal) {
			return;
		}
		handledSignal = true;
		step(`received ${signal}; cleaning up`);
		cleanupSmokeProcesses(cleanupMarkers);
		removeSmokeDirs(cleanupDirs);
		process.exit(signal === 'SIGINT' ? 130 : 143);
	};
	process.once('SIGINT', handleSignal);
	process.once('SIGTERM', handleSignal);

	try {
		step('launching Electron');
		app = await withTimeout(() => _electron.launch({
			executablePath: electronPath,
			timeout: 90_000,
			args: [
				root,
				workspace,
				'--skip-release-notes',
				'--skip-welcome',
				'--disable-telemetry',
				'--disable-experiments',
				'--disable-updates',
				'--disable-workspace-trust',
				'--disable-extension=vscode.vscode-api-tests',
				'--enable-smoke-test-driver',
				'--no-cached-data',
				// The test overrides HOME to a temp dir, which breaks macOS
				// login-keychain resolution and pops a blocking "Keychain Not
				// Found" dialog on the host desktop. Keep secrets in memory
				// (VS Code layer) and mock the keychain (Chromium os_crypt
				// layer) so the run never touches the user's keychain.
				'--use-inmemory-secretstorage',
				'--use-mock-keychain',
				'--password-store=basic',
				`--user-data-dir=${userDataDir}`,
				`--extensions-dir=${extensionsDir}`,
				`--logsPath=${logsPath}`,
				`--crash-reporter-directory=${crashesPath}`,
			],
			env: {
				...process.env,
				NODE_ENV: 'development',
				VSCODE_DEV: '1',
				VSCODE_CLI: '1',
				ELECTRON_ENABLE_LOGGING: '1',
				HOME: userDataDir,
				USERPROFILE: userDataDir,
				AIXLARITY_DAEMON_PATH: aixlarityBin,
			},
		}), 90_000, 'Electron launch', () => {
			cleanupSmokeProcesses([userDataDir, workspace, logsPath]);
			return `Recent logs:\n${readLogText(logsPath).slice(-4000)}`;
		});

		step('waiting for first window');
		const page = await withTimeout(() => app.firstWindow(), 60_000, 'First Electron window', () => `Recent logs:\n${readLogText(logsPath).slice(-4000)}`);
		page.setDefaultTimeout(30_000);
		const pageErrors = [];
		page.on('pageerror', error => pageErrors.push(error.message));
		page.on('console', message => {
			const text = message.text();
			if (text.includes('Aixlarity')) {
				step(`console:${message.type()}: ${text.slice(0, 500)}`);
			}
		});

		step('waiting for workbench');
		await page.waitForSelector('.monaco-workbench', { timeout: 60_000 });
		await page.waitForFunction(() => Boolean(globalThis.driver), null, { timeout: 60_000 });
		step('checking daemon binary');
		await assertDaemonBinaryResolved(logsPath, aixlarityBin);
		step('opening Aixlarity view');
		await openAixlarityView(page);

		step('beginner check: welcome card with starter prompts');
		await assertVisibleText(page, '.aixlarity-welcome', 'What would you like to do?');
		await assertVisibleText(page, '.aixlarity-welcome', 'Explain this project');
		step('beginner check: simple Safety control shows default preset');
		await assertVisibleText(page, '[data-aixlarity-safety-select]', 'Review Everything');

		step('beginner check: starter chip fills the input without sending');
		await page.evaluate(() => {
			const chip = Array.from(document.querySelectorAll('.aixlarity-starter-chip')).find(el => el.textContent.includes('Explain this project'));
			chip?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
		});
		const starterValue = await page.evaluate(() => document.querySelector('textarea.aixlarity-input')?.value || '');
		assert.ok(starterValue.includes('Explain what this project does'), `starter chip should fill the input, got: ${starterValue.slice(0, 80)}`);
		await page.evaluate(() => {
			const input = document.querySelector('textarea.aixlarity-input');
			if (input) {
				input.value = '';
				input.dispatchEvent(new Event('input', { bubbles: true }));
			}
		});

		step('beginner check: safety preset writes through and advanced controls stay in sync');
		await clickSelector(page, '[data-aixlarity-safety-select]', 'Open safety dropdown');
		await page.evaluate(() => {
			const item = Array.from(document.querySelectorAll('.aixlarity-provider-item')).find(el => el.textContent.includes('Edit Freely, Ask to Run'));
			item?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
		});
		await assertVisibleText(page, '[data-aixlarity-safety-select]', 'Edit Freely');
		const advancedTitles = await page.evaluate(() => {
			const safety = document.querySelector('[data-aixlarity-safety-select]');
			const toolbar = safety ? safety.closest('.toolbar-left') : null;
			return Array.from(toolbar ? toolbar.querySelectorAll('.toolbar-btn') : []).map(el => el.getAttribute('title') || '').join(' | ');
		});
		assert.ok(advancedTitles.includes('Permission: auto-edit'), `advanced permission should sync to auto-edit, got: ${advancedTitles}`);
		await clickSelector(page, '[data-aixlarity-safety-select]', 'Reopen safety dropdown');
		await page.evaluate(() => {
			const item = Array.from(document.querySelectorAll('.aixlarity-provider-item')).find(el => el.textContent.includes('Review Everything'));
			item?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
		});
		await assertVisibleText(page, '[data-aixlarity-safety-select]', 'Review Everything');

		step('priming seeded mission state');
		await primeSeededMissionState(page);

		step('opening Work for verification checks');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'UI Smoke Diff');
		step('fleet check: diff title visible');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'shell: echo aixlarity-ui-smoke');
		step('fleet check: command evidence visible');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Ready Check');
		step('fleet check: passport visible');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Missing: plan, tests, review');
		step('fleet check: missing requirements visible');
		step('fleet check: opening passport details');
		await clickSelector(page, '.aixlarity-verification-passport .aixlarity-verification-score', 'Open passport details');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Safety Audit');
		step('fleet check: audit artifact visible');
		await clickSelector(page, 'button[data-aixlarity-manager-tab="artifacts"]', 'Open artifacts tab');
		step('fleet check: artifacts tab open');
		await clickCardButton(page, '.aixlarity-task-card', ['Safety Audit'], 'Inspect', 'Inspect Safety Audit');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Recovery');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Open Local History');
		await clickSelectorNow(page, '[data-aixlarity-action="open-local-history"]', 'Open Local History from audit');
		await assertVisibleText(page, '.aixlarity-history-manager', 'Local History Transactions');
		await assertVisibleText(page, '.aixlarity-history-manager', 'System Tracking');
		await assertVisibleText(page, '.aixlarity-history-manager', 'demo.ts');
		await clickFleetPill(page);
		await page.screenshot({ path: path.join(screenshotsDir, 'manager-pending.png'), fullPage: true });

		await clickSelector(page, '[data-aixlarity-nav="settings"]', 'Open settings view');
		await assertVisibleText(page, '.aixlarity-settings-dashboard', 'Project Memory');
		await assertVisibleText(page, '.aixlarity-settings-dashboard', 'When to use rules');
		await assertVisibleText(page, '.aixlarity-settings-dashboard', 'AGENTS.md');
		await assertVisibleText(page, '.aixlarity-settings-dashboard', 'Export Memory');
		await clickButtonText(page, '.aixlarity-settings-dashboard', 'Export Memory', 'Export Project Memory');
		await page.screenshot({ path: path.join(screenshotsDir, 'knowledge-ledger-settings.png'), fullPage: true });
		await clickFleetPill(page);

		await clickSelector(page, 'button[data-aixlarity-manager-tab="artifacts"]', 'Open artifacts tab');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Review');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Edit History');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Compare Edits');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'open threads');
		const codeDiffCardTexts = ['UI Smoke Diff', 'Review the UI smoke rename diff.', 'Code Diff'];
		await clickCardButton(page, '.aixlarity-task-card', codeDiffCardTexts, 'Inspect', 'Inspect code diff review card');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Anchored Review Threads');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'seeded anchored thread');
		await fillSelector(page, '.aixlarity-modal-overlay input[placeholder^="Anchor"]', 'src/demo.ts:1', 'Fill anchored thread target');
		await fillSelector(page, '.aixlarity-modal-overlay textarea[placeholder^="Add an anchored"]', 'new anchored smoke comment', 'Fill anchored thread comment');
		await clickButtonText(page, '.aixlarity-modal-overlay', 'Add Anchored Thread', 'Add anchored thread');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'new anchored smoke comment');
		await page.screenshot({ path: path.join(screenshotsDir, 'artifact-anchored-thread.png'), fullPage: true });
		await clickButtonText(page, '.aixlarity-modal-overlay', 'Close', 'Close anchored thread modal');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Approval Request: shell');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Command impact');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Review the resulting transcript or diff');

		await clickCardButton(page, '.aixlarity-task-card', codeDiffCardTexts, 'Inspect', 'Inspect code diff artifact');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Diff Preview');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Visual Diff Review');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Review Brief');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Impact Map');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Test Hints');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Risk Paths');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Review Cues');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Hunk Review');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Review Gate');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Before Snapshot');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'After Snapshot');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Open Native Diff');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Export Review');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Copy Hunk');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Open File');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Side-by-side');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Ignore Whitespace');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'src/demo.ts');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'export const name = "gcd";');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'export const name = "aixlarity";');
		await clickButtonText(page, '.aixlarity-modal-overlay .aixlarity-diff-controls', 'Unified', 'Switch diff to unified');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', '-export const name = "gcd";');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', '+export const name = "aixlarity";');
		await clickButtonText(page, '.aixlarity-modal-overlay .aixlarity-diff-hunk-actions', 'Copy Hunk', 'Copy diff hunk');
		await clickButtonText(page, '.aixlarity-modal-overlay .aixlarity-diff-hunk-actions', 'Approve', 'Approve diff hunk');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'approved');
		await assertVisibleText(page, '.aixlarity-artifact-modal-body', 'Review Gate: ready');
		await clickButtonText(page, '.aixlarity-modal-overlay .aixlarity-diff-controls', 'Export Review', 'Export diff review');
		await page.screenshot({ path: path.join(screenshotsDir, 'artifact-diff-inspector.png'), fullPage: true });
		await clickButtonText(page, '.aixlarity-modal-overlay', 'Close', 'Close diff modal');

		await clickSelector(page, 'button[data-aixlarity-manager-tab="artifacts"]', 'Open artifacts tab');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Contrast Review: UI Smoke Diff');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'Contrast Review');
		await clickCardButton(page, '.aixlarity-task-card', codeDiffCardTexts, 'Approve', 'Approve code diff artifact');
		await assertVisibleText(page, '.aixlarity-fleet-manager', 'APPROVED');
		await page.screenshot({ path: path.join(screenshotsDir, 'artifact-approved-evidence.png'), fullPage: true });

		assert.deepEqual(pageErrors, []);
		console.log(JSON.stringify({
			ok: true,
			checks: [
				'opened Aixlarity Agent Chat in Electron',
				'showed beginner welcome card with starter prompts and simple Safety control',
				'starter chip filled the input without sending',
				'safety preset wrote through to sandbox/permission and synced advanced controls',
				'launched the repo-local Aixlarity daemon binary',
				'displayed durable approval consequence and recovery evidence',
				'opened simplified Work UI',
				'created beginner-facing Safety Audit from Ready Check',
				'opened Local History from the Safety Audit recovery action',
				'exported reviewable Project Memory from Settings',
				'added anchored artifact review thread',
				'inspected code_diff artifact with Diff Preview',
				'reviewed AI edit hunk and verified snapshot controls',
				'persisted exported diff review as a Contrast Review artifact',
				'approved artifact in Review view',
			],
			screenshotsDir,
		}, null, 2));
	} finally {
		await app?.close().catch(() => {});
		cleanupSmokeProcesses(cleanupMarkers);
		removeSmokeDirs(cleanupDirs);
	}
}

run().catch(error => {
	console.error(error);
	process.exit(1);
});
