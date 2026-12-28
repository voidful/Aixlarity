import assert from 'node:assert/strict';
import { test } from 'node:test';
import { activityButton, coordination, downstream, handoffs, spotlight } from '../coordination.js';
import { serverNow, take } from '../news.js';
import { doing, quiet, silence, updated } from '../words.js';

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
	app.teamSort = 'recent';
	assert.deepEqual(cards(app), ['a', 'c', 'b']);
	app.teamInUse = Infinity;
	app.rows[2].since = 35;
	assert.deepEqual(cards(app), ['a', 'c', 'b']);
	app.teamInUse = 0;
	assert.deepEqual(cards(app), ['c', 'a', 'b']);
	app.matches = row => row.id === 'b';
	assert.deepEqual(cards(app), ['b']);
});

const words = node => node.text ?? node.children.map(words).join('');
function busy() {
	const app = page();
	app.rows = [
		row('review', 'working', [], { since: 7, review_by: { executor: 'codex' }, deadline: 500000, review_at: 10000 }),
		row('author', 'working', [], { since: 1, doing: { act: 'run', at: 20, text: 'make' } }),
		row('held', 'working', [], { held: true }), row('verify', 'claimed'),
		row('approval', 'asking'), row('waiting review', 'waiting', [], { review_by: { executor: 'codex' } }),
		row('removed', 'dropped'), row('plan', 'working', [], { suggested: 'add' }),
	];
	Object.assign(app.goal, { mode: 'running', running: true, counts: { total: 7, working: 2 } });
	app.now = () => 180021;
	return app;
}

test('review activity is a separate clock and only occupied slots can have a gap', () => {
	const app = busy();
	const [review, author, ...others] = app.rows;
	assert.equal(quiet(author, 180020), 0);
	assert.equal(quiet(author, app.now()), 180001);
	assert.ok(others.every(r => silence(r, 800000) === 0));
	assert.equal(updated({ ...review, doing: { at: 89001 } }), 10000);
	assert.equal(updated({ ...review, review_at: 1 }), review.since);
	assert.equal(silence(review, 40), 0);
	assert.equal(quiet(review, app.now()), 0);
	assert.equal(doing(app, review), 'Codex is reviewing · No update for 3 min');
	assert.match(words(activityButton(app)), /^1 with no update/);
	app.teamSort = 'recent';
	assert.equal(cards(app)[0], 'review');
	app.teamSort = 'gap';
	assert.deepEqual(cards(app).slice(0, 2), ['author', 'review']);
	assert.match(words(coordination(app)), /until this turn’s time limit/);
	app.teamInUse = Infinity;
	author.doing.at = app.now();
	assert.deepEqual(cards(app).slice(0, 2), ['author', 'review'], 'no reordering while interacting');
	assert.equal(activityButton(app), undefined);
	app.teamInUse = 0;
	app.onHandoff = true;
	assert.deepEqual(cards(app).slice(0, 2), ['author', 'review'], 'keyboard focus can last longer than a pointer move');
	app.onHandoff = false;
	assert.deepEqual(cards(app).slice(0, 2), ['review', 'author']);
});

test('direct access to a late slot keeps drafts and selection, even when the slot reports in first', () => {
	const app = busy();
	app.rows = Array.from({ length: 5000 }, (_, i) => row(String(i), i < 4900 ? 'waiting' : 'working', [],
		{ since: i === 4999 ? 15 : 160000, deadline: 179000 }));
	app.goal.counts = { total: 5000, working: 100 };
	app.chosen.add(32);
	app.words = { tell: 'a draft' };
	app.dispatchFilter = 'workers';
	app.filter = 'not here';
	app.only = ['waiting'];
	const link = activityButton(app);
	link.children[0].props.onclick();
	assert.equal(app.view, 'team');
	assert.equal(app.filter, '');
	assert.equal(app.dispatchFilter, undefined);
	assert.equal(app.only, undefined);
	assert.equal(cards(app)[0], '4999');
	assert.equal(cards(app).length, 24);
	assert.match(words(coordination(app)), /This turn has reached its time limit/);
	app.rows.at(-1).doing = { at: app.now(), act: 'read', text: 'new' };
	assert.equal(activityButton(app), undefined);
	assert.match(words(coordination(app)), /None have gone over 3 minutes/);
	assert.deepEqual([...app.chosen], [32]);
	assert.equal(app.words.tell, 'a draft');
	assert.equal(app.selected, undefined);
});

test('a disconnected or inactive run cannot raise a new gap, even with a skewed clock', () => {
	const app = busy();
	app.teamSort = 'gap';
	const scene = { at: 2000, received: performance.now() - 340 };
	const at = serverNow({ scene });
	assert.ok(at >= 2340 && at < 3400);
	assert.equal(serverNow({ scene, lost: 2010 }), 2010);
	app.lost = 2000;
	assert.equal(activityButton(app), undefined);
	assert.match(words(coordination(app)), /Disconnected/);
	assert.doesNotMatch(words(coordination(app)), /time limit/);
	app.lost = undefined;
	for (const [mode, running] of [['running', false], ['paused', true], ['stopped', true], ['draft', true]]) {
		Object.assign(app.goal, { mode, running });
		assert.equal(activityButton(app), undefined);
		assert.match(words(coordination(app)), /No tickets are running/);
	}
	Object.assign(app.goal, { mode: 'draining', running: true });
	assert.ok(activityButton(app), 'draining still has occupied slots');
});
