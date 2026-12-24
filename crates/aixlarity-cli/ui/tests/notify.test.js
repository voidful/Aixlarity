import assert from 'node:assert/strict';
import { test } from 'node:test';
import { callAbout, reasonToLook } from '../notify.js';

const goal = (state, needs = 0, total = 3) => ({ title: 'Recipes', state, needs: Array(needs).fill({}), counts: { total } });

test('knows when somebody is worth calling', () => {
	assert.equal(reasonToLook(goal('running')), undefined);
	assert.equal(reasonToLook(goal('running', 2)), 'needed');
	assert.equal(reasonToLook(goal('finished', 1)), 'finished');
	assert.equal(reasonToLook(goal('planning', 0, 0)), undefined);
	assert.equal(reasonToLook(goal('draft')), 'planned');
	assert.equal(reasonToLook(goal('draft', 0, 0)), undefined);
});

test('calls once for each reason, and not while somebody looks', () => {
	const calls = [];
	globalThis.Notification = class {
		static permission = 'granted';
		constructor(title, { tag }) {
			calls.push(`${title}: ${tag}`);
		}
	};
	globalThis.localStorage = { getItem: () => 'yes' };
	globalThis.document = { hidden: true, hasFocus: () => false };
	// What is so when the page opens is no news.
	callAbout('a', goal('running', 1));
	callAbout('a', goal('running', 3));
	assert.deepEqual(calls, []);
	callAbout('a', goal('running'));
	callAbout('a', goal('running', 1));
	callAbout('a', goal('running', 2));
	assert.deepEqual(calls, ['Recipes: a needed']);
	callAbout('a', goal('running'));
	document.hidden = false;
	document.hasFocus = () => true;
	callAbout('a', goal('running', 1));
	assert.equal(calls.length, 1);
	document.hasFocus = () => false;
	callAbout('a', goal('finished', 1));
	assert.deepEqual(calls.slice(1), ['Recipes: a finished']);
});
