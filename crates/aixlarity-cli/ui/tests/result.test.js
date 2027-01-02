import assert from 'node:assert/strict';
import { test } from 'node:test';
import { decision } from '../needs.js';
import { chosenRevision, outdated, readResult, result } from '../result.js';
import { render } from '../dom.js';
import { page } from './page.js';

const patch = (before, after, name = 'orders.txt') =>
	`diff --git a/${name} b/${name}\n@@ -1 +1 @@\n-${before}\n+${after}\n`;
const a = { revision: 'a', integrated: 1, diff: patch('base', 'first'), authors: { 'orders.txt': [0] } };
const b = {
	revision: 'b', integrated: 2, diff: patch('base', 'second'), authors: { 'orders.txt': [0, 1] },
	recent: { since: 'a', integrated: 1, diff: patch('first', 'second'), authors: { 'orders.txt': [1] } },
};
function open() {
	const calls = [];
	const app = {
		id: 'g', project: '/shop', view: 'result', guest: false,
		info: { origin: 'sample/shop', origin_version: 'here' },
		goal: { counts: { integrated: 1, total: 2 }, result_revision: 'a' },
		rows: [{ title: 'First ticket' }, { title: 'Second ticket' }],
		schedule() {}, report() {}, calls, reply: a,
		async act(method, params, project) { calls.push({ method, params, project }); return app.reply; },
		look: recent => readResult(app, recent),
	};
	return app;
}
const next = app => {
	app.goal.counts.integrated = 2;
	app.goal.result_revision = 'b';
	app.reply = b;
};
const nodes = item => [item, ...(item.children || []).flatMap(nodes)];
const control = (tree, key) => nodes(tree).find(node => node.props?.['data-result'] === key)?.props;
const action = (app, key) => control(decision(app, { kind: 'accept', title: 'Ready' }), key);
const content = tree => nodes(tree).map(n => n.text || '').join(' ');

test('new work leaves the old file in place and never allows a late click to apply or publish it', async () => {
	const app = open();
	await readResult(app);
	const root = page();
	render(root, result(app));
	const file = root.find('table');
	const put = action(app, 'apply').onclick;
	const send = action(app, 'send').onclick;
	next(app);
	render(root, result(app));
	assert.equal(root.find('table'), file);
	assert.match(root.text, /first/);
	assert.doesNotMatch(root.text, /second/);
	assert.match(root.text, /since this preview · 1 ticket/);
	assert.equal(outdated(app), true);
	assert.equal(action(app, 'apply').disabled, true);
	assert.equal(action(app, 'send').disabled, true);
	await put();
	await send();
	assert.deepEqual(app.calls.map(c => c.method), ['goals/diff']);
});

test('the comparison credits only later work and requires returning to the entire result before applying', async () => {
	const app = open();
	await readResult(app);
	next(app);
	await control(result(app), 'compare').onclick();
	assert.deepEqual(app.calls[1].params, { since: 'a' });
	assert.match(content(result(app)), /Second ticket/);
	assert.doesNotMatch(content(result(app)), /First ticket|base/);
	assert.equal(chosenRevision(app), undefined);
	assert.equal(action(app, 'send').disabled, true);
	assert.equal(action(app, 'apply').disabled, true);
	control(result(app), 'all').onclick();
	assert.match(content(result(app)), /First ticket/);
	assert.match(content(result(app)), /base/);
	assert.equal(app.calls.length, 2);
	const put = action(app, 'apply').onclick;
	const send = action(app, 'send').onclick;
	app.reply = { files: 1 };
	await Promise.all([put(), put(), send()]);
	assert.deepEqual(app.calls.slice(2), [{ method: 'goals/accept', params: { revision: 'b' }, project: '/shop' }]);
	await send();
	assert.deepEqual(app.calls[3], { method: 'goals/publish',
		params: { revision: 'b', origin: 'sample/shop', origin_version: 'here' }, project: '/shop' });
});

test('two push destinations with the same visible name do not share a click', async () => {
	const app = open();
	app.view = 'timeline';
	const send = action(app, 'send').onclick;
	app.info.origin_version = 'elsewhere';
	await send();
	assert.deepEqual(app.calls, []);
	delete app.info.origin_version;
	assert.equal(action(app, 'send').disabled, true);
	assert.equal(action(app, 'apply').disabled, false);
});

test('a failed read cannot pose as no changes, and an empty comparison does not hide the full result', async () => {
	const app = open();
	app.reply = undefined;
	await readResult(app);
	assert.match(content(result(app)), /Could not load/);
	assert.doesNotMatch(content(result(app)), /Nothing changed/);
	assert.equal(chosenRevision(app), undefined);
	app.reply = a;
	await readResult(app);
	next(app);
	app.reply = {};
	await readResult(app, true);
	assert.match(content(result(app)), /first/);
	assert.equal(chosenRevision(app), undefined);
	app.reply = { ...b, recent: { ...b.recent, diff: '' } };
	await readResult(app, true);
	assert.match(content(result(app)), /left the files unchanged/);
	control(result(app), 'all').onclick();
	assert.match(content(result(app)), /second/);
});

test('guest views refresh the combined result only and have no result actions', async () => {
	const app = open();
	app.guest = true;
	await readResult(app);
	next(app);
	assert.equal(control(result(app), 'compare'), undefined);
	await readResult(app, true);
	assert.deepEqual(app.calls[1].params, {});
	assert.equal(control(result(app), 'recent'), undefined);
	assert.equal(chosenRevision(app), undefined);
});

test('slow reads, location changes and an older preview cannot redirect a decision', async () => {
	const app = open();
	app.view = 'timeline';
	const put = action(app, 'apply').onclick;
	const send = action(app, 'send').onclick;
	app.project = '/second';
	await put();
	app.project = '/shop';
	app.info.origin = 'different/shop';
	await send();
	app.view = 'result';
	await put();
	app.view = 'timeline';
	app.guest = true;
	await put();
	app.guest = false;
	assert.equal(app.calls.length, 0);
	app.view = 'result';
	let finish;
	app.act = () => new Promise(done => { finish = done; });
	const older = readResult(app);
	assert.equal(chosenRevision(app), undefined);
	app.act = async () => b;
	next(app);
	await readResult(app);
	finish(a);
	await older;
	assert.equal(chosenRevision(app), 'b');
	assert.match(content(result(app)), /second/);
	assert.equal(control(result(app), 'recent'), undefined);
});

test('a delayed source response cannot replace a refreshed file and partial patches have a visible warning', async () => {
	const app = open();
	await readResult(app);
	let finish;
	app.act = () => new Promise(done => { finish = done; });
	const read = nodes(result(app)).find(n => n.tag === 'button' && content(n).includes('Full file'));
	const old = read.props.onclick();
	next(app);
	app.act = async () => ({ ...b, truncated: true });
	await readResult(app);
	finish({ source: 'unexpected source' });
	await old;
	const visible = content(result(app));
	assert.doesNotMatch(visible, /unexpected source/);
	assert.match(visible, /shortened/);
	assert.match(visible, /aixlarity goal diff g/);
});

test('a second file cannot inherit a click or response from the previous file before the next paint', async () => {
	const app = open();
	app.reply = { ...a, diff: a.diff + patch('A', 'B', 'other.txt') };
	await readResult(app);
	const old = result(app);
	const openSource = nodes(old).find(n => n.tag === 'button' && content(n).includes('Full file')).props.onclick;
	const select = nodes(old).find(n => n.tag === 'button' && content(n).includes('other.txt')).props.onclick;
	let finish;
	let requests = 0;
	app.act = () => {
		requests++;
		return new Promise(done => { finish = done; });
	};
	const pending = openSource();
	select();
	const late = openSource();
	assert.equal(requests, 1);
	finish({ source: 'wrong document' });
	await Promise.all([pending, late]);
	assert.equal(app.preview.full.source, undefined);
	assert.doesNotMatch(content(result(app)), /wrong document/);
	assert.equal(nodes(result(app)).find(n => n.props?.['aria-current']).children[0].children[0].text, 'other.txt');
});

test('file evidence only opens on the current full preview for its owner', async () => {
	const app = open();
	await readResult(app);
	const evidence = () => control(result(app), 'evidence');
	const button = evidence();
	assert.ok(button);
	for (const field of ['guest', 'form', 'readingResult', 'resultFailed']) {
		app[field] = true;
		assert.equal(evidence(), undefined, field);
		app[field] = false;
	}
	next(app);
	assert.equal(evidence(), undefined);
	await button.onclick({});
	assert.equal(app.explanation, undefined);
	await control(result(app), 'compare').onclick();
	assert.equal(evidence(), undefined);
	control(result(app), 'all').onclick();
	assert.ok(evidence());
	await button.onclick({});
	assert.equal(app.explanation, undefined);
});
