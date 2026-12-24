import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clipAt, clipsIn, enoughAgents, linesAt, pins, place, withDependents } from '../layout.js';

const MINUTE = 60_000;

const row = (stage, more = {}) => ({ area: 'src', stage, began: stage === 'waiting' ? undefined : 0, depends_on: [], ...more });

/** What the program would say about a goal with `tickets`, of which `agents` run at once. */
function scene(tickets, agents, { areas = 9, now = 30 * MINUTE } = {}) {
	const each = Math.ceil(agents / areas);
	const rounds = Math.ceil(tickets / agents);
	const length = 2 * now / rounds;
	const clips = Array.from({ length: tickets }, (_, index) => {
		const from = Math.floor(index / agents) * length;
		const until = from + length;
		return {
			index, from, until, lane: Math.floor(index % agents / areas), cuts: [],
			row: row(until <= now ? 'integrated' : from < now ? 'working' : 'waiting', { area: `src/part${index % areas}` }),
		};
	});
	const bands = Array.from({ length: areas }, (_, i) => ({ name: `src/part${i}`, lanes: each, done: 0, total: 1 }));
	return { frame: { range: 2.1 * now, breaks: [], bands, past: [], ahead: [] }, clips, now };
}

const screen = { width: 1000, height: 640, zoom: 1 };

test('a thousand tickets of a hundred agents fit one screen', () => {
	const shown = place({ ...scene(1000, 100), ...screen });
	assert.equal(shown.drawn.length, 1000);
	assert.ok(shown.height <= 640, `it is ${shown.height} pixels high`);
	assert.ok(shown.drawn.every(clip => clip.x >= 0 && clip.x + clip.w <= 1000 && clip.y + shown.lane <= 640));
});

test('a few tickets have room for a title and more', () => {
	const shown = place({ ...scene(12, 4, { areas: 2 }), ...screen });
	assert.ok(shown.lane >= 80, `a lane has ${shown.lane} pixels`);
});

test('who is late reaches the present, and nobody begins in the past', () => {
	const clips = [
		{ index: 0, from: 0, until: MINUTE, lane: 0, cuts: [], row: row('working') },
		{ index: 1, from: MINUTE, until: 3 * MINUTE, lane: 1, cuts: [], row: row('waiting') },
		{ index: 2, from: 0, until: MINUTE, lane: 2, cuts: [], row: row('integrated') },
	];
	const frame = { range: 100 * MINUTE, breaks: [], bands: [{ name: 'src', lanes: 3 }] };
	const now = 50 * MINUTE;
	const [late, next, done] = place({ frame, clips, now, ...screen }).drawn;
	assert.equal(late.end, now);
	assert.deepEqual([next.start, next.end], [now, now + MINUTE]);
	assert.equal(done.end, MINUTE);
});

test('a ticket that did not move keeps its line, and where one was removed is a hole', () => {
	const goal = scene(30, 5, { areas: 3 });
	const first = place({ ...goal, ...screen });
	first.drawn.forEach(clip => {
		clip.line = 'drawn';
	});
	goal.clips[29] = undefined;
	const { clips, drawn } = place({ ...goal, ...screen, now: goal.now + 1000 });
	assert.equal(drawn.length, 29);
	assert.equal(clips[29], undefined);
	assert.equal(clips[0], first.clips[0], 'the same object as before');
	assert.equal(clips[0].line, 'drawn');
});

test('agents change the scale only while everything is meant to fit', () => {
	const goal = scene(100, 10);
	const before = place({ ...goal, ...screen });
	const frame = { ...goal.frame, range: 2 * goal.frame.range, bands: goal.frame.bands.map(band => ({ ...band, lanes: 9 })) };
	const fits = place({ ...goal, ...screen, frame, kept: before.kept });
	assert.equal(fits.scale, before.scale / 2);
	assert.ok(fits.lane < before.lane);

	const near = place({ ...goal, ...screen, zoom: 4, kept: before.kept });
	const later = place({ ...goal, ...screen, zoom: 4, frame, kept: near.kept });
	assert.equal(later.scale, near.scale);
	assert.equal(later.lane, near.lane);
	assert.equal(later.width, 2 * near.width, 'there is more to scroll to instead');
});

test('of a long list only the lines on the screen are drawn', () => {
	assert.deepEqual(linesAt(1000, 32, 3200, 3200 + 640, 0), [100, 120]);
	assert.deepEqual(linesAt(1000, 32, -500, 140, 0), [0, 5]);
	assert.deepEqual(linesAt(10, 32, 5000, 5640, 0), [10, 10]);
	const [first, last] = linesAt(1000, 32, 3200, 3840);
	assert.ok(first < 100 && last > 120, 'and a few more, for scrolling');
});

test('a hair can be hit by the closest pixel, and empty space by none', () => {
	const drawn = [{ x: 10, w: 80, y: 0 }, { x: 10, w: 80, y: 4 }];
	assert.equal(clipAt({ drawn, lane: 1.5 }, 50, 1), drawn[0]);
	assert.equal(clipAt({ drawn, lane: 1.5 }, 50, 3.5), drawn[1]);
	assert.equal(clipAt({ drawn, lane: 1.5 }, 95, 4), drawn[1]);
	assert.equal(clipAt({ drawn, lane: 1.5 }, 50, 30), undefined);
	assert.deepEqual(clipsIn({ drawn, lane: 1.5 }, { x: 200, y: 6 }, { x: 80, y: 3 }), [drawn[1]]);
});

test('numbers do not cover each other', () => {
	const all = [0, 3, 5, 40].map(y => ({ y, x: 0 }));
	const placed = pins(all, 2, 18).map(({ y, column }) => [y, column]);
	assert.deepEqual(placed, [[1, 0], [1, 1], [1, 2], [41, 0]]);
});

test('who waits for a ticket, directly or not', () => {
	const rows = [row('waiting'), row('waiting', { depends_on: [0] }), row('waiting', { depends_on: [1] }), row('waiting'),
		row('integrated', { depends_on: [0] })];
	assert.deepEqual([...withDependents(rows, [0])], [0, 1, 2]);
	assert.deepEqual([...withDependents(rows, [3])], [3]);
});

test('more agents than this do not finish sooner', () => {
	assert.equal(enoughAgents([[1, 100], [2, 52], [4, 30], [8, 29.5], [16, 29.5]]), 4);
});
