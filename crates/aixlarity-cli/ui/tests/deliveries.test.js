import assert from 'node:assert/strict';
import { test } from 'node:test';
import { assessments, buckets, deliveries, instructionIssues, openCorrections, openDeliveries, refreshDeliveries, refreshIssues, revisitDeliveries } from '../deliveries.js';
import { edit, form, waitFor } from '../form.js';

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

function flagged(state = 'available', commit = null) {
	const result = review({ verdict: 'needs_changes', revision: 3 });
	const { work } = result.recipients[0];
	work.follow_up = { id: 'follow-8-1-3', state, commit, original: work.assessment };
	return result;
}

test('a follow-up starts with only the reviewed dependency and requires fresh instructions and checks', async () => {
	const app = page();
	app.rows.push({ id: 'other', stage: 'working' });
	app.chosen = new Set([1]);
	const sent = [];
	app.tell = async command => { sent.push(command); return undefined; };
	await openDeliveries(app, async () => flagged());
	button(app, 'Draft a follow-up').props.onclick();
	assert.equal(app.deliveries, undefined);
	const draft = app.form;
	assert.equal(draft.followUp.text, 'Check the totals');
	assert.equal(draft.followUp.everyone, true);
	assert.equal(draft.instructions, '');
	assert.equal(draft.write, '');
	assert.equal(draft.network, '');
	assert.deepEqual(draft.checks, [{ name: '', run: '' }]);
	waitFor(app, 0);
	assert.deepEqual(draft.depends_on, ['a']);
	assert.equal(sent.length, 0);
	draft.instructions = 'Fix rounding';
	draft.write = 'totals.txt';
	draft.checks = [{ name: 'totals', run: 'grep yes totals.txt' }];
	app.offer = () => undefined;
	app.problem = 'This instruction check changed in another window. Refresh delivery status.';
	const submit = form(app).props.onsubmit;
	submit({ preventDefault() {} });
	submit({ preventDefault() {} });
	await Promise.resolve();
	assert.equal(sent.length, 1);
	assert.equal(sent[0].do, 'follow_up');
	assert.deepEqual(sent[0].from, { ticket: 'a', commit: 'abc', previous: 3, note: 8 });
	assert.equal(sent[0].ticket.id, 'follow-8-1-3');
	assert.deepEqual(sent[0].ticket.depends_on, ['a']);
	assert.equal(JSON.stringify(sent[0]).includes('Check the totals'), false);
	assert.equal(app.form.instructions, 'Fix rounding');
	assert.match(app.form.problem, /changed in another window/);
});

test('editing an existing correction preserves its original dependency without creating another follow-up', async () => {
	const app = page();
	app.rows.push({ id: 'fix', stage: 'ready', follow_up_of: 0 });
	app.act = async () => ({ specs: [{ id: 'fix', depends_on: ['a'], title: 'Fix' }] });
	app.chosen = new Set();
	await edit(app, 1);
	assert.equal(app.form.original, 'a');
	assert.equal(app.form.followUp, undefined);
	waitFor(app, 0);
	assert.deepEqual(app.form.depends_on, ['a']);
});

test('drafts and guest transitions cannot be overwritten by stale follow-up actions', async () => {
	const app = page();
	await openDeliveries(app, async () => flagged());
	const open = button(app, 'Draft a follow-up').props.onclick;
	app.form = { title: 'Keep mine' };
	open();
	assert.equal(app.form.title, 'Keep mine');
	app.form = undefined;
	app.guest = true;
	open();
	assert.equal(app.form, undefined);
	app.guest = false;
	app.goal.accepted = true;
	open();
	assert.equal(app.form, undefined);
	assert.equal(button(app, 'Draft a follow-up'), undefined);
});

test('a conflicting ticket ID does not link to another assignment or authorize a draft', async () => {
	const app = page();
	app.rows.push({ id: 'follow-8-1-3', stage: 'parked' });
	app.indexOf = id => app.rows.findIndex(row => row.id === id);
	await openDeliveries(app, async () => flagged());
	assert.equal(nodes(deliveries(app)).find(el => el.props?.['data-follow-up']), undefined);
	assert.ok(button(app, 'Refresh status'));
});

test('only an owner comparing both changes can confirm a correction against that exact pair', async () => {
	const app = page(), writes = [];
	const report = flagged('integrated', 'fixed');
	const { work } = report.recipients[0];
	await openDeliveries(app, async (method, params) => {
		if (method === 'goals/deliveries') return params.patch ?
			{ ...patch(), work, follow_up_diff: '+<script>text only</script>' } : report;
		writes.push([method, params]);
		return work.assessment = { verdict: 'resolved', revision: 4 };
	});
	await inspect(app);
	assert.ok(nodes(deliveries(app)).some(n => n.text === '+<script>text only</script>'));
	assert.equal(choose(app, 'matches'), undefined);
	const save = choose(app, 'resolved').props.onclick;
	await Promise.all([save(), save()]);
	assert.deepEqual(writes, [['goals/check_instruction', {
		goal: 'g1', check: { ticket: 'a', note: 8, commit: 'abc', previous: 3, verdict: 'resolved',
			follow_up: { id: 'follow-8-1-3', commit: 'fixed' } },
	}]]);
	assert.equal(app.deliveries.comparison, undefined);
	assert.match(app.deliveries.result.message, /Correction verified/);
	assert.ok(nodes(deliveries(app)).some(n => n.props?.['data-delivery-filter'] === 'resolved'));
});

test('a rejected fix keeps the concern open, with a fresh draft and no automatic dispatch', async () => {
	const app = page(), writes = [];
	let report = flagged('integrated', 'wrong');
	await openDeliveries(app, async (method, params) => {
		if (method === 'goals/deliveries') return params.patch ?
			{ ...patch(), work: report.recipients[0].work, follow_up_diff: '+still wrong' } : report;
		writes.push([method, params]);
		report = flagged();
		const work = report.recipients[0].work;
		work.follow_up.id = 'follow-8-1-4';
		work.assessment.revision = 4;
		return work.assessment;
	});
	await inspect(app);
	await button(app, 'Needs another correction').props.onclick();
	assert.deepEqual(writes, [['goals/check_instruction', {
		goal: 'g1', check: { ticket: 'a', note: 8, commit: 'abc', previous: 3, verdict: 'needs_changes',
			follow_up: { id: 'follow-8-1-3', commit: 'wrong' } },
	}]]);
	assert.match(app.deliveries.result.message, /still needs changes/);
	assert.ok(button(app, 'Draft a follow-up'));
});

test('missing, clipped and superseded correction evidence cannot be confirmed', async () => {
	for (const situation of ['missing', 'clipped', 'superseded']) {
		const app = page(), writes = [];
		let report = flagged('integrated', 'fixed');
		await openDeliveries(app, async (method, params) => {
			if (method !== 'goals/deliveries') writes.push(method);
			return params.patch ? { ...patch(), work: report.recipients[0].work,
				follow_up_diff: situation === 'missing' ? null : '+corrected', truncated: situation === 'clipped' } : report;
		});
		await inspect(app);
		const action = choose(app, 'resolved');
		if (situation === 'missing') assert.equal(action, undefined);
		if (situation === 'clipped') assert.equal(action.props.disabled, true);
		if (situation === 'superseded') {
			report = flagged('integrated', 'different');
			await revisitDeliveries(app);
			assert.equal(choose(app, 'resolved'), undefined);
		}
		await action?.props.onclick();
		assert.deepEqual(writes, []);
	}
});

test('personal checks only group integrated changes and never infer compliance from passing tests', () => {
	const results = [undefined, 'clear', 'needs_changes', 'matches', 'resolved'].map(verdict => review(verdict && { verdict }).recipients[0]);
	const groups = assessments([...results, ...data().recipients, { ticket: 'pending', delivery: 'received' }]);
	assert.deepEqual(Object.values(groups).map(group => group.length), [2, 1, 1, 1]);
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

test('the current correction queue starts with integrated work and steps across multiple instructions', async () => {
	const app = page(), reads = [];
	app.goal.has_messages = true;
	await openCorrections(app, async (method, params) => {
		reads.push([method, params.note]);
		if (method === 'goals/instruction_issues') {
			return { sequence: 9, issues: { 6: 1, 8: 1 }, corrections: { 8: { ready: 1 } } };
		}
		const result = data(params.note);
		result.recipients[0].work = { assessment: { verdict: 'needs_changes' } };
		return result;
	});
	assert.equal(app.deliveries.note, 8);
	assert.equal(app.deliveries.filter, 'needs_changes');
	const next = nodes(deliveries(app)).find(node => node.props?.['data-next-concern'] !== undefined);
	await next.props.onclick();
	assert.equal(app.deliveries.note, 6);
	assert.equal(app.deliveries.filter, 'needs_changes');
	assert.deepEqual(reads, [['goals/instruction_issues', undefined], ['goals/deliveries', 8], ['goals/deliveries', 6]]);
});

test('a stale or unavailable list never substitutes the latest instruction or crosses owner windows', async () => {
	for (const mode of ['empty', 'stale', 'guest', 'another goal', 'opened form', 'other dialog']) {
		const app = page(), reads = [], messages = [];
		app.report = message => messages.push(message);
		app.goal.has_messages = true;
		const pending = Promise.withResolvers();
		const done = openCorrections(app, method => { reads.push(method); return pending.promise; });
		if (mode === 'guest') app.guest = true;
		if (mode === 'another goal') app.id = 'g2';
		if (mode === 'opened form') app.form = {};
		if (mode === 'other dialog') app.recap = {};
		pending.resolve({ sequence: mode === 'stale' ? 8 : 9, issues: mode === 'empty' ? {} : { 6: 1 } });
		await done;
		assert.equal(app.deliveries, undefined);
		assert.equal(messages.length, Number(['empty', 'stale'].includes(mode)));
		assert.deepEqual(reads, ['goals/instruction_issues']);
	}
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
