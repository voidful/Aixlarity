import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clientSource, othersHere, workload } from '../words.js';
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

test('source and workload summaries cover all participants, including the reviewer', () => {
	const goal = { executor: 'ollama', team: ['llamacpp'] };
	assert.equal(clientSource(goal), undefined);
	goal.funding = 'client';
	assert.equal(clientSource(goal), 'Local model');
	goal.reviewer = { executor: 'codex' };
	assert.equal(clientSource(goal), 'Client or local');
	assert.equal(clientSource({ executor: 'codex', funding: 'client' }), 'Client quota');
	assert.equal(workload(0.005, 5), '<1%');
	assert.equal(workload(2.999, 3), '99%');
	assert.equal(workload(0, 0), '0%');
});

test('client and local capacity are distinct from billable API amounts', () => {
	const q = { executor: 'ollama', usd: 3, remaining_usd: 3, capacity: 1, active: 0, spent_usd: 0, reserved_usd: 0 };
	const goal = { id: 'g', budget_usd: 3, executor: 'ollama', funding: 'client', quotas: [q] };
	const card = () => allText(find(dashboard({ rows: [], goal }), node => node.props?.class === 'quota-card'));
	assert.match(card(), /Local model/);
	assert.doesNotMatch(card(), /\$|Plan usage unavailable/);
	q.reserved_usd = 3;
	q.remaining_usd = 0;
	q.active = 1;
	assert.match(card(), /0% used · 100% reserved/);
	q.reserved_usd = 0;
	q.remaining_usd = 3;
	q.executor = goal.executor = 'codex';
	assert.match(card(), /Plan usage unavailable/);
	assert.doesNotMatch(card(), /\$/);
	goal.funding = 'api';
	assert.match(card(), /\$3.00/);
});
