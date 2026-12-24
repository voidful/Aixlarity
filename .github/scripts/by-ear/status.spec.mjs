// Somebody who does not see the page hears that an agent waits for them, finds the
// question, allows it, and hears that everything is done. With the real VoiceOver: what
// a page says about itself in its code is not yet what somebody hears.
//
//   AIXLARITY=<program> npx playwright test

import { execFile, execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import { expect } from '@playwright/test';
import { voiceOverTest as test } from '@guidepup/playwright';

const aixlarity = path.resolve(process.env.AIXLARITY);

const goal = {
	title: 'A question', executor: 'fake',
	tickets: [{
		id: 'one', title: 'Colour', instructions: 'sleep 15000\nask Which colour?\nsleep 10000\nwrite one.md one',
		mandate: { write: ['one.md'] }, checks: [{ name: 'there', run: 'test -f one.md' }],
	}],
};

let program;
test.afterEach(() => program?.kill());

/** What VoiceOver said last. The library only knows what followed a command of its own. */
async function saidLast() {
	const script = 'tell application "VoiceOver" to return content of last phrase';
	const { stdout } = await promisify(execFile)('osascript', ['-e', script]).catch(() => ({ stdout: '' }));
	return stdout.trim();
}

/** Starts the program in a new project, and returns the link that it prints. */
async function start(project) {
	const git = (...args) => execFileSync('git', ['-c', 'user.name=test', '-c', 'user.email=test@example.invalid', ...args], { cwd: project });
	git('init', '-q');
	writeFileSync(path.join(project, 'hello.txt'), 'hello\n');
	git('add', '.');
	git('commit', '-qm', 'first');
	execFileSync(aixlarity, ['trust', 'set', 'trusted', project], { cwd: project });
	program = spawn(aixlarity, ['ui', '--no-open'], { cwd: project });
	let said = '';
	return new Promise((resolve, reject) => {
		program.stdout.on('data', data => {
			said += data;
			const link = said.match(/http:\/\/127\.0\.0\.1:\d+\/#\S+/);
			link && resolve(link[0]);
		});
		program.on('exit', () => reject(new Error(`It ended: ${said}`)));
	});
}

test('what the agents do can be heard, and answered', async ({ page, voiceOver }) => {
	const project = realpathSync(mkdtempSync(path.join(tmpdir(), 'by-ear-')));
	await page.goto(await start(project));
	await page.waitForFunction(() => sessionStorage.getItem('aixlarity-key'));
	const call = (method, params) => page.evaluate(async ([project, method, params]) => {
		const { call } = await import('/api.js');
		return call(method, params, project);
	}, [project, method, params]);
	const { goal: { id } } = await call('goals/create', { json: JSON.stringify(goal) });
	await page.evaluate(([project, id]) => {
		location.hash = `project=${encodeURIComponent(project)}&goal=${id}`;
	}, [project, id]);

	const status = page.locator('.name [role=status]');
	await expect(status).toContainText('Not started');
	await voiceOver.navigateToWebContent();
	await call('goals/command', { goal: id, command: { do: 'mode', mode: 'running' } });
	await expect(status).toContainText('Running');

	// Nothing is touched here. Whoever listens has to be told.
	const waits = await voiceOver.capture(() => expect(status).toContainText('Waiting for you', { timeout: 60_000 }), { capture: true });
	console.log('Without a key pressed:', waits.spokenPhrase);
	expect(waits.spokenPhrase).toContain('Waiting for you');

	const heard = [];
	const listen = async () => {
		heard.push(await voiceOver.lastSpokenPhrase());
		return voiceOver.itemText();
	};
	await voiceOver.navigateToWebContent();
	for (let i = 0, item = ''; !item.startsWith('Allow'); i++) {
		expect(i, `no button to allow it: ${JSON.stringify(heard)}`).toBeLessThan(90);
		await voiceOver.next();
		item = await listen();
	}
	console.log('On the way to the button:', JSON.stringify(heard, null, 1));
	const all = heard.join('\n');
	for (const part of ['A question', 'Waiting for you', 'May it run this?', 'Which colour?', 'Allow button', 'Keys and settings']) {
		expect(all).toContain(part);
	}

	// The question goes away with its answer. What is said then comes by itself, too, and
	// more follows soon, so this listens all the time instead of once at the end.
	await voiceOver.act();
	const after = [];
	for (const end = Date.now() + 60_000; Date.now() < end && !after.some(phrase => phrase.includes('All integrated'));) {
		const phrase = await saidLast();
		!phrase || phrase === after.at(-1) || after.push(phrase);
		await page.waitForTimeout(100);
	}
	console.log('After the answer:', JSON.stringify(after, null, 1));
	await expect(page.locator('.side h2').first(), 'the focus stays near the questions').toBeFocused();
	expect(existsSync(path.join(project, 'one.md')), 'nothing gets into the project by itself').toBe(false);
	expect(after.join('\n')).toContain('All integrated');
});
