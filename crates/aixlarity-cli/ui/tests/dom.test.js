import assert from 'node:assert/strict';
import { test } from 'node:test';
import { page, seen } from './page.js';
import { h, render } from '../dom.js';

const box = props => h('textarea', { oninput: () => { }, value: '', ...props });

test('what comes and goes does not disturb its neighbours', () => {
	const root = page();
	const draw = problem => render(root, h('div', {},
		problem && h('p', {}, problem),
		h('p', {}, 'Paste it here'),
		h('details', {}, h('textarea', {}))));
	draw();
	const typed = root.find('textarea');
	typed.value = 'a long text';
	Object.assign(seen, { made: 0, moved: 0 });

	draw('It cannot be read.');
	assert.equal(root.text, 'It cannot be read.Paste it here');
	assert.equal(root.find('textarea'), typed);
	assert.deepEqual(seen, { made: 1, moved: 0 });
	draw();
	assert.equal(root.text, 'Paste it here');
	assert.equal(root.find('textarea'), typed);
	assert.deepEqual(seen, { made: 1, moved: 0 }, 'an element that moves loses the focus');
});

test('a list keeps its elements by key', () => {
	const root = page();
	const draw = names => render(root, names.map(name => h('li', { key: name }, name)));
	draw(['a', 'b', 'c']);
	const [, b, c] = root.childNodes;
	draw(['c', 'x', 'b']);
	assert.deepEqual(root.childNodes.map(node => node.text), ['c', 'x', 'b']);
	assert.equal(root.childNodes[0], c);
	assert.equal(root.childNodes[2], b);
	draw([]);
	assert.equal(root.childNodes.length, 0);
});

test('a text that was sent leaves the box, also if it was typed between two drawings', () => {
	const root = page();
	render(root, box());
	root.find('textarea').value = 'typed a moment ago';
	render(root, box());
	assert.equal(root.find('textarea').value, '');
});

test('an attribute that is not wanted any more goes', () => {
	const root = page();
	render(root, h('button.on', { disabled: true, title: 'Now' }, 'Go'));
	const { attributes } = root.find('button');
	assert.deepEqual([...attributes.keys()].sort(), ['class', 'disabled', 'title']);
	render(root, h('button', { disabled: false }, 'Go'));
	assert.deepEqual([...attributes.keys()], []);
});

test('what agents write is only ever text', () => {
	const root = page();
	const title = '<img src=x onerror=alert(1)>';
	Object.assign(seen, { made: 0, moved: 0 });
	render(root, h('b', { title }, title));
	assert.equal(root.text, title);
	assert.equal(seen.made, 1);
});

test('a change of destination resets a consent tick even within one frame', () => {
	const root = page();
	const draw = provider => render(root, h('label', {}, h('input', { type: 'checkbox', checked: false }), provider));
	draw('local');
	const box = root.find('input');
	box.checked = true;
	draw('another');
	assert.equal(root.find('input'), box);
	assert.equal(box.checked, false);
});
