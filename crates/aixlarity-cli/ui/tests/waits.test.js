import { test } from 'node:test';
import assert from 'node:assert/strict';
import { pathToSource, traceWait, waitingFor, waitPath } from '../wait-graph.js';
import { waitButton, waitOverviewButton, waits } from '../waits.js';
import { take } from '../news.js';

const row = (id, stage, rest) => ({ id, title: id, stage, depends_on: [], ...rest });
const before = (id, ...depends_on) => row(id, 'waiting', { depends_on, dispatch: { reason: 'prerequisite', other: depends_on[0] } });
const nodes = node => [node, ...(node.children ?? []).flatMap(nodes)];
const text = tree => nodes(tree).map(node => node.text ?? '').join('');

test('a live diamond has one shortest path per cause, prioritizing people before active agents', () => {
	const rows = [
		before('release', 1, 2, 3, 6, 7),
		before('build', 4, 5),
		row('tests', 'claimed', { relies_on: [5, 3], dispatch: { reason: 'check_dependency', other: 5 } }),
		row('docs', 'working', { relies_on: [5] }),
		row('link', 'waiting', { dispatch: { reason: 'overlap', other: 5 } }),
		row('api', 'asking'),
		row('already done', 'integrated'), row('abandoned', 'dropped'),
	];
	const trace = traceWait(rows, 0);
	assert.equal(trace.incomplete, false);
	assert.deepEqual(trace.roots, [5, 3]);
	assert.deepEqual(waitPath(trace, 5), [0, 1, 5]);
	assert.deepEqual(waitPath(trace, 3), [0, 3]);
	assert.deepEqual(waitPath(traceWait(rows, 2), 5), [2, 5]);
	assert.deepEqual(waitPath(traceWait(rows, 4), 5), [4, 5]);
	assert.equal(waitButton({ rows }, 3), undefined, 'a live promise cannot block work already in progress');
});

test('filters, future dependencies and held tickets never replace the actual scheduling reason', () => {
	const rows = [before('ship', 1, 2, 3, 4), row('held', 'waiting', { held: true, depends_on: [5] }),
		row('cost', 'waiting', { dispatch: { reason: 'budget' } }), row('can start', 'waiting', {
			relies_on: [5], dispatch: { reason: 'ready' },
		}), row('draft only', 'waiting', { suggested: 'add' }), row('later', 'asking')];
	assert.deepEqual(traceWait(rows, 0).roots, [1, 2, 3]);
	assert.deepEqual(traceWait(rows, 1).roots, []);
	assert.equal(traceWait([before('stale', 0, 10)], 0).incomplete, true);
	assert.equal(traceWait([before('a', 1), before('b', 0)], 0).incomplete, true);
});

test('an independent cause stays visible alongside a cyclic write conflict', () => {
	const trace = traceWait([before('end', 1, 2), row('live', 'working'),
		row('also blocked', 'waiting', { dispatch: { reason: 'overlap', other: 0 } })], 0);
	assert.equal(trace.incomplete, true);
	assert.deepEqual(trace.roots, [1]);
});

test('a 5,000-ticket wait is iterative and draws just one page of the expanded route', () => {
	const rows = Array.from({ length: 5000 }, (_, i) => i ? before('t' + i, i - 1) : row('<root>', 'parked'));
	const app = { rows, goal: { executor: 'fake', running: true }, schedule() {} };
	waitButton(app, 4999).props.onclick({});
	const first = waits(app);
	assert.deepEqual(app.waits.trace.roots, [0]);
	assert.equal(waitPath(app.waits.trace, 0).length, 5000);
	assert.match(text(first), /Check what failed/);
	nodes(first).find(n => n.props?.class === 'wait-route').props.onclick();
	let tree = waits(app);
	assert.equal(nodes(tree).filter(n => n.tag === 'li').length, 12);
	assert.match(text(tree), /1–12 of 5,000/);
	nodes(tree).find(n => n.tag === 'button' && text(n) === 'Next').props.onclick();
	tree = waits(app);
	assert.match(text(tree), /13–24 of 5,000/);
	assert.equal(nodes(tree).filter(n => n.tag === 'li').length, 12);
});

test('live integration invalidates the trace, stale links do nothing, and no command is sent', () => {
	const app = { rows: [before('ui', 1), row('api', 'asking')], goal: { executor: 'fake', needs: [], counts: {}, running: true },
		places: new Map(), clips: [], remarks: [], chosen: new Set(), schedule() {}, select: assert.fail, tell: assert.fail, now: () => 1 };
	waitButton(app, 0).props.onclick({});
	const old = waits(app);
	const link = nodes(old).find(n => n.props?.['data-ticket'] === 'api');
	take(app, { goal: app.goal, rows: [[0, row('ui', 'working')], [1, row('api', 'integrated')]], clips: [], length: 2, frame: {} });
	link.props.onclick();
	assert.match(text(waits(app)), /no longer waiting/);
	assert.doesNotMatch(text(waits(app)), /exact request/);
	app.lost = 5;
	assert.match(text(waits(app)), /Disconnected/);
	waits(app).props.oncancel();
	assert.equal(app.waits, undefined);
});

test('a source lists direct waits first, without double-counting a diamond or planned work', () => {
	const rows = [
		row('base', 'asking'),
		before('left', 0), before('right', 0), before('end', 1, 2),
		row('test', 'claimed', { relies_on: [0], dispatch: { reason: 'check_dependency', other: 0 } }),
		row('scope', 'waiting', { dispatch: { reason: 'overlap', other: 0 } }),
		row('draft', 'waiting', { depends_on: [0], suggested: 'add', dispatch: { reason: 'prerequisite' } }),
		row('author', 'working', { relies_on: [0] }),
		{ ...before('held', 0), held: true }, before('after-hold', 8),
	];
	const { order, via } = waitingFor(rows, 0);
	assert.deepEqual(order, [1, 2, 4, 5, 3]);
	assert.deepEqual(pathToSource(via, 3), [3, 1, 0]);
	assert.deepEqual(pathToSource(via, 4), [4, 0]);
	assert.deepEqual(pathToSource(via, 5), [5, 0]);
});

function watch(rows, summary) {
	const app = {
		rows, waitSummary: summary, places: new Map(rows.map((row, i) => [row.id, i])),
		goal: { executor: 'fake', mode: 'draft', running: false, needs: [], counts: {} },
		indexOf: id => app.places.get(id) ?? -1, schedule() {}, now: () => 1,
		select: assert.fail, tell: assert.fail, clips: [], remarks: [], chosen: new Set(),
	};
	waitOverviewButton(app).props.onclick({});
	return app;
}

test('the overview keeps the chosen source during a reorder, then handles its removal', () => {
	const a = { ticket: 'one', waiting: 2, direct: 1, shared: 1 };
	const b = { ticket: 'two', waiting: 1, direct: 1, shared: 1 };
	const rows = [row('one', 'asking'), row('two', 'parked'), before('join', 0), before('end', 1, 2)];
	const app = watch(rows, { sources: [a, b], shared_rows: [3], shared: 1, waiting: 2 });
	const first = waits(app);
	assert.match(text(first), /Dispatch preview/);
	assert.match(text(first), /Waiting on multiple sources · 1/);
	const button = (tree, cls) => nodes(tree).find(n => n.props?.class === cls);
	button(first, 'wait-expand').props.onclick();
	let tree = waits(app);
	const finish = nodes(tree).find(n => n.props?.['data-waiter'] === 'end');
	assert.match(text(finish), /Indirect wait.*Also waiting on other sources/);
	button(finish, 'wait-route').props.onclick();
	const update = (rows, waits) => take(app, { goal: app.goal, rows, waits, clips: [], length: 4, frame: {} });
	update([], { ...app.waitSummary, sources: [b, a] });
	tree = waits(app);
	assert.deepEqual(nodes(tree).filter(n => n.props?.['data-root']).map(n => n.props['data-root']), ['one', 'two']);
	assert.match(text(tree), /Hide path/);
	update([[1, row('two', 'integrated')]], { sources: [{ ...a, shared: 0 }], waiting: 2, shared: 0, shared_rows: [] });
	update([], undefined);
	tree = waits(app);
	assert.doesNotMatch(text(tree), /Also waiting on other sources/);
	assert.match(text(tree), /Hide path/);
	const old = nodes(tree).find(n => n.props?.['data-ticket'] === 'one');
	update([[0, row('one', 'integrated')], [2, row('join', 'working')]],
		{ sources: [{ ...b, ticket: 'join', shared: 0 }], waiting: 1, shared: 0, shared_rows: [] });
	old.props.onclick();
	tree = waits(app);
	assert.match(text(tree), /no longer a wait source/);
	assert.doesNotMatch(text(tree), /Hide path/);
	update([[3, row('end', 'integrated')]], { sources: [], shared_rows: [], waiting: 0, shared: 0 });
	assert.equal(waitOverviewButton(app), undefined);
	assert.match(text(waits(app)), /No tickets are waiting/);
});

test('a large overview loads one compact page at a time and stays read-only when disconnected', () => {
	const rows = Array.from({ length: 5000 }, (_, i) => i ? before('t' + i, i - 1) : row('base', 'asking'));
	const app = watch(rows, { sources: [{ ticket: 'base', waiting: 4999, direct: 1, shared: 0 }],
		shared_rows: [], waiting: 4999, shared: 0, overlaps: 1, unresolved: 2 });
	app.lost = 1;
	const first = waits(app);
	assert.match(text(first), /Disconnected/);
	assert.match(text(first), /Incomplete paths · 2/);
	assert.match(text(first), /file conflict/);
	assert.equal(app.waits.affected, undefined);
	nodes(first).find(n => n.props?.class === 'wait-expand').props.onclick();
	const tree = waits(app);
	const children = tree => nodes(tree).filter(n => n.props?.['data-waiter']);
	assert.equal(children(tree).length, 12);
	assert.equal(pathToSource(app.waits.affected.via, 4999).length, 5000);
	nodes(tree).find(n => n.props?.class === 'wait-more').props.onclick();
	assert.equal(children(waits(app)).length, 24);
	assert.ok(nodes(waits(app)).length < 400);
});

test('search matches the whole list of sources by ID or title, even on the last page', () => {
	const rows = Array.from({ length: 90 }, (_, i) => row('src-' + i, 'asking', { title: 'Ticket ' + i }));
	rows[89].title = '核對小計';
	const sources = rows.map(r => ({ ticket: r.id, waiting: 1, direct: 1, shared: 1 }));
	rows.push(before('join', ...sources.map((_, i) => i)));
	const app = watch(rows, { sources, shared_rows: [90], shared: 1, waiting: 1 });
	const roots = () => nodes(waits(app)).map(n => n.props?.['data-root']).filter(Boolean);
	const search = value => nodes(waits(app)).find(n => n.tag === 'input').props.oninput({ target: { value } });
	assert.equal(roots().length, 12);
	search('核對');
	assert.deepEqual(roots(), ['src-89']);
	search(' Src-75 ');
	assert.deepEqual(roots(), ['src-75']);
	search('anything else');
	assert.deepEqual(roots(), []);
	assert.match(text(waits(app)), /None found/);
	search('');
	assert.equal(roots().length, 12);
	assert.equal(app.filter, undefined);
});

test('a guest can trace and inspect without being asked to decide or release a hold', () => {
	const rows = [
		row('permit', 'asking'), row('retry', 'parked'),
		row('paused', 'waiting', { held: true, dispatch: { reason: 'held' } }),
		before('publish', 0, 1, 2),
	];
	const sources = rows.slice(0, 3).map(r => ({ ticket: r.id, waiting: 1, direct: 1, shared: 1 }));
	const app = watch(rows, { sources, shared_rows: [3], waiting: 1, shared: 1 });
	app.guest = true;
	app.goal.state = 'needs_you';
	const summary = text(waits(app));
	assert.doesNotMatch(summary, /your answer|Waiting for you|Release this ticket|before deciding/);
	assert.match(summary, /Waiting for the owner's approval/);
	assert.match(summary, /The owner put this ticket on hold/);
	waitButton(app, 3).props.onclick({});
	assert.doesNotMatch(text(waits(app)), /your answer|Waiting for you|Release this ticket|before deciding/);
	assert.match(text(waits(app)), /Only the owner/);
});
