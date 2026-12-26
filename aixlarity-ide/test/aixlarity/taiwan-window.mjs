// Run against compiled development builds. An empty profile and an explicit
// environment keep provider changes away from personal settings and credentials.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { _electron } from '@playwright/test';

const root = fileURLToPath(new URL('../../', import.meta.url));
const product = JSON.parse(fs.readFileSync(path.join(root, 'product.json'), 'utf8'));
const executable = process.platform === 'darwin'
	? path.join(product.nameLong + '.app', 'Contents', 'MacOS', product.nameShort)
	: process.platform === 'win32' ? product.nameShort + '.exe' : product.applicationName;
const electron = process.env.AIXLARITY_TEST_ELECTRON || path.join(root, '.build', 'electron', executable);
const daemon = process.env.AIXLARITY_TEST_BINARY || path.join(root, '../target/release', process.platform === 'win32' ? 'aixlarity.exe' : 'aixlarity');
for (const file of [electron, daemon, path.join(root, 'out/main.js')]) {
	assert.ok(path.isAbsolute(file) && fs.existsSync(file), 'Missing development build at ' + file);
}

async function checkLayout(panel) {
	const defects = await panel.evaluate(element => {
		const bar = element.querySelector('.aixlarity-conv-bar');
		const strip = bar.querySelector('.aixlarity-conv-list').getBoundingClientRect();
		const active = bar.querySelector('.aixlarity-conv-list .active').getBoundingClientRect();
		const problems = [];
		if (active.left < strip.left - 1 || active.right > strip.right + 1) {
			problems.push('Current tab hidden');
		}
		const bounds = element.getBoundingClientRect();
		const buttons = bar.querySelectorAll('button:not(.aixlarity-conv-title, .codicon)');
		if (buttons.length !== 4 || bar.scrollWidth > bar.clientWidth + 1) {
			problems.push('Navigation overflow');
		}
		for (const button of buttons) {
			const box = button.getBoundingClientRect();
			if (box.left < bounds.left - 1 || box.right > bounds.right + 1 || box.height > 34 || button.scrollWidth > button.clientWidth + 1) {
				problems.push(button.textContent);
			}
		}
		return problems;
	});
	assert.deepEqual(defects, []);
}

async function checkSettings(panel, tw) {
	const setup = panel.locator('[data-aixlarity-provider-setup]').first();
	const select = setup.locator('[data-aixlarity-provider-select]');
	const check = setup.locator('[data-aixlarity-check-local-key]');
	const steps = setup.locator('.aixlarity-provider-step');
	const key = steps.nth(1);
	const unchecked = key.getByText(tw ? '尚未檢查' : 'Not checked');
	await unchecked.waitFor();
	assert.equal(await steps.count(), 3);
	assert.doesNotMatch(await setup.innerText(), /已就緒|\bready\b/i);
	await check.click();
	await key.getByText(tw ? '找不到金鑰' : 'Key not found').waitFor();
	assert.match(await setup.locator('.aixlarity-key-hint').innerText(), /OPENAI_API_KEY/);
	assert.deepEqual(await steps.evaluateAll(items => items.flatMap(item => [item, ...item.querySelectorAll('div, span')])
		.filter(item => item.clientWidth > 1 && item.scrollWidth > item.clientWidth + 1)
		.map(item => item.innerText)), []);

	// Rejecting a workspace change must restore the selection, never retry globally.
	await select.selectOption('engine-openai-codex');
	await setup.locator('[data-aixlarity-switch-status]').filter({ hasText: tw ? '尚未信任這個工作區' : 'untrusted workspaces' }).waitFor();
	assert.equal(await select.inputValue(), 'openai-codex');
	assert.ok(await select.isEnabled());
	await setup.locator('.aixlarity-scope-toggle button').last().click();
	await unchecked.waitFor();

	// Race a local key check against a change to a CLI-managed profile.
	await setup.evaluate(element => {
		element.querySelector('[data-aixlarity-check-local-key]').click();
		const control = element.querySelector('[data-aixlarity-provider-select]');
		control.value = 'engine-openai-codex';
		control.dispatchEvent(new Event('change', { bubbles: true }));
	});
	await key.getByText(tw ? '由本機工具管理' : 'Managed by the CLI').waitFor();
	assert.equal(await check.count(), 0);
	assert.doesNotMatch(await setup.innerText(), /已就緒|\bready\b|_API_KEY/i);
	await select.selectOption('openai-codex');
	await unchecked.waitFor();
	assert.equal(await check.count(), 1);
}

async function run(language) {
	const tw = language === 'zh-TW';
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'aixlarity-window-'));
	const file = name => path.join(dir, name);
	let app;
	try {
		for (const name of ['home', 'user/User', 'ext', 'project', 'tmp']) {
			fs.mkdirSync(file(name), { recursive: true });
		}
		const projectText = '# ran out of time\n';
		fs.writeFileSync(file('project/README.md'), projectText);
		fs.writeFileSync(file('user/User/settings.json'), JSON.stringify({
			'workbench.startupEditor': 'none', 'workbench.enableExperiments': false, 'workbench.tips.enabled': false,
			'extensions.autoCheckUpdates': false, 'extensions.autoUpdate': false, 'extensions.ignoreRecommendations': true,
			'telemetry.telemetryLevel': 'off', 'update.mode': 'none', 'git.autofetch': false, 'security.workspace.trust.startupPrompt': 'never'
		}));
		const system = Object.fromEntries(['PATH', 'SystemRoot', 'DISPLAY', 'WAYLAND_DISPLAY', 'XDG_RUNTIME_DIR']
			.filter(name => process.env[name]).map(name => [name, process.env[name]]));
		app = await _electron.launch({
			executablePath: electron, cwd: root,
			env: {
				...system, NODE_ENV: 'development', VSCODE_DEV: '1', VSCODE_CLI: '1', LANG: 'en_US.UTF-8',
				HOME: file('home'), USERPROFILE: file('home'), APPDATA: file('user'), LOCALAPPDATA: file('user'),
				TMPDIR: file('tmp'), TMP: file('tmp'), TEMP: file('tmp'), AIXLARITY_DAEMON_PATH: daemon
			},
			args: [
				root, file('project'), '--locale=' + language, '--skip-release-notes', '--skip-welcome', '--disable-telemetry',
				'--disable-experiments', '--disable-updates', '--disable-extensions', '--disable-background-networking',
				'--enable-smoke-test-driver', '--no-cached-data', '--use-inmemory-secretstorage', '--use-mock-keychain',
				'--password-store=basic', '--user-data-dir=' + file('user'), '--extensions-dir=' + file('ext'),
				'--logsPath=' + file('logs'), '--crash-reporter-directory=' + file('crashes')
			]
		});
		const page = await app.firstWindow({ timeout: 45000 });
		page.setDefaultTimeout(25000);
		const panel = page.locator('.aixlarity-agent-container').first();
		await panel.getByText(tw ? '你想完成什麼工作？' : 'What would you like to do?', { exact: true }).first().waitFor();
		assert.ok((await panel.locator('[data-aixlarity-safety-select]').first().textContent()).includes(tw ? '逐項核准' : 'Review Everything'));
		await panel.locator('.aixlarity-starter-chip').filter({ hasText: tw ? '解說這個專案' : 'Explain this project' }).first().click();
		const input = panel.locator('textarea.aixlarity-input').first();
		assert.ok((await input.inputValue()).includes(tw ? '請說明這個專案的用途' : 'Explain what this project does'));
		const add = panel.locator('.aixlarity-conv-new');
		const tabs = panel.locator('.aixlarity-conv-list .aixlarity-conv-pill');
		for (let i = 0; i < 5; i++) {
			await add.press('Enter');
		}
		assert.equal(await tabs.count(), 6);
		await checkLayout(panel);
		const close = panel.locator('.aixlarity-conv-list .active button.codicon');
		await close.focus();
		await page.keyboard.down('Enter');
		await page.keyboard.down('Enter');
		await page.keyboard.up('Enter');
		assert.equal(await tabs.count(), 6);
		assert.equal(await close.getAttribute('data-armed'), 'true');
		await close.press('Enter');
		assert.equal(await tabs.count(), 5);
		await panel.locator('[data-aixlarity-nav=settings]').press('Space');
		await checkSettings(panel, tw);
		await add.press('Enter');
		assert.equal(await tabs.count(), 6);
		assert.ok(await input.isVisible());
		await checkLayout(panel);
		assert.equal(fs.readFileSync(file('project/README.md'), 'utf8'), projectText);
		assert.ok(!fs.existsSync(file('project/.aixlarity/active-provider.txt')));
		console.log(language + ' verified native navigation, approvals copy and local provider status.');
	} finally {
		await app?.close();
		fs.rmSync(dir, { force: true, recursive: true, maxRetries: 4 });
	}
}

for (const language of ['zh-TW', 'en-US']) {
	await run(language);
}
