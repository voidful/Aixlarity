import assert from 'node:assert/strict';
import { test } from 'node:test';
import { assessments, buckets, deliveries, instructionIssues, openDeliveries, refreshDeliveries, refreshIssues, revisitDeliveries } from '../deliveries.js';

const page = () => ({
	goal: { sequence: 9, executor: 'fake' }, project: '/orders', id: 'g1',
	schedule() {}, rows: [{ id: 'a', title: 'Export', stage: 'parked' }],
	indexOf: id => id === 'a' ? 0 : -1,
});
const data = (id = 8, sequence = 9) => ({
	selected: id, sequence, text: id ? 'Check the totals' : null,
	messages: [{ id: 8, everyone: true, preview: 'Check' }, { id: 6, everyone: false, preview: 'Update' }],
	recipients: id ? [{ ticket: 'a', delivery: 'queued', blocked: true, needs_user: true }] : [],
});
const nodes = item => [item, ...(item.children || []).flatMap(nodes)];
const button = (app, label) => nodes(deliveries(app)).find(el => el.tag === 'button' && el.children[0]?.text === label);
const pick = (app, id) => nodes(deliveries(app)).find(el => el.tag === 'select').props.onchange({ target: { value: String(id) } });

test('only explicit receipts count as delivered, and waiting for the user can overlap', () => {
	const report = buckets([
		{ delivery: 'received', needs_user: true }, { delivery: 'at_start' }, { delivery: 'sent' },
		{ delivery: 'queued', held: true }, { delivery: 'queued', closed: true }, { delivery: 'queued', blocked: true },
	]);
	assert.deepEqual(Object.values(report).map(group => group.length), [6, 2, 2, 1, 3]);
});

test('a late delivery poll never swaps in another message, project or guest response', async () => {
	const app = page();
	let resolve, calls = 0;
	const request = async (method, params, project) => {
		assert.equal(method, 'goals/deliveries');
		assert.equal(project, '/orders');
		assert.equal(params.goal, 'g1');
		calls++;
		if (params.note === 6) return new Promise(finish => { resolve = finish; });
		return data();
	};
	await openDeliveries(app, request);
	pick(app, 6);
	pick(app, 8);
	resolve(data(6));
	await new Promise(r => setTimeout(r, 0));
	assert.equal(app.deliveries.data.selected, 8);
	pick(app, 6);
	app.project = '/other';
	resolve(data(6));
	await new Promise(r => setTimeout(r, 0));
	assert.equal(app.deliveries.data.selected, 8);
	app.guest = true;
	await openDeliveries(app, request);
	assert.equal(calls, 4);
});

test('one withdrawal applies only to the displayed instruction, across overlapping clicks and refreshes', async () => {
	const app = page();
	const calls = [];
	app.tell = async command => { calls.push(command); return true; };
	await openDeliveries(app, async () => calls.length ? data(null, 10) : data());
	button(app, 'Take back').props.onclick();
	const confirm = button(app, 'Confirm withdrawal').props.onclick;
	await Promise.all([confirm(), confirm()]);
	assert.deepEqual(calls, [{ do: 'unsay', note: 8 }]);
	assert.equal(app.deliveries.data.selected, null);
	assert.equal(button(app, 'Confirm withdrawal'), undefined);
	assert.equal(button(app, 'Take back'), undefined);
});

test('a burst of live progress requests one update and retains search and filter choices', async () => {
	const app = page();
	let requests = 0;
	await openDeliveries(app, async () => { requests++; return data(8, app.goal.sequence); });
	app.deliveries.filter = 'needs';
	app.deliveries.search = 'Export';
	for (let i = 0; i < 20; i++) {
		app.goal.sequence++;
		refreshDeliveries(app);
	}
	await new Promise(r => setTimeout(r, 400));
	assert.equal(app.deliveries.data.sequence, 29);
	assert.equal(requests, 2);
	assert.equal(app.deliveries.filter, 'needs');
	assert.equal(app.deliveries.search, 'Export');
});

test('a stale report is an error and cannot offer withdrawal', async () => {
	const app = page();
	await openDeliveries(app, async () => data(8, 7));
	assert.ok(app.deliveries.error);
	assert.equal(app.deliveries.data, undefined);
	assert.equal(button(app, 'Take back'), undefined);
});

const review = (assessment = null) => ({
	...data(), recipients: [{ ticket: 'a', delivery: 'received', closed: true,
		work: { commit: 'abc', checks: 2, passed: 2, reused: 1, assessment } }],
});
const patch = (assessment = null) => ({
	ticket: 'a', selected: 8, sequence: 9, diff: '+<img src=x>', work: review(assessment).recipients[0].work,
});
const inspect = app => button(app, 'Compare changes').props.onclick();
const choose = (app, choice) => nodes(deliveries(app)).find(el => el.props?.['data-verdict'] === choice);

test('personal checks only group integrated changes and never infer compliance from passing tests', () => {
	const results = [undefined, 'clear', 'needs_changes', 'matches'].map(verdict => review(verdict && { verdict }).recipients[0]);
	const groups = assessments([...results, ...data().recipients, { ticket: 'pending', delivery: 'received' }]);
	assert.deepEqual(Object.values(groups).map(group => group.length), [2, 1, 1]);
});

test('the result warns about active concerns without exposing counts to guests or polling in-progress work', async () => {
	const app = page();
	let requests = 0;
	const request = async () => {
		requests++;
		return { sequence: 9, issues: { 8: 1, 12: 3 } };
	};
	app.goal.has_messages = true;
	await refreshIssues(app, false, request);
	assert.equal(requests, 0);
	app.goal.state = 'finished';
	await refreshIssues(app, false, request);
	await refreshIssues(app, false, request);
	assert.equal(requests, 1);
	assert.match(instructionIssues(app).children[0].text, /4$/);
	app.guest = true;
	assert.equal(instructionIssues(app), undefined);
	await refreshIssues(app, true, request);
	assert.equal(requests, 1);
	assert.equal(app.instructionIssues, undefined);
});

test('a check is bound to the exact instruction, change and previous assessment, separate from agent commands', async () => {
	const app = page(), writes = [];
	let assessment = { verdict: 'needs_changes', revision: 3 };
	await openDeliveries(app, async (method, params, project) => {
		assert.equal(project, '/orders');
		if (method === 'goals/deliveries') return params.patch ? patch(assessment) : review(assessment);
		writes.push([method, params]);
		return assessment = { verdict: 'matches', revision: 4 };
	});
	app.deliveries.filter = 'needs_changes';
	await inspect(app);
	assert.ok(nodes(deliveries(app)).some(n => n.text === '+<img src=x>'));
	assert.equal(button(app, 'Take back'), undefined);
	assert.equal(choose(app, 'needs_changes').props.disabled, true);
	const save = choose(app, 'matches').props.onclick;
	await Promise.all([save(), save()]);
	assert.deepEqual(writes, [['goals/check_instruction', {
		goal: 'g1', check: { ticket: 'a', note: 8, commit: 'abc', previous: 3, verdict: 'matches' },
	}]]);
	assert.equal(app.deliveries.comparison, undefined);
	assert.equal(app.deliveries.data.recipients[0].work.assessment.revision, 4);
	assert.equal(app.deliveries.filter, 'needs_changes');
	assert.equal(button(app, 'Compare changes'), undefined);
	assert.match(app.deliveries.result.message, /Saved for a/);
	assessment = { verdict: 'needs_changes', revision: 5 };
	await revisitDeliveries(app);
	assert.equal(app.deliveries.result, undefined);
	assert.ok(button(app, 'Compare changes'));
});

test('an older comparison, a different patch and a lost save response cannot offer another write', async () => {
	for (const change of [{ selected: 6 }, { ticket: 'b' }, { sequence: 8 }, { work: { commit: 'def' } }, { stale: true }]) {
		const app = page();
		await openDeliveries(app, async (_, params) => params.patch ? { ...patch(), ...change } : review());
		await inspect(app);
		assert.ok(app.deliveries.comparison.error);
		assert.equal(choose(app, 'matches'), undefined);
	}
	const app = page();
	await openDeliveries(app, async (method, params) => {
		if (method === 'goals/check_instruction') throw new Error();
		return params.patch ? patch() : review();
	});
	await inspect(app);
	await choose(app, 'needs_changes').props.onclick();
	assert.equal(choose(app, 'needs_changes'), undefined);
	assert.ok(button(app, 'Refresh status'));
	assert.ok(app.deliveries.comparison.error);
});

test('a withdrawal or another decision while reading does not silently retarget a check', async () => {
	const app = page();
	let current = review(), writes = 0;
	await openDeliveries(app, async (method, params) => {
		if (method !== 'goals/deliveries') writes++;
		return params.patch ? patch() : current;
	});
	await inspect(app);
	const old = choose(app, 'matches').props.onclick;
	current = review({ verdict: 'needs_changes', revision: 1 });
	await revisitDeliveries(app);
	assert.equal(choose(app, 'matches'), undefined);
	await old();
	current = data(null, 10);
	await revisitDeliveries(app);
	assert.equal(app.deliveries.comparison, undefined);
	assert.equal(app.deliveries.data.text, null);
	await old();
	assert.equal(writes, 0);
});

test('a comparison cannot outlive its project or become writable to a guest', async () => {
	for (const change of [{ guest: true }, { project: '/new' }, { id: 'g2' }]) {
		const app = page();
		let writes = 0;
		await openDeliveries(app, async (method, params) => {
			if (method !== 'goals/deliveries') writes++;
			return params.patch ? patch() : review();
		});
		await inspect(app);
		const save = choose(app, 'matches').props.onclick;
		Object.assign(app, change);
		await save();
		assert.equal(writes, 0);
	}
});
