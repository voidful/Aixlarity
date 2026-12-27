import assert from 'node:assert/strict';
import { test } from 'node:test';
import { enter, feedbackUrl } from '../api.js';
import { feedback } from '../help.js';

function storage(entries = {}) {
	const map = new Map(Object.entries(entries));
	return {
		getItem: key => map.get(key) ?? null,
		setItem: (key, value) => map.set(key, value),
		removeItem: key => map.delete(key),
	};
}

const official = 'https://aixlarity.com/feedback/index.html?lang=';

test('feedback can suggest only a controlled surface and build, with no project or task information', () => {
	const shared = storage({ 'aixlarity-build': 'app-v0.17.0', 'aixlarity-key': 'secret' });
	const local = storage({ 'aixlarity-desktop': 'yes', 'aixlarity-build': 'source' });
	assert.equal(feedbackUrl('zh-Hant', local, shared), official + 'zh-TW#surface=desktop&build=source');
	assert.equal(feedbackUrl('en', storage(), shared), official + 'en#surface=browser&build=app-v0.17.0');
	for (const build of ['custom/project', 'app-v1.2.3&choice=aixlarity', 'app-v9.9.9#other', 'mobile-1.0.0-1', '']) {
		local.setItem('aixlarity-build', build);
		assert.equal(feedbackUrl('secret', local, shared), official + 'en#surface=desktop');
	}
});

test('a fresh entrance replaces the shortcut and consumes desktop hints only on this machine', async t => {
	const restore = ['location', 'history', 'sessionStorage', 'localStorage', 'fetch'].map(name => [name, globalThis[name]]);
	t.after(() => {
		for (const [name, value] of restore) {
			if (value === undefined) delete globalThis[name];
			else globalThis[name] = value;
		}
	});
	globalThis.sessionStorage = storage();
	globalThis.localStorage = storage();
	globalThis.location = { hash: '#enter=once&desktop=yes&project=/private&goal=client&build=app-v1.2.3',
		hostname: '127.0.0.1' };
	let address, calls = 0;
	globalThis.history = { replaceState: (_, __, url) => { address = url; } };
	globalThis.fetch = async (url, options) => {
		assert.equal(url, '/api/enter');
		assert.equal(options.body, 'once');
		calls++;
		return Response.json(calls === 3 ? { key: 'view', guest: true } : { key: 'private', build: 'app-v0.17.0' });
	};
	await enter();
	assert.equal(address, '/#project=/private&goal=client');
	assert.equal(feedbackUrl('en'), official + 'en#surface=desktop&build=app-v0.17.0');
	location.hostname = 'remote.example';
	await enter();
	assert.equal(feedbackUrl('en'), official + 'en#surface=browser&build=app-v0.17.0');
	await enter();
	assert.equal(feedbackUrl('en'), official + 'en#surface=browser');
	assert.equal(calls, 3);
});

test('a goal need not succeed to offer feedback, and the link never targets guests or prompts a demo', () => {
	for (const state of ['interrupted', 'paused', 'stopped', 'needs_you', 'finished', 'accepted']) {
		const node = feedback({ goal: { state, executor: 'codex', running: false } }, true);
		const link = node.children[0];
		assert.equal(link.tag, 'a');
		assert.equal(link.props.href, official + 'en#surface=browser');
		assert.equal(link.props.referrerpolicy, 'no-referrer');
		assert.equal(link.props.rel, 'noopener noreferrer');
		assert.equal(link.props.target, '_blank');
	}
	assert.equal(feedback({ guest: true }), undefined);
	for (const goal of [{ state: 'draft' }, { executor: 'fake' }, { state: 'running', running: true }]) {
		assert.equal(feedback({ goal }, true), undefined);
	}
});
