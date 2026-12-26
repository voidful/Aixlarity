import assert from 'node:assert/strict';
import { test } from 'node:test';
import { start } from '../start.js';
import { doing } from '../words.js';
import { key } from '../offer.js';

const find = (node, match) => match(node) ? node : node.children?.map(child => find(child, match)).find(Boolean);
const field = (node, label) => find(node, item => item.tag === 'label' && item.children[0].children?.[0].text === label)?.children[1];
const change = value => ({ target: { value } });

function setup() {
	const calls = [];
	const app = {
		workspace: { workspace: '/test', trusted: true, goals: [] },
		executors: [{ id: 'claude', models: ['one', 'two'] }, { id: 'codex', models: ['three'] }, { id: 'fake', models: [] }],
		wish: { text: 'fix it', executor: 'claude', model: '', planning_model: '', reviewer: '', reviewer_model: '', usd: '3', folders: [] },
		pictures: {}, schedule() {}, act(method, args) { calls.push({ method, args }); },
	};
	const form = () => find(start(app), node => node.props?.class === 'wish');
	const pick = (label, value) => field(form(), label).props.onchange(change(value));
	const submit = () => form().props.onsubmit({ preventDefault() {} });
	const disabled = () => find(form(), node => node.props?.type === 'submit').props.disabled;
	return { app, calls, form, pick, submit, disabled };
}

test('review is opt-in and the choice reaches the plan with the right model', async () => {
	const { calls, form, pick, submit } = setup();
	await submit();
	assert.equal(calls[0].args.reviewer, null);
	assert.deepEqual(field(form(), 'Peer review').children.map(node => node.props.value), ['', 'claude', 'codex']);
	pick('Peer review', 'codex');
	pick('Review model', 'three');
	await submit();
	assert.equal(calls[1].method, 'goals/plan');
	assert.deepEqual(calls[1].args.reviewer, { executor: 'codex', model: 'three' });
	pick('Who does it', 'fake');
	assert.equal(field(form(), 'Peer review'), undefined);
	await submit();
	assert.equal(calls[2].args.reviewer, null);
});

test('changing the author keeps supervision and revalidates the pair', () => {
	const { app, pick, disabled } = setup();
	pick('Peer review', 'codex');
	pick('Review model', 'three');
	pick('Who does it', 'codex');
	assert.equal(app.wish.reviewer, 'codex');
	assert.equal(app.wish.reviewer_model, 'three');
	assert.equal(disabled(), true);
	pick('Who does it', 'claude');
	assert.equal(disabled(), false);
});

test('one executor needs two explicit models and an unavailable peer blocks planning', async () => {
	const { app, pick, disabled, calls, submit } = setup();
	pick('Peer review', 'claude');
	assert.equal(disabled(), true);
	pick('Model', 'one');
	pick('Review model', 'one');
	assert.equal(disabled(), true);
	pick('Review model', 'two');
	assert.equal(disabled(), false);
	app.executors[1].problem = { says: 'not installed' };
	pick('Peer review', 'codex');
	assert.equal(disabled(), true);
	assert.equal(app.wish.reviewer_model, '');
	app.executors.splice(1, 1);
	assert.equal(disabled(), true);
	await submit();
	assert.equal(calls.length, 0);
});

test('the two key fields do not share their input', () => {
	const app = { schedule() {} };
	const input = id => find(key(app, { id, key_from: id, problem: {} }), node => node.tag === 'input');
	input('claude').props.oninput(change('only-for-claude'));
	assert.equal(input('gemini').props.value, '');
	assert.equal(input('claude').props.value, 'only-for-claude');
});

test('the ticket identifies who reviews it while waiting and working', () => {
	const row = { stage: 'waiting', review_by: { executor: 'codex', model: 'three' } };
	assert.equal(doing({}, row), 'waiting for review by Codex · three');
	row.stage = 'working';
	assert.equal(doing({}, row), 'Codex · three is reviewing');
});
