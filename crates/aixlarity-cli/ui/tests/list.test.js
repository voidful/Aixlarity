import assert from 'node:assert/strict';
import { test } from 'node:test';
import { isWanted } from '../layout.js';
import { arranged } from '../list.js';

function page() {
	return {
		rows: [0, 1, 2].map(id => ({ id, stage: 'waiting', ready: id < 2 })),
		clips: [], inUse: Infinity, filter: '',
		matches(row) {
			return isWanted(row) && (!this.only || this.only.includes(row.stage));
		},
	};
}

const shown = app => arranged(app).flatMap(group => group.indexes);

test('holding and resuming a group immediately changes its heading, even in a quiet draft', () => {
	const app = page();
	const groups = () => arranged(app).map(group => [group.name, group.indexes]);
	const original = groups();
	for (const i of [0, 1]) app.rows[i] = { ...app.rows[i], held: true };
	assert.deepEqual(groups(), [['later', [2]], ['held', [0, 1]]]);
	for (const i of [0, 1]) app.rows[i] = { ...app.rows[i], held: false };
	assert.deepEqual(groups(), original);
});

test('undo restores the whole chain before the pointer leaves the list', () => {
	const app = page();
	assert.deepEqual(shown(app), [0, 1, 2]);
	const before = app.rows.slice();
	for (const i of [0, 2]) app.rows[i] = { ...app.rows[i], stage: 'dropped' };
	assert.deepEqual(shown(app), [1]);
	app.rows = before;
	assert.deepEqual(shown(app), [0, 1, 2]);
	app.rows.push({ id: 3, stage: 'waiting', ready: true });
	assert.deepEqual(shown(app), [0, 1, 3, 2]);
});

test('filtered membership changes even when the number of matches stays the same', () => {
	const app = page();
	app.only = ['working'];
	app.rows[0] = { ...app.rows[0], stage: 'working' };
	assert.deepEqual(shown(app), [0]);
	app.rows[0] = { ...app.rows[0], stage: 'integrated' };
	app.rows[2] = { ...app.rows[2], stage: 'working' };
	assert.deepEqual(shown(app), [2]);
});

test('an update never reorders the same tickets under the pointer', () => {
	const app = page();
	assert.deepEqual(shown(app), [0, 1, 2]);
	app.rows[1] = { ...app.rows[1], first: true };
	assert.deepEqual(shown(app), [0, 1, 2]);
	app.inUse = 0;
	assert.deepEqual(shown(app), [1, 0, 2]);
});
