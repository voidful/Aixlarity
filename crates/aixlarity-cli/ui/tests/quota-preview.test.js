import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { dashboard, reviewLimits } from '../allocation.js';
import { forgetLimits, limits, previewLimits, previewStatus, rebase, same } from '../quota-preview.js';

const setup = () => ({
	project: 'a', schedule() {}, rows: [],
	goal: { id: 'g', sequence: 5, quotas: ['claude', 'codex'].map(executor => ({
		executor, usd: 4, workers: 2, active: 0, capacity: 2, remaining_usd: 4, reserved_usd: 0, spent_usd: 0,
	})) },
});
const find = (node, test) => test(node) ? node : node.children?.map(child => find(child, test)).find(Boolean);
const content = node => node.text ?? node.children.map(content).join(' ');
const submit = app => find(dashboard(app), node => node.props?.type === 'submit');
const change = app => ({ ...limits(app.goal.quotas), claude: { usd: '0', workers: '2' } });
const result = app => ({
	sequence: app.goal.sequence, mode: 'draft', at: 1000, valid_until: null,
	before: { starts: 1, reserve_usd: 2, providers: app.goal.quotas.map(q => ({ ...q, next: +(q.executor === 'claude') })),
		waiting: { held: 1, workers: 1 } },
	after: { starts: 1, reserve_usd: 1, providers: app.goal.quotas.map(q => ({ ...q, next: +(q.executor === 'codex') })),
		waiting: { held: 1, quota: 1 } },
	changes: [{
		ticket: 'a', title: '<img onerror=example>', review: true, effect: 'wait',
		before: { executor: 'claude', reason: 'ready' }, before_usd: 2,
		after: { executor: 'claude', reason: 'quota' }, after_usd: null,
	}],
});

function begin(app, values = change(app)) {
	const sent = Promise.withResolvers();
	const reply = Promise.withResolvers();
	previewLimits(app, limits(app.goal.quotas), values, (...args) => {
		sent.resolve(args);
		return reply.promise;
	}, 0);
	return { sent: sent.promise, async finish(data) {
		reply.resolve(data);
		await reply.promise;
	} };
}

test('zero is an explicit pause, invalid fields and reverted edits do not trigger previews', () => {
	const app = setup();
	const previous = limits(app.goal.quotas);
	for (const [key, value] of [['usd', ''], ['usd', 'NaN'], ['usd', '-1'], ['workers', '1.4'], ['workers', '0'], ['workers', '101']]) {
		const input = change(app);
		input.claude[key] = value;
		previewLimits(app, previous, input, assert.fail);
		assert.equal(previewStatus(app), 'invalid');
		assert.equal(app.quotaEdit.timer, undefined);
		assert.equal(submit(app).props.disabled, true);
	}
	previewLimits(app, previous, change(app), assert.fail);
	assert.equal(previewStatus(app), 'pending');
	assert.equal(app.quotaEdit.quotas.claude.usd, 0);
	previewLimits(app, previous, previous, assert.fail);
	assert.equal(previewStatus(app), 'clean');
});

test('only starting new work requires resolving the pending allocation, never a pause, stop or approval', () => {
	const app = setup();
	const run = { do: 'mode', mode: 'running' };
	assert.equal(reviewLimits(app, run), false);
	previewLimits(app, limits(app.goal.quotas), change(app), assert.fail);
	for (const command of [{ do: 'mode', mode: 'paused' }, { do: 'mode', mode: 'stopped' },
		{ do: 'answer', allowed: false }, { do: 'adjust_quotas' }]) {
		assert.equal(reviewLimits(app, command), false);
	}
	assert.equal(reviewLimits(app, run), true);
	assert.match(content(dashboard(app)), /Not applied.*Apply the new limits/);
	forgetLimits(app);
	assert.equal(reviewLimits(app, run), false);
});

test('a late read cannot replace fresh results, return to a discarded edit or follow the same goal ID to another project', async () => {
	const app = setup();
	const first = begin(app);
	assert.deepEqual(await first.sent, ['goals/preview_quotas', { goal: 'g', quotas: {
		claude: { usd: 0, workers: 2 }, codex: { usd: 4, workers: 2 },
	} }, 'a']);
	const second = begin(app, { ...change(app), codex: { usd: '2', workers: '3' } });
	await second.sent;
	const fresh = result(app);
	await second.finish(fresh);
	await first.finish(result(app));
	assert.equal(app.quotaEdit.result, fresh);
	assert.equal(submit(app).props.disabled, false);
	const third = begin(app);
	await third.sent;
	forgetLimits(app);
	await third.finish(result(app));
	assert.equal(app.quotaEdit, undefined);
	const other = begin(app);
	await other.sent;
	app.project = 'b';
	await other.finish(result(app));
	assert.equal(app.quotaEdit.result, undefined);
});

test('another editor changing a different field survives a rebase, even on the same provider', async () => {
	const app = setup();
	const first = begin(app);
	await first.sent;
	const latest = setup();
	latest.goal.quotas[0].workers = 1;
	latest.goal.quotas[1].usd = 8;
	await first.finish(result(latest));
	assert.equal(previewStatus(app), 'behind');
	assert.equal(submit(app).props.disabled, true);
	app.goal = latest.goal;
	assert.equal(previewStatus(app), 'conflict');
	assert.equal(submit(app).props.disabled, true);
	assert.match(content(dashboard(app)), /Keep my edits and compare/);
	const current = limits(app.goal.quotas);
	assert.deepEqual(rebase(app.quotaEdit, current), {
		claude: { usd: '0', workers: 1 }, codex: { usd: 8, workers: 2 },
	});
	assert(!same(current, app.quotaEdit.previous));
	assert(!same(current, { claude: current.claude }));
});

test('a comparison is passive and the guarded command goes out once on submit', async () => {
	const app = setup();
	const saves = [], save = Promise.withResolvers();
	app.tell = command => { saves.push(command); return save.promise; };
	const request = begin(app);
	await request.sent;
	await request.finish(result(app));
	const view = dashboard(app);
	assert.deepEqual(saves, []);
	assert.match(content(view), /Now waiting.*Peer review.*<img onerror=example>.*Low quota/);
	assert.match(content(view), /No free agents\s+1\s+→\s+0/);
	assert.match(content(view), /Low quota\s+0\s+→\s+1/);
	assert.ok(!find(view, node => node.tag === 'img'));
	const send = find(view, node => node.tag === 'form').props.onsubmit;
	const pending = send({ preventDefault() {} });
	await send({ preventDefault() {} });
	assert.deepEqual(saves, [{ do: 'adjust_quotas', previous: limits(app.goal.quotas), quotas: app.quotaEdit.quotas }]);
	save.resolve(undefined); // lost response, keep the user's draft
	await pending;
	assert.equal(app.savingAllocation, undefined);
	assert.equal(app.quotaEdit.values.claude.usd, '0');
});

test('the last wait disappearing is visible even if no tickets are left in the queue', async () => {
	const app = setup();
	const request = begin(app);
	await request.sent;
	const data = result(app);
	data.after.waiting = {};
	data.changes = [];
	await request.finish(data);
	assert.match(content(dashboard(app)), /No free agents\s+1\s+→\s+0/);
});

test('ordinary progress or an expired window marks a snapshot old without erasing the proposed limits', async () => {
	const app = setup();
	const first = begin(app);
	await first.sent;
	await first.finish(result(app));
	assert.equal(previewStatus(app), 'ready');
	app.goal.sequence++;
	assert.equal(previewStatus(app), 'older');
	assert.equal(submit(app).props.disabled, false);
	const next = begin(app);
	await next.sent;
	await next.finish({ ...result(app), valid_until: 1000 });
	assert.equal(previewStatus(app), 'older');
	assert.match(content(dashboard(app)), /Refresh preview/);
});
