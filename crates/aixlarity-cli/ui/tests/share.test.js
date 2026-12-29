import assert from 'node:assert/strict';
import { test } from 'node:test';
import { render } from '../dom.js';
import { share } from '../share.js';
import { page } from './page.js';

const address = 'https://example.invalid';
const id = 'recipe-site-0ab3';
const nodes = root => [root, ...(root.childNodes ?? []).flatMap(nodes)];
const button = (root, name) => nodes(root).find(n => n.tag === 'button' && n.text === name);
const appFor = () => ({
	project: '/never-copy/project', id, goal: { id, title: 'Private title' },
	sharing: { state: { address } }, schedule() {}, report() {},
});

test('the pairing command names only the goal being viewed and never enables paid actions', () => {
	const root = page();
	const app = appFor();
	const draw = () => render(root, share(app, () => assert.fail('unexpected request')));
	draw();
	assert.equal(root.find('code').text, 'aixlarity mobile recipe-site-0ab3');
	assert.ok(button(root, 'Copy pairing command'));
	assert.match(root.text, /Free.*one desktop/);
	assert.match(root.text, /Pro.*remote controls/);
	assert.match(root.text, /full control/i);
	assert.doesNotMatch(root.text, /allow-resume|Private title|never-copy/);
	app.sharing.state.mac_app = 'system';
	draw();
	assert.equal(root.find('code').text, '/Applications/Aixlarity.app/Contents/Helpers/aixlarity mobile recipe-site-0ab3');
	app.sharing.state.mac_app = 'home';
	draw();
	assert.equal(root.find('code').text, '~/Applications/Aixlarity.app/Contents/Helpers/aixlarity mobile recipe-site-0ab3');
	app.sharing.state.mac_app = '/private/path';
	draw();
	assert.equal(root.find('code').text, 'aixlarity mobile recipe-site-0ab3');
	for (const wrong of ['other-1234', '', 'partial', '-option-0aa0', 'a b-1234', 'goal-1234\n', 'a/b-1234', 'goal-12ab&&more']) {
		app.id = wrong;
		app.goal.id = wrong === 'other-1234' ? id : wrong;
		draw();
		assert.equal(button(root, 'Copy pairing command'), undefined, wrong);
	}
	app.guest = true;
	draw();
	assert.equal(root.text, '');
});

test('a delayed response cannot replace a newer dialog, even after returning to the same goal', async () => {
	for (const failed of [false, true]) {
		const app = appFor();
		const root = page();
		let finish;
		render(root, share(app, (method, params, folder) => {
			assert.equal(method, 'share/link');
			assert.deepEqual(params, { goal: id, guest: true });
			assert.equal(folder, app.project);
			return new Promise((resolve, reject) => {
				finish = () => failed ? reject(new Error('old failure')) : resolve({ address, link: 'old link' });
			});
		}));
		const old = button(root, 'Read-only link').onclick();
		assert.equal(app.sharing.busy, true);
		app.sharing = appFor().sharing;
		render(root, share(app, async () => ({ address, link: 'new link' })));
		await button(root, 'Read-only link').onclick();
		const current = app.sharing;
		assert.equal(current.link, 'new link');
		finish();
		await old;
		assert.equal(app.sharing, current);
		assert.equal(app.sharing.problem, undefined);
	}
});

test('replacing a browser link immediately hides the old QR even when the request fails', async () => {
	const app = appFor();
	const root = page();
	app.sharing = { state: { address }, link: 'old guest link', isGuest: true };
	const draw = () => render(root, share(app, async (method, params) => {
		assert.equal(method, 'share/link');
		assert.equal(params.guest, false);
		throw new Error('connection lost');
	}));
	draw();
	assert.ok(root.find('img'));
	const pending = button(root, 'Full control link').onclick();
	draw();
	assert.equal(root.find('img'), undefined);
	await pending;
	draw();
	assert.match(root.text, /connection lost/);
	assert.doesNotMatch(root.text, /old guest link/);
	assert.equal(root.find('img'), undefined);
});
