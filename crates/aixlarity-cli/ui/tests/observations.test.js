import assert from 'node:assert/strict';
import { test } from 'node:test';
import { board, rate, status, totals } from '../observations.js';

const now = 1_800_000_000_000;
const result = (id, passed, completed) => ({
	id, started_at: now, demo: false,
	measurement: { stats: { passed, completed, mismatches: completed - passed, refusal_tests: 0, refusals: 0 } },
});

test('24 hours of model results use completed questions and never mix in the demo or future data', () => {
	const example = { ...result('demo', 0, 7), demo: true };
	const first = result('a', 1, 1);
	const second = result('b', 2, 6);
	Object.assign(second.measurement.stats, { refusals: 1, refusal_tests: 2 });
	const runs = [example, first, second, result('missing', 0, 0),
		{ ...first, started_at: now - 86400001 }, { ...first, started_at: now + 1 }];
	const day = totals(runs, now, false);
	assert.deepEqual([day.passed, day.total, day.changed, day.refusals, day.ordinary], [3, 7, 4, 1, 2]);
	assert.deepEqual(totals(runs, now, true).recent, [example]);
	assert.equal(rate(0, 0), '—');
	assert.equal(rate(0, 1), '0%');
	assert.doesNotThrow(() => board({ runs: [], demo: false }, () => {}));
});

test('the latest review replaces its original scan without counting the opinion as a second local risk', () => {
	const scan = { id: 'i', demo: false, started_at: now - 10, counts: { high: 1, medium: 1, critical: 0 },
		audit: { findings: [{ severity: 'high' }, { severity: 'medium' }] } };
	const review = { ...scan, id: 'ii', review_of: scan.id, started_at: now, opinion: { answer: { verdict: 'fail' } },
		counts: { ...scan.counts, high: 2 } };
	const day = totals([review, scan], now, false);
	assert.deepEqual(day.recent, [review]);
	assert.equal(day.high, 1);
	assert.equal(day.scans.length, 1);
	assert.match(status(review).children[0].text, /2 high or critical incl. review/);
	assert.match(status({ ...review, incomplete: true }).children[0].text, /Incomplete check/);
});

test('the latest supervision run is not treated as future data on a slow phone', () => {
	const at = Date.now() + 720000;
	const run = { ...result('recent', 3, 4), started_at: at - 1000, counts: { high: 0, medium: 0, critical: 0 } };
	Object.assign(run.measurement, { profile: 'local', suite: 'all' });
	const state = { clock: { at, received: performance.now() }, runs: [run], demo: false };
	const content = node => node.text ?? node.children.map(content).join(' ');
	assert.match(content(board(state, () => {})[1]), /3 of 4 completed questions/);
});
