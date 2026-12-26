import assert from 'node:assert/strict';
import { test } from 'node:test';
import { coordination, downstream, handoffs, spotlight } from '../coordination.js';
import { take } from '../news.js';

const row = (id, stage, depends_on = [], rest = {}) => ({ id, title: id, stage, depends_on, since: 10, ...rest });

test('a diamond counts a handoff only once, even if the crossover is a promise', () => {
	const rows = [
		row('a', 'working'),
		row('b', 'waiting', [0]),
		row('c', 'claimed', [], { relies_on: [0] }),
		row('d', 'waiting', [1, 2]),
		row('e', 'waiting', [0], { held: true }),
		row('f', 'working', [], { review_by: { executor: 'codex' } }),
		row('g', 'waiting', [], { review_by: { executor: 'codex' } }),
		row('h', 'dropped', [0]), row('i', 'waiting', [0], { suggested: 'add' }),
		row('j', 'working', [], { relies_on: [0] }),
	];
	const { links, order, waiting, checks, reviews } = handoffs(rows);
	assert.deepEqual([waiting, checks, reviews], [2, 1, 1]);
	assert.equal(links[0].impact, 5);
	assert.deepEqual(downstream(links, 0).map(x => x.index), [1, 2, 4, 9, 3]);
	assert.equal(order[0], 0);
	assert.ok(!order.includes(7));
	assert.deepEqual(links[2].promises, [0]);
	assert.deepEqual(links[9].before, []);
});

test('a promise counts only when the scheduler actually defers checks or review', () => {
	const pending = { relies_on: [0], dispatch: { reason: 'check_dependency' } };
	const { waiting, checks, reviews } = handoffs([
		row('api', 'working'),
		row('bundle', 'verified', [], pending),
		row('review', 'waiting', [], { ...pending, review_by: { executor: 'codex' } }),
		row('held', 'claimed', [], { ...pending, held: true, dispatch: { reason: 'held' } }),
		row('next', 'waiting', [0], { dispatch: { reason: 'prerequisite' } }),
	]);
	assert.deepEqual([waiting, checks, reviews], [1, 2, 0]);
});

test('the full 5,000-ticket reverse chain needs no recursion and crosses 32-bit boundaries', () => {
	const rows = Array.from({ length: 5000 }, (_, i) => row(String(i), 'waiting', i === 4999 ? [] : [i + 1]));
	const { links } = handoffs(rows);
	assert.ok(links.every((link, i) => link.impact === i));
	assert.equal(downstream(links, 4999).length, 4999);
});

function page() {
	return {
		rows: [row('a', 'working', [], { doing: { at: 22, act: 'read', text: 'README' } }),
			row('b', 'waiting', [0]), row('c', 'asking', [], { since: 20 })],
		goal: { executor: 'claude', counts: { total: 3, integrated: 0 }, needs: [] },
		asks: new Map(), chosen: new Set(), places: new Map(), clips: [], remarks: [],
		schedule() {}, now: () => 40, matches: () => true,
	};
}

const cards = app => coordination(app).children.filter(node => node.tag === 'article').map(node => node.key);

test('an integration clears the shortcut and affected count without losing the current choice', () => {
	const app = page();
	app.chosen.add(1);
	assert.ok(spotlight(app));
	assert.deepEqual(cards(app), ['c', 'a', 'b']);
	const before = app.handoffs;
	take(app, { goal: app.goal, rows: [[0, row('a', 'integrated')]], clips: [], length: 3, frame: {} });
	assert.equal(spotlight(app), undefined);
	assert.notEqual(before, app.handoffs);
	assert.equal(app.handoffs.waiting, 0);
	assert.deepEqual([...app.chosen], [1]);
});

test('latest activity sorts reports and stage changes, keeping a live card still while in use', () => {
	const app = page();
	app.recentFirst = true;
	assert.deepEqual(cards(app), ['a', 'c', 'b']);
	app.teamInUse = Infinity;
	app.rows[2].since = 35;
	assert.deepEqual(cards(app), ['a', 'c', 'b']);
	app.teamInUse = 0;
	assert.deepEqual(cards(app), ['c', 'a', 'b']);
	app.matches = row => row.id === 'b';
	assert.deepEqual(cards(app), ['b']);
});
