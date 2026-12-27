import assert from 'node:assert/strict';
import { test } from 'node:test';
import { buckets, deliveries, openDeliveries, refreshDeliveries } from '../deliveries.js';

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
