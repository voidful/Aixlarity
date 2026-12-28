import assert from 'node:assert/strict';
import { test } from 'node:test';
import { render } from '../dom.js';
import { arrange, decision } from '../needs.js';
import { page } from './page.js';

const nodes = node => [node, ...(node.childNodes ?? []).flatMap(nodes)];
const attribute = (node, name) => node.attributes?.get(name);
const disabled = node => node.attributes.has('disabled');
const item = ticket => ({
	ticket, title: ticket, call: 'ask-' + ticket, since: 10, detail: 'same cause', holds_up: 0, can_be_checked: true,
});

/** Draw the real decision, including the checkboxes that survive a live update. */
function panel(kind, count, target) {
	const root = page();
	const items = Array.from({ length: count }, (_, i) => item('task-' + (i + 1)));
	const sent = [];
	const app = {
		goal: { needs: [{ kind, title: 'Question', items }] }, rows: items.map(({ ticket: id }) => ({ id })),
		needs: [], sent: new Set(), spared: new Set(), unfolded: new Set(), instead: '',
		schedule() {}, now: () => 100, async tell(command) { sent.push(command); return true; },
	};
	function draw(next = app.goal.needs[0].items, holds_up = 0) {
		app.goal.needs = [{ kind, title: 'Question', items: next, holds_up }];
		if (target) {
			items.at(-1).since = 1;
			items.at(-2).holds_up = 9;
		}
		arrange(app, false, target && app.goal.needs[0], target === 'oldest');
		target = undefined;
		render(root, decision(app, app.needs[0]));
	}
	const boxes = () => nodes(root).filter(node => attribute(node, 'type') === 'checkbox');
	const button = text => nodes(root).find(node => node.tag === 'button' && node.text.startsWith(text));
	const check = (box, checked) => {
		box.checked = checked;
		box.onchange({ target: box });
	};
	const submit = (name = '') => {
		const original = globalThis.FormData;
		try {
			globalThis.FormData = class { get() { return 'keep the rest'; } };
			root.find('form').onsubmit({ preventDefault() {}, target: { reset() {} }, submitter: { name } });
		} finally {
			globalThis.FormData = original;
		}
	};
	draw();
	return { app, items, root, sent, draw, boxes, check, button, submit };
}

test('releasing a selected correction leaves other holds alone, including arrivals since rendering', () => {
	const { app, draw, button, sent } = panel('held', 3);
	app.rows.forEach(row => { row.held = true; });
	app.rows[2].stage = 'dropped';
	app.selected = 0;
	draw();
	const release = button('Release only task-1').onclick;
	const all = button('Release all 2 tickets').onclick;
	app.rows.push({ id: 'another', held: true });
	release();
	all();
	assert.deepEqual(sent, [
		{ do: 'hold', tickets: ['task-1'], on: false },
		{ do: 'hold', tickets: ['task-1', 'task-2'], on: false },
	]);
	app.rows[0].held = false;
	release();
	all();
	app.rows[0].held = true;
	app.guest = true;
	release();
	app.guest = false;
	app.project = 'other';
	all();
	assert.equal(sent.length, 2);
});

test('entering a group by age brings the oldest ticket above the fold and isolates the retry', () => {
	const { root, items, boxes, sent, submit, draw, button } = panel('look', 20, 'oldest');
	assert.match(root.text, /longest wait when you opened/);
	assert.deepEqual(boxes().map(box => box.checked), [true, false, false, false, false, false]);
	button('Show 14 more').onclick();
	draw([item('just-arrived'), ...items]);
	assert.equal(boxes().length, 21);
	assert.equal(boxes().filter(box => box.checked).length, 1);
	submit();
	assert.deepEqual(sent[0].tickets, ['task-20']);
	draw(items.slice(0, -1));
	assert.doesNotMatch(root.text, /longest wait when you opened/);
	assert.ok(boxes().every(box => !box.checked));
});

test('a project opened by impact selects only the most consequential call, even after refresh', () => {
	const { root, items, sent, draw, button, boxes } = panel('approve', 20, 'impact');
	assert.match(root.text, /held up the most/);
	draw(items.map(x => ({ ...x })));
	assert.ok(boxes()[0].checked);
	button('Allow 1 of 20').onclick();
	assert.deepEqual(sent.map(x => x.call), ['ask-task-19']);
	draw(items.map(x => ({ ...x, call: x.call + '-new' })));
	assert.doesNotMatch(root.text, /held up the most/);
	assert.ok(boxes().every(box => !box.checked));
});

test('group impact is the union, independent of which commands the user selects', () => {
	const { items, root, draw, boxes, check, submit, sent } = panel('look', 2);
	for (const item of items) item.holds_up = 2;
	draw(items, 2);
	assert.match(root.text, /Waiting on this group · 2 tickets Shared tickets count once\./);
	check(boxes()[0], false);
	draw(items, 2);
	assert.match(root.text, /Waiting on this group · 2 tickets/);
	submit();
	assert.deepEqual(sent[0].tickets, ['task-2']);
	draw(items, 4);
	assert.doesNotMatch(root.text, /Shared tickets count once/);
});

for (const count of [7, 20]) {
	test(`retry, start over and recheck are limited to the six visible rows out of ${count}`, () => {
		const { items, sent, boxes, check, button, submit, draw } = panel('look', count);
		assert.equal(boxes().length, 6);
		submit();
		submit('over');
		button('Check 6 again').onclick();
		const tickets = items.slice(0, 6).map(item => item.ticket);
		assert.deepEqual(sent, [
			{ do: 'retry', fresh: false, note: 'keep the rest', tickets },
			{ do: 'retry', fresh: true, note: 'keep the rest', tickets },
			{ do: 'recheck', tickets },
		]);
		// A submit can beat the next animation frame. Re-read the current selection.
		boxes().forEach(box => check(box, false));
		submit();
		submit('over');
		button('Check 6 again').onclick();
		draw();
		assert.equal(sent.length, 3);
		assert.ok(disabled(button('Try again')) && disabled(button('Start over')));
		assert.equal(button('Check'), undefined);
	});
}

test('revealing a hidden ticket identifies it without checking it or its neighbours', () => {
	const { app, root, sent, boxes, check, button, submit, draw } = panel('look', 20);
	boxes().forEach(box => check(box, false));
	app.selected = app.reveal = 12;
	draw();
	app.reveal = undefined;
	const row = nodes(root).find(node => attribute(node, 'data-ticket') === 'task-13');
	assert.equal(attribute(row.find('button'), 'aria-current'), 'true');
	assert.equal(boxes().length, 20);
	assert.ok(boxes().every(box => !box.checked));
	check(row.find('input'), true);
	draw();
	submit('over');
	button('Check again').onclick();
	assert.deepEqual(sent.map(command => command.tickets), [['task-13'], ['task-13']]);
});

test('expanding a card and receiving another failure cannot grow the retry selection', () => {
	const { items, sent, boxes, check, button, submit, draw } = panel('look', 7);
	button('Show 1 more').onclick();
	draw([...items, item('late')]);
	assert.deepEqual(boxes().map(box => box.checked), [true, true, true, true, true, true, false, false]);
	boxes().forEach(box => check(box, false));
	check(boxes()[6], true);
	draw([{ ...items[6], can_be_checked: false }, ...items.slice(0, 6)]);
	assert.equal(button('Check'), undefined);
	submit();
	assert.deepEqual(sent[0].tickets, ['task-7']);
	draw([{ ...items[6], since: 200 }]);
	assert.equal(boxes()[0].checked, false);
	assert.ok(disabled(button('Try again')));
});

test('a late request above the original stays out until explicitly selected', () => {
	const { items, boxes, check, button, draw, sent } = panel('approve', 1);
	const late = item('late');
	draw([late, items[0]]);
	assert.deepEqual(boxes().map(box => box.checked), [false, true]);
	check(boxes()[1], false);
	draw();
	assert.ok(disabled(button('Allow')));
	assert.ok(disabled(button('No, do this instead')));
	assert.deepEqual(sent, []);
	check(boxes()[0], true);
	draw([items[0], late]);
	assert.deepEqual(boxes().map(box => box.checked), [false, true]);
	button('Allow 1 of 2').onclick();
	assert.deepEqual(sent, [{ do: 'answer', ticket: 'late', call: 'ask-late', allowed: true, note: null }]);
});

test('a hidden or excluded approval stays unchecked even as the only remaining request', () => {
	const { items, sent, boxes, check, button, draw } = panel('approve', 7);
	button('Show 1 more').onclick();
	draw();
	assert.equal(boxes()[6].checked, false);
	check(boxes()[1], false);
	draw();
	button('Allow 5 of 7').onclick();
	assert.deepEqual(sent.map(command => command.ticket), ['task-1', 'task-3', 'task-4', 'task-5', 'task-6']);
	draw([items[1]]);
	assert.equal(boxes()[0].checked, false);
	assert.ok(disabled(button('Allow')));
	check(boxes()[0], true);
	draw([{ ...items[1], call: 'different-command' }]);
	assert.equal(boxes()[0].checked, false);
	check(boxes()[0], true);
	draw();
	button('Allow').onclick();
	button('Allow').onclick();
	assert.deepEqual(sent.slice(5), [{ do: 'answer', ticket: 'task-2', call: 'different-command', allowed: true, note: null }]);
});

test('a blocked handoff can only restart with a new session, including Enter', () => {
	const { items, sent, button, submit, draw, root } = panel('look', 1);
	draw([{ ...items[0], context_blocked: true, can_be_checked: false }]);
	assert.match(root.text, /reply was withheld/);
	assert.equal(button('Try again'), undefined);
	assert.equal(button('Check again'), undefined);
	assert.ok(button('Start over'));
	submit();
	assert.deepEqual(sent, [{ do: 'retry', fresh: true, note: 'keep the rest', tickets: ['task-1'] }]);
});
