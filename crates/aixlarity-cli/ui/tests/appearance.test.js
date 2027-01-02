import assert from 'node:assert/strict';
import { test } from 'node:test';
import { projects, nothingChosen } from '../projects.js';

const find = (node, match) => match(node) ? node : node.children?.map(child => find(child, match)).find(Boolean);

test('a local folder and the built-in demo are available before connecting GitHub', () => {
	for (const history of [[], [{ name: 'Recipes', path: '/recipes', goals: 0 }]]) {
		const app = { schedule() {}, hall: { ...nothingChosen(), known: { projects: history, shelf: '/work' } } };
		const screen = projects(app);
		const launch = find(screen, node => node.props?.class === 'browser-pane');
		assert.ok(find(launch, node => node.text === 'Choose a folder…'));
		assert.ok(find(launch, node => node.props?.['data-demo'] === ''));
		assert.equal(Boolean(find(screen, node => node.props?.class === 'recent')), !!history.length);
		const github = find(screen, node => node.tag === 'button' && find(node, n => n.text === 'From GitHub'));
		github.props.onclick();
		assert.ok(find(projects(app), node => node.props?.class === 'copy'));
	}
});

test('theme selection persists and follows system changes only in automatic mode', async () => {
	const callbacks = [];
	const system = { matches: true, addEventListener: (_, fn) => callbacks.push(fn) };
	const preferences = new Map();
	const before = Object.fromEntries(['matchMedia', 'document', 'localStorage'].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
	try {
		Object.defineProperties(globalThis, {
			matchMedia: { value: () => system, configurable: true },
			document: { value: { documentElement: { dataset: {} } }, configurable: true },
			localStorage: { value: { getItem: k => preferences.get(k), setItem: (k, v) => preferences.set(k, v) }, configurable: true },
		});
		const { appearance, initAppearance } = await import('../appearance.js?test');
		initAppearance();
		const select = () => find(appearance(), node => node.tag === 'select').props;
		const change = value => select().onchange({ target: { value } });
		const theme = () => document.documentElement.dataset.theme;
		assert.equal(theme(), 'dark');
		change('light');
		assert.equal(theme(), 'light');
		callbacks[0]();
		assert.equal(theme(), 'light');
		const next = await import('../appearance.js?next');
		next.initAppearance();
		assert.equal(find(next.appearance(), node => node.tag === 'select').props.value, 'light');
		change('system');
		assert.equal(theme(), 'dark');
		system.matches = false;
		callbacks[0]();
		assert.equal(theme(), 'light');
	} finally {
		for (const [key, descriptor] of Object.entries(before)) {
			if (descriptor) Object.defineProperty(globalThis, key, descriptor);
			else delete globalThis[key];
		}
	}
});
