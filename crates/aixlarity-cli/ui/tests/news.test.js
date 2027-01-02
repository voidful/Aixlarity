import assert from 'node:assert/strict';
import { test } from 'node:test';
import { arrange } from '../needs.js';
import { take } from '../news.js';

const row = (id, stage = 'waiting', more = {}) => ({ id, title: id, area: 'src', stage, depends_on: [], ...more });
const clip = (from, more) => ({ from, until: from + 60, lane: 0, ...more });
const goal = (more = {}) => ({ needs: [], counts: { working: 0 }, request: null, refused: null, ...more });

function news(rows, clips, more = {}) {
	return {
		at: 1000, now: 10, runs: true, goal: goal(), rows, clips, length: Math.max(0, ...rows.map(([index]) => index + 1)),
		frame: { range: 100, bands: [] }, forecast: { at: 1000, finish: 5, pace: {} }, news: [], ...more,
	};
}

/** The page without a page. It writes down what is done to it. */
function page() {
	const done = [];
	const app = {
		rows: [], clips: [], places: new Map(), chosen: new Set(), words: { plan: '', tell: '' }, needs: [], remarks: [], done,
		indexOf: id => app.rows[app.places.get(id)]?.id === id ? app.places.get(id) : -1,
	};
	for (const name of ['report', 'show', 'closeTicket', 'read', 'select']) {
		app[name] = (...args) => done.push([name, args[0]]);
	}
	return app;
}

test('only what is different is told, and the rest stays', () => {
	const app = page();
	take(app, news([[0, row('a')], [1, row('b')]], [[0, clip(0)], [1, clip(60, { beyond: true, cuts: [70] })]]));
	const [first, second] = app.clips;
	take(app, news([[1, row('b', 'working')]], [[1, clip(5)]], { frame: undefined, forecast: undefined, news: undefined, length: 2 }));
	assert.equal(app.clips[0], first);
	assert.equal(app.clips[1], second, 'the same object, so that nothing is drawn anew');
	assert.deepEqual([second.from, second.beyond, second.cuts], [5, false, []]);
	assert.equal(second.row.stage, 'working');
	assert.equal(app.scene.frame.range, 100);
	assert.equal(app.forecast.finish, 5);
});

test('a suggestion that is gone leaves nothing behind', () => {
	const app = page();
	take(app, news([[0, row('a')], [1, row('new', 'waiting', { suggested: 'add' })]], [[0, clip(0)], [1, clip(60)]]));
	app.remarks = [{ tickets: ['new'], text: 'smaller' }];
	app.chosen = new Set([0, 1]);
	app.selected = 1;
	take(app, news([], [], { length: 1 }));
	assert.deepEqual([app.rows.length, app.clips.length], [1, 1]);
	assert.equal(app.indexOf('new'), -1);
	assert.deepEqual([[...app.chosen], app.remarks], [[0], []]);
	assert.deepEqual(app.done, [['closeTicket', undefined]]);
});

test('what agents do does not move what the user looks at', () => {
	const app = page();
	const look = {
		view: 'list', zoom: 8, cursor: 1, selected: undefined, hover: 0, filter: 'b', only: undefined, sort: 'cost',
		folds: new Set(['later']), popover: 'agents', verb: 'tell', form: undefined, reveal: undefined, afterDraw: undefined,
	};
	Object.assign(app, look);
	const busy = { stage: 'busy', text: 'more', add: [] };
	take(app, news([[0, row('a')], [1, row('b')]], [[0, clip(0)], [1, clip(60)]], { goal: goal({ request: busy }) }));
	const need = { kind: 'approve', title: 'Delete folders', items: [{ ticket: 'a', call: '1' }] };
	const ready = { stage: 'ready', text: 'more', add: ['c'] };
	take(app, news([[0, row('a', 'asking')], [2, row('c', 'waiting', { suggested: 'add' })]], [[0, clip(0)], [2, clip(90)]],
		{ goal: goal({ needs: [need], request: ready, counts: { working: 3 } }) }));
	for (const [name, value] of Object.entries(look)) {
		assert.equal(app[name], value, name);
	}
	assert.deepEqual(app.done.map(([name]) => name), ['report'], 'it only says that there is something to see');
});

test('decisions about work that stands still come first', () => {
	const app = page();
	const kinds = ['suggestion', 'approve', 'accept', 'look'].map(kind => ({ kind, title: kind, items: [{ ticket: kind }] }));
	app.goal = goal({ needs: kinds });
	arrange(app, false);
	assert.deepEqual(app.needs.map(({ kind }) => kind), ['approve', 'look', 'suggestion', 'accept']);
	assert.deepEqual([...app.asks].map(([ticket, { number }]) => [ticket, number]), [['approve', 1], ['look', 2]],
		'a number means that work waits for this ticket');
});

test('while the user reads them, decisions keep their places', () => {
	const app = page();
	const need = (title, ...tickets) => ({ kind: 'approve', title, items: tickets.map(ticket => ({ ticket })) });
	const titles = () => app.needs.map(({ title, items }) => `${title}: ${items.map(({ ticket }) => ticket)}`);
	app.goal = goal({ needs: [need('delete', 'a', 'b'), need('install', 'c')] });
	arrange(app, true);
	app.goal = goal({ needs: [need('push', 'x'), need('install', 'c'), need('delete', 'd', 'b', 'a')] });
	arrange(app, true);
	assert.deepEqual(titles(), ['delete: a,b,d', 'install: c', 'push: x']);
	arrange(app, false);
	assert.deepEqual(titles(), ['push: x', 'install: c', 'delete: d,b,a']);
});

test('an open ticket never pairs an updated stage with the previous evidence', () => {
	const app = page();
	for (const [previous, next, invalid] of [
		[row('a'), row('a', 'working'), true],
		[row('a', 'verified'), row('a', 'integrated'), true],
		[row('a', 'waiting', { suggested: 'add' }), row('a'), true],
		[row('a'), row('b'), true],
		[row('a', 'working', { version: 1 }), row('a', 'working', { version: 2 }), true],
		[row('a', 'working'), row('a', 'working', { elapsed: 1234 }), false],
	]) {
		take(app, news([[0, previous]], []));
		app.selected = 0;
		app.dossier = { index: 0, data: 'earlier snapshot' };
		take(app, news([[0, next]], []));
		assert.equal(app.selected, 0);
		assert.equal(app.dossier === undefined, invalid);
		assert.deepEqual(app.done.at(-1), ['read', undefined]);
	}
});
