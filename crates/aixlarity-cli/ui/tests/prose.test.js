import assert from 'node:assert/strict';
import { test } from 'node:test';
import { page } from './page.js';
import { h, render } from '../dom.js';
import { prose } from '../prose.js';

function read(text) {
	const root = page();
	render(root, h('div', {}, prose(text)));
	const tree = node => node.tag ? [node.tag, ...node.childNodes.map(tree)] : node.text;
	return root.childNodes[0].childNodes.map(tree);
}

test('shows what agents use in a few sentences', () => {
	assert.deepEqual(read('It **works**, see `a_b*c`.\nTwo lines.\n\n## Changed\n- one `x`\n  goes on\n- two\n\n1. first\n```sh\nls *\n\n- x\n```\nend'), [
		['p', 'It ', ['b', 'works'], ', see ', ['code', 'a_b*c'], '.\nTwo lines.'],
		['p', ['b', 'Changed']],
		['ul', ['li', 'one ', ['code', 'x'], ' goes on'], ['li', 'two']],
		['ul', ['li', 'first']],
		['pre', 'ls *\n\n- x'],
		['p', 'end'],
	]);
});

test('leaves alone what only looks like it', () => {
	assert.deepEqual(read('2 * 3 * 4 and **half, `open\n<b>x</b>'), [['p', '2 * 3 * 4 and **half, `open\n<b>x</b>']]);
	assert.deepEqual(read('  '), []);
});
