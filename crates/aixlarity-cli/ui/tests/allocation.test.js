import assert from 'node:assert/strict';
import { test } from 'node:test';
import { othersHere } from '../words.js';
import { allocation, dashboard } from '../allocation.js';
import { moreAgents } from '../header.js';

const find = (node, match) => match(node) ? node : node.children?.map(child => find(child, match)).find(Boolean);
const allText = node => node.text ?? node.children.map(allText).join(' ');

test('a team limit edit preserves the throttle policy and explains a lower combined capacity', () => {
	for (const exactly of [true, false]) {
		const goal = { workers: 7, requested_workers: 12, exactly, quotas: [
			{ workers: 4, capacity: 2 }, { workers: 3, capacity: 3 },
		] };
		const sent = [];
		const form = moreAgents({ goal, tell: command => sent.push(command) });
		assert.equal(find(form, node => node.props?.name === 'workers').props.value, '12');
		assert.match(allText(form), /5 agents/);
		assert.equal(allText(form).includes('Automatic slowdowns are off'), exactly);
		form.props.onsubmit({ preventDefault() {}, currentTarget: { elements: { workers: { valueAsNumber: 6 } } } });
		assert.deepEqual(sent, [{ do: 'workers', count: 6, exactly }]);
		goal.requested_workers = 4;
		assert.doesNotMatch(allText(moreAgents({ goal })), /5 agents/);
	}
});

test('default limits follow the total and the installed program, explicit zero stays zero', () => {
	const app = {
		wish: { goalMode: true, executor: 'claude', team: ['codex'], reviewer: 'codex', usd: '6', limits: { codex: { usd: '0' } } },
		executors: [{ id: 'claude', most_workers: 4 }],
	};
	assert.deepEqual(allocation(app), {
		workers: 12,
		quotas: { claude: { usd: 6, workers: 4 }, codex: { usd: 0, workers: 12 } },
	});
	app.wish.executor = 'fake';
	assert.deepEqual(allocation(app), {});
});

test('a draft reports the first wave, the run shows activity, and a cooldown takes precedence over a percentage', () => {
	const q = {
		executor: 'claude', usd: 10, capacity: 5, workers: 5, spent_usd: 3, reserved_usd: 1, remaining_usd: 6,
		active: 1, next: 3, window: { percent_left: 40 },
	};
	const app = { rows: [], goal: { id: 'g', quotas: [q] } };
	const text = () => allText(dashboard(app));
	assert.match(text(), /3\/5 in first batch/);
	assert.match(text(), /40% left/);
	assert.match(text(), /Used \$3.00 · reserved \$1.00/);
	delete q.next;
	q.resting_until = 1000;
	assert.match(text(), /1\/5 active/);
	assert.match(text(), /Rate limited until/);
	delete q.resting_until;
	q.window = null;
	assert.match(text(), /Plan usage unavailable/);
	app.savingAllocation = 'g';
	const node = dashboard(app);
	assert.ok(find(node, element => element.tag === 'button').props.disabled);
	assert.ok(find(node, element => element.props?.name === 'usd-claude').props.disabled);
	assert.match(allText(node), /Applying limits/);
});

test('an explicit lead is listed only once and idle partners are visible', () => {
	const goal = { executor: 'claude', team: ['codex', 'antigravity'] };
	assert.deepEqual(othersHere({ goal, rows: [{ executor: 'claude' }, { executor: 'codex' }] }),
		['codex', 'antigravity']);
});
