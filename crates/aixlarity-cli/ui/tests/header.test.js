import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readPanel } from '../header.js';

for (const key of ['found', 'times']) {
	test(`${key}: earlier answers cannot overwrite another project or a newer request`, async () => {
		const app = { project: '/a', id: 'same', schedule() {} };
		const answer = title => key === 'found' ? [title] : { times: [title] };
		let finish;
		const slow = () => readPanel(app, key, 7, (method, params, project) => {
			assert.equal(method, key === 'times' ? 'goals/agents' : 'goals/findings');
			assert.equal(params.goal, 'same');
			assert.equal(project, app.project);
			return new Promise(resolve => { finish = resolve; });
		});
		const old = slow();
		app.project = '/b';
		app[key] = undefined;
		await readPanel(app, key, 7, () => answer('b'));
		finish(answer('a'));
		await old;
		assert.deepEqual(app[key].list, ['b']);
		const older = slow();
		await readPanel(app, key, 8, () => answer('newer'));
		finish(answer('older'));
		await older;
		assert.deepEqual(app[key].list, ['newer']);
		const previousOwner = slow();
		app.guest = true;
		app[key] = undefined;
		finish(answer('private'));
		await previousOwner;
		let requested = false;
		await readPanel(app, key, 9, () => { requested = true; });
		assert.equal(requested, false);
		assert.equal(app[key], undefined);
	});

	test(`${key}: connection failure allows a retry without an agent update`, async () => {
		const app = { project: '/a', id: 'g', schedule() {} };
		await readPanel(app, key, 4, () => { throw new Error('offline'); });
		assert.equal(app[key].failed, true);
		await readPanel(app, key, 4, () => key === 'found' ? [] : { times: [] });
		assert.deepEqual(app[key].list, []);
		assert.equal(app[key].failed, undefined);
	});
}
