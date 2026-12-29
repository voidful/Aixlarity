import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WindowUsage, optedOut } from '../usage.js';
import { desktopTasks } from '../usage-codes.js';

function windowFor(post, blocked) {
	const sent = [];
	const window = new WindowUsage(blocked);
	window.configure(async message => {
		sent.push(message);
		return post ? post(message) : { ok: true, permit: 'local-only' };
	});
	return { window, sent };
}

test('no observation before opt-in, no backfill, no reuse of a closed permission', async () => {
	const { window, sent } = windowFor();
	assert.equal(window.begin('goals/create'), undefined);
	assert.equal(window.survey('need_open'), undefined);
	await window.allow('fr');
	assert.deepEqual(sent, []);
	await window.allow('zh_tw');
	const finish = window.begin('goals/create');
	window.stop();
	await window.allow('en');
	finish(false);
	assert.equal(sent.length, 3);
	assert.deepEqual(sent, [
		{ kind: 'allow', lang: 'zh_tw' }, { kind: 'stop', permit: 'local-only' },
		{ kind: 'allow', lang: 'en' },
	]);
});

test('a program result is a category and boolean, never a command, goal, error, approval or poll', async () => {
	const { window, sent } = windowFor();
	await window.allow('en');
	const privateData = { text: 'private', tickets: ['private'], usd: 23, count: 5, project: '/private' };
	for (const name of ['goals/list', 'projects/list', 'goals/view', 'goals/preview_quotas', 'goals/ticket_diff',
		'oversight/open', 'goals/trust', 'goals/publish', 'share/state', 'private', 'constructor']) {
		assert.equal(window.begin(name), undefined);
	}
	assert.equal(window.begin('goals/command', { do: 'answer', allowed: true }), undefined);
	assert.equal(window.begin('goals/command', { do: 'mode', mode: 'paused' }), undefined);
	for (const [rpc, command] of [
		['projects/open'], ['goals/demo'], ['goals/plan'], ['goals/create'],
		['goals/command', { do: 'mode', mode: 'running' }], ['goals/command', { do: 'workers' }],
		['goals/command', { do: 'say' }], ['goals/recap'], ['goals/explain'], ['goals/diff'],
		['goals/accept'], ['oversight/review'],
	]) {
		const begin = () => window.begin(rpc, { ...command, ...privateData });
		const done = begin();
		assert.equal(done(privateData), undefined);
		await done(false);
		await begin()(false);
		await begin()(true);
		assert.equal(begin(), undefined);
	}
	assert.deepEqual(sent.slice(1), desktopTasks.flatMap(task => [false, true].map(ok =>
		({ kind: 'record', permit: 'local-only', event: { kind: 'operation', task, ok } }))));
});

test('a survey needs opening, two known choices and an explicit submit, once', async () => {
	const { window, sent } = windowFor();
	await window.allow('zh_tw');
	assert.equal(window.survey('need_cancel'), undefined);
	assert.equal(window.survey('need_submit', 'waiting', 'progress'), undefined);
	await window.survey('need_open');
	await window.survey('need_cancel');
	await window.survey('need_open');
	await window.survey('need_submit', 'waiting', 'private');
	await window.survey('need_submit', 'constructor', 'handoff');
	const first = window.survey('need_submit', 'waiting', 'progress');
	await window.survey('need_submit', 'waiting', 'quota');
	await first;
	await window.survey('need_open');
	assert.deepEqual(sent.slice(1).map(s => s.event), [
		{ kind: 'need_open' }, { kind: 'need_cancel' },
		{ kind: 'need_submit', pain: 'waiting', need: 'progress' },
	]);
});

test('stop while opening revokes a late grant, and a queued event never starts', async () => {
	let finish;
	const { window, sent } = windowFor(m => m.kind === 'allow'
		? new Promise(resolve => { finish = resolve; }) : { ok: true });
	const opening = window.allow('zh_tw');
	assert.equal(window.begin('goals/accept'), undefined);
	window.stop();
	finish({ ok: true, permit: 'pending' });
	await opening;
	assert.deepEqual(sent.at(-1), { kind: 'stop', permit: 'pending' });
	assert.equal(window.session, undefined);
	const next = window.allow('zh_tw');
	finish({ ok: true, permit: 'next' });
	await next;
	const attempted = window.begin('goals/accept')(false);
	window.stop();
	assert.equal(await attempted, false);
	assert.equal(sent.filter(s => s.kind === 'record').length, 0);
});

test('privacy signals, loss of permission and network failures stop delivery without retry', async () => {
	assert.equal(optedOut({ globalPrivacyControl: true }), true);
	assert.equal(optedOut({ doNotTrack: 'yes' }), true);
	assert.equal(optedOut({ doNotTrack: '1' }), true);
	assert.equal(optedOut({ doNotTrack: '0' }), false);
	let blocked = true;
	const { window, sent } = windowFor(undefined, () => blocked);
	await window.allow('en');
	assert.deepEqual(sent, []);
	blocked = false;
	await window.allow('en');
	blocked = true;
	window.begin('goals/plan');
	assert.equal(window.session, undefined);
	assert.equal(sent.at(-1).kind, 'stop');
	const lost = windowFor(async ({ kind }) => {
		if (kind === 'allow') return { ok: true, permit: 'sample' };
		throw Error('No service');
	});
	await lost.window.allow('en');
	assert.equal(await lost.window.begin('goals/plan')(false), false);
	assert.equal(lost.window.begin('goals/plan'), undefined);
	assert.equal(lost.window.failed, true);
	assert.deepEqual(lost.sent.map(m => m.kind), ['allow', 'record', 'stop']);
});

test('a quiet window expires without another action and an old timer cannot end a new session', async t => {
	t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 100 });
	const { window, sent } = windowFor();
	const day = 24 * 60 * 60 * 1000;
	await window.allow('zh_tw');
	t.mock.timers.tick(1000);
	window.stop();
	await window.allow('en');
	t.mock.timers.tick(day - 1);
	assert.equal(window.session.permit, 'local-only');
	t.mock.timers.tick(1);
	assert.equal(window.session, undefined);
	assert.equal(window.failed, false);
	assert.deepEqual(sent.map(m => m.kind), ['allow', 'stop', 'allow', 'stop']);
});

test('returning after sleep checks the clock before sending a late response', async t => {
	t.mock.timers.enable({ apis: ['Date'], now: 100 });
	const { window, sent } = windowFor();
	await window.allow('zh_tw');
	const result = window.begin('goals/plan');
	t.mock.timers.setTime(100 + 24 * 60 * 60 * 1000);
	assert.equal(result(false), undefined);
	assert.equal(window.session, undefined);
	assert.deepEqual(sent.map(m => m.kind), ['allow', 'stop']);
});
