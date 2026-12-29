import assert from 'node:assert/strict';
import { test } from 'node:test';
import { compare, fields, applyChoices } from '../revision.js';
import { edit, form, waitFor } from '../form.js';

const original = {
	id: 'api', title: 'First', instructions: 'Add a route', depends_on: ['schema'],
	mandate: { write: ['src'], network: [], timeout_seconds: 360 }, checks: [{ name: 'list', run: 'test list' }],
};

function draft() {
	return { ...fields(original), base: original, versions: [{ ticket: 'api', seq: 2 }], index: 0 };
}

const answer = spec => ({ specs: [spec], versions: [{ ticket: 'api', seq: 6 }] });

test('a different title and permissions arrive while typing instructions, with no automatic save', () => {
	const local = { ...draft(), instructions: 'My instructions', minutes: '6' };
	const server = { ...original, title: 'Other window', mandate: { ...original.mandate, write: ['tests'] } };
	const diff = compare(local, answer(server));
	assert.deepEqual(diff.rows.map(row => row.key), ['title', 'write']);
	assert.equal(local.title, 'First');
	assert.deepEqual(local.versions, [{ ticket: 'api', seq: 2 }]);
	applyChoices(local, diff);
	assert.equal(local.title, 'Other window');
	assert.equal(local.write, 'tests');
	assert.equal(local.instructions, 'My instructions');
	assert.equal(local.versions[0].seq, 6);
	assert.equal(local.base, server);
	assert.deepEqual(original.mandate.write, ['src']);
});

test('no implicit choice between conflicting edits, related fields stay together', () => {
	const local = { ...draft(), executor: 'codex', model: 'mine', title: 'My title',
		relies_on: ['schema'], depends_on: [] };
	const server = { ...original, executor: 'gemini', title: 'New title', depends_on: ['schema', 'data'] };
	const diff = compare(local, answer(server));
	assert.equal(diff.rows.length, 3);
	assert.ok(diff.rows.every(row => !row.choice));
	diff.rows.find(row => row.key === 'title').choice = 'draft';
	assert.equal(applyChoices(local, diff), false);
	assert.equal(local.versions[0].seq, 2);
	for (const row of diff.rows) row.choice ||= 'latest';
	assert.equal(applyChoices(local, diff), true);
	assert.equal(local.title, 'My title');
	assert.deepEqual(local.depends_on, ['schema', 'data']);
	assert.deepEqual(local.relies_on, []);
	assert.equal(local.executor, 'gemini');
	assert.equal(local.model, '');
});

test('a changed execution with identical text still requires reviewing the new revision', () => {
	const local = draft();
	const diff = compare(local, answer(original));
	assert.deepEqual(diff.rows, []);
	assert.equal(local.versions[0].seq, 2);
	assert.equal(applyChoices(local, diff), true);
	assert.equal(local.versions[0].seq, 6);
	assert.equal(compare(draft(), answer({ ...original, id: 'wrong' })), undefined);
	assert.equal(compare(draft(), { specs: [original], versions: [{ ticket: 'wrong', seq: 4 }] }), undefined);
});

test('a lost receipt check cannot resubmit an edit or restart or change its dependencies', async () => {
	const actions = [];
	const app = {
		id: 'g', project: 'p', chosen: new Set(), rows: [{ id: 'api', stage: 'ready' }, { id: 'one' }],
		goal: { executor: 'fake' }, schedule() {}, offer() {}, read() {},
		tell: async action => { actions.push(action); return { receipt: 'abc' }; },
		act: async (method, params) => {
			if (method === 'goals/specs') return answer(original);
			assert.equal(method, 'goals/change_recorded');
			assert.deepEqual(params, { receipt: 'abc' });
		},
	};
	await edit(app, 0);
	const submit = () => form(app).props.onsubmit({ preventDefault() {}, submitter: { name: 'over' } });
	await submit();
	assert.equal(app.form.receipt, 'abc');
	waitFor(app, 1);
	assert.deepEqual(app.form.depends_on, ['schema']);
	app.act = async () => ({ recorded: true });
	await submit();
	assert.equal(actions.length, 1);
	assert.equal(actions[0].restart, true);
	assert.equal(app.form, undefined);
});
