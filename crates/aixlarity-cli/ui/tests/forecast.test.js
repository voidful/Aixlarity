import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { timeLeft } from '../header.js';

const text = node => node.text ?? node.children.map(text).join(' ');

test('an estimate for only part of the work is never presented as the finish of the whole goal', () => {
	const goal = { running: true, mode: 'running', counts: { total: 5, integrated: 2, blocked: 0, held: 0 } };
	const forecast = { at: Date.now(), pace: { basis: 2 }, finish: 60000, unaffordable: 1 };
	const show = () => text(timeLeft({ goal, forecast }));
	assert.equal(show(), 'Unknown time left');
	forecast.unaffordable = 0;
	assert.match(show(), /≈/);
	goal.counts.held = 1;
	assert.equal(show(), 'Unknown time left');
	goal.counts.held = 0;
	forecast.finish = 0;
	assert.equal(show(), 'Updating time left');
	goal.mode = 'draining';
	assert.equal(show(), 'Unknown time left');
	goal.mode = 'draft';
	assert.equal(timeLeft({ goal, forecast }), null);
});
