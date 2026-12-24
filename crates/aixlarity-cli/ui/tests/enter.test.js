import assert from 'node:assert/strict';
import test from 'node:test';
import { enter } from '../api.js';

/** A browser that has just opened `address`, as far as `enter` looks at it. */
function open(address) {
	const kept = new Map();
	const place = {
		getItem: name => kept.get(name) ?? null,
		setItem: (name, value) => kept.set(name, value),
		removeItem: name => kept.delete(name),
	};
	const asked = [];
	Object.assign(globalThis, {
		location: new URL(address),
		sessionStorage: place,
		localStorage: place,
		history: { replaceState: (_state, _title, next) => { globalThis.location = new URL(next, address); } },
		fetch: async (path, { body }) => {
			asked.push([path, body]);
			return new Response(JSON.stringify({ key: 'k', guest: false }), { headers: { 'content-type': 'application/json' } });
		},
	});
	return { asked, kept };
}

test('a link opens the page wherever its code stands, and the code leaves the address', async () => {
	for (const address of [
		'http://127.0.0.1:4767/#enter=abc&project=/work/a%20b&goal=g-1',
		// GitHub's sign-in loses all that stands behind a #.
		'https://fluffy-tribble-4767.app.github.dev/?enter=abc&project=/work/a%20b&goal=g-1',
	]) {
		const { asked, kept } = open(address);
		await enter();
		assert.deepEqual(asked, [['/api/enter', 'abc']]);
		assert.equal(kept.get('aixlarity-key'), 'k');
		assert.equal(location.pathname + location.search + location.hash, '/#project=/work/a%20b&goal=g-1');
	}
});

test('an address without a code asks for nothing', async () => {
	const { asked } = open('https://fluffy-tribble-4767.app.github.dev/#project=/work');
	await enter();
	assert.deepEqual(asked, []);
	assert.equal(location.hash, '#project=/work');
});
