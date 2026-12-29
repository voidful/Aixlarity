import assert from 'node:assert/strict';
import { test } from 'node:test';
import { render } from '../dom.js';
import { arrange, decision } from '../needs.js';
import { currentRequest, matching, requestButton, requests, searchRequests, snapshot } from '../requests.js';
import { page } from './page.js';

const nodes = node => [node, ...(node.childNodes ?? []).flatMap(nodes)];
const find = (root, label) => nodes(root).find(node => node.tag === 'button' && node.text.startsWith(label));

function desk(size) {
	const items = Array.from({ length: size }, (_, i) => ({
		ticket: 't-' + i, title: i === 0 ? 'First' : 'Second', holds_up: i, since: 100 + i,
		call: 'a-' + i, detail: 'private command text', said: 'private return',
	}));
	const app = {
		rows: items.map((item, i) => ({ id: item.ticket, executor: i === 0 ? 'codex' : 'claude' })),
		indexOf: id => Number(id.slice(2)), project: '/one', id: 'goal',
		goal: { needs: [{ kind: 'approve', title: 'Question', items }] },
		needs: [], sent: new Set(), unfolded: new Set(), instead: '', messages: [],
		schedule() {}, report(text) { this.messages.push(text); }, async tell() { assert.fail('unexpected command'); },
	};
	arrange(app, false);
	return app;
}

test('search uses public labels, ignores tool text, and does not reorder the card', () => {
	const app = desk(3);
	const items = snapshot(app);
	assert.doesNotMatch(JSON.stringify(items), /private/);
	assert.deepEqual(matching(items, 'private', false), []);
	assert.deepEqual(matching(items, '  Ｔ－１  ', false), [items[1]]);
	assert.deepEqual(matching(items, 'sECond', false), [items[2], items[1]]);
	assert.deepEqual(matching(items, 'CODEX', false), [items[0]]);
	assert.deepEqual(matching(items, 'Permission needed', true), items);
	assert.deepEqual(matching(items, '', false), [items[2], items[1], items[0]]);
	assert.deepEqual(items.map(item => item.ticket), ['t-0', 't-1', 't-2']);
	app.guest = true;
	assert.deepEqual(snapshot(app), []);
	assert.equal(requestButton(app), undefined);
	assert.equal(searchRequests(app, [1]), undefined);
	assert.equal(currentRequest(app, items[1]), false);
});

test('a thousand requests render one page and reveal only the chosen row plus earlier selections', () => {
	const app = desk(1000);
	const root = page();
	const draw = () => render(root, decision(app, app.needs[0]));
	const boxes = () => nodes(root).filter(node => node.attributes?.get('type') === 'checkbox');
	const locate = index => searchRequests(app, [index]).props.onclick();
	render(root, requestButton(app));
	find(root, 'Find a request').onclick({ currentTarget: {} });
	render(root, requests(app));
	assert.equal(nodes(root).filter(node => node.tag === 'li').length, 20);
	root.find('li').find('button').onclick();
	assert.equal(app.located.ticket, 't-999');
	assert.equal(app.requests, undefined);
	// The header can also jump directly to a match without opening the list.
	draw();
	assert.equal(boxes().length, 7);
	assert.equal(boxes().filter(box => box.checked).length, 6);
	assert.equal(boxes().at(-1).checked, false);
	find(root, 'Select only').onclick({ currentTarget: { closest() {} } });
	locate(900);
	draw();
	assert.equal(boxes().length, 8);
	assert.deepEqual(boxes().map(box => box.checked), [false, false, false, false, false, false, false, true]);
	assert.match(root.text, /1 of 1,000 selected · t-999/);
});

test('refreshing filtered requests mid-check still offers an update when a failure returns', () => {
	const app = desk(3);
	const root = page();
	const need = app.goal.needs[0];
	need.kind = 'look';
	const failed = { ...need.items[0], call: undefined, failure_seq: 11 };
	need.items[0] = failed;
	arrange(app, false);
	searchRequests(app, [0, 1]).props.onclick({ currentTarget: {} });
	const draw = () => { arrange(app, false); render(root, requests(app)); };
	need.items.shift();
	draw();
	assert.ok(find(root, 'First').attributes.has('disabled'));
	find(root, 'Refresh requests').onclick();
	draw();
	assert.equal(find(root, 'Refresh requests'), undefined);
	assert.equal(find(root, 'First'), undefined);
	need.items.unshift({ ...failed, failure_seq: 12 });
	draw();
	find(root, 'Refresh requests').onclick();
	draw();
	assert.equal(find(root, 'First').attributes.has('disabled'), false);
	assert.equal(nodes(root).filter(node => node.tag === 'li').length, 2);
	assert.doesNotMatch(root.text, /t-2/);
});

test('detached navigation, approvals and replies cannot follow the user to another project', async () => {
	const app = desk(2);
	const root = page();
	const jump = searchRequests(app, [0]).props.onclick;
	let finish;
	const reply = new Promise(resolve => { finish = resolve; });
	const sent = [];
	app.tell = command => { sent.push(command); return reply; };
	render(root, decision(app, app.needs[0]));
	const allow = find(root, 'Allow').onclick;
	app.project = '/two';
	jump();
	allow();
	assert.equal(app.located, undefined);
	assert.deepEqual(sent, []);
	app.project = '/one';
	allow();
	assert.equal(sent.length, 2);
	app.sent = new Set(['a-0']);
	finish(false);
	await reply;
	assert.deepEqual([...app.sent], ['a-0']);
	app.sent.clear();
	app.goal.needs[0].items[0] = { ...app.goal.needs[0].items[0], call: 'changed' };
	arrange(app, false);
	allow();
	jump();
	assert.equal(app.messages.length, 2);
	assert.equal(sent.length, 2);
	assert.equal(app.located, undefined);
});
