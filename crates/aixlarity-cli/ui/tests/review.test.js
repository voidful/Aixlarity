import assert from 'node:assert/strict';
import { test } from 'node:test';
import { lineRange, start } from '../start.js';
import { doing } from '../words.js';
import { key } from '../offer.js';

const find = (node, match) => match(node) ? node : node.children?.map(child => find(child, match)).find(Boolean);
const field = (node, label) => find(node, item => item.tag === 'label' && item.children[0].children?.[0]?.text === label)?.children[1];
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

test('selecting a JSON line respects UTF-16, empty lines and the end of the draft', () => {
	const text = '📍第一行\n\n訂單🪴\n';
	assert.deepEqual(lineRange(text, 1), [0, 5]);
	assert.deepEqual(lineRange(text, 2), [6, 6]);
	assert.deepEqual(lineRange(text, 3), [7, 11]);
	assert.deepEqual(lineRange(text, 4), [12, 12]);
	assert.deepEqual(lineRange('', 1), [0, 0]);
	for (const n of [0, -1, 1.2, 5, NaN, Infinity, 1e20]) assert.equal(lineRange(text, n), undefined);
});

test('a delayed import error belongs only to the draft that produced it', async () => {
	for (const changed of ['none', 'text', 'route']) {
		const { app, calls } = setup();
		const draft = { value: '{"title":"🪴",}', isConnected: true };
		const paste = () => find(start(app), node => node.props?.class === 'paste');
		const form = () => find(paste(), node => node.tag === 'form');
		const textarea = () => find(form(), node => node.tag === 'textarea');
		const submit = () => form().props.onsubmit({
			preventDefault() {}, currentTarget: { elements: { namedItem: name => name === 'json' && draft } },
		});
		const waiting = Promise.withResolvers();
		app.act = async (method, args, project, reject) => {
			calls.push({ method, args });
			app.busyWith = method;
			reject(await waiting.promise);
			app.busyWith = undefined;
		};
		const pending = submit();
		app.busyWith = 'goals/list';
		await submit();
		assert.equal(find(form(), node => node.props?.role === 'status').children[0].text,
			'Checking tickets and preparing the plan. Its agents have not started.');
		assert.deepEqual(calls, [{ method: 'goals/create', args: { json: draft.value } }]);
		assert.equal(textarea().props.readonly, true);
		assert.equal(find(form(), node => node.props?.type === 'submit').props.disabled, true);
		if (changed === 'text') draft.value = '{}';
		if (changed === 'route') draft.isConnected = false;
		const problem = 'trailing comma at line 1 column 18';
		waiting.resolve(problem);
		await pending;
		assert.equal(find(form(), node => node.props?.role === 'status'), undefined);
		assert.equal(app.importRequest, undefined);
		assert.equal(app.importProblem, changed === 'none' ? problem : undefined);
		assert.equal(textarea().props['aria-invalid'], changed === 'none' ? 'true' : undefined);
		if (changed === 'none') {
			assert.equal(textarea().props['aria-describedby'], 'import-problem');
			textarea().props.oninput();
			assert.equal(textarea().props['aria-describedby'], undefined);
			assert.equal(app.importProblem, undefined);
		}
	}
});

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

test('a parallel team keeps its members when switching the planner and clears after success', async () => {
	const { app, form, pick, submit, calls } = setup();
	app.executors.push({ id: 'antigravity', models: [] });
	find(form(), node => node.props?.class === 'team-summary').children[0].props.onclick();
	pick('Who does it', 'codex');
	assert.deepEqual(app.wish.team, ['claude', 'antigravity']);
	pick('Peer review', 'antigravity');
	app.act = async (method, args) => {
		calls.push(args);
		return { goal: { id: 'plan' } };
	};
	app.open = id => assert.equal(id, 'plan');
	await submit();
	assert.deepEqual(calls[0].team, ['claude', 'antigravity']);
	assert.equal(calls[0].reviewer.executor, 'antigravity');
	assert.deepEqual(app.wish.team, []);
});

test('a missing or unavailable partner blocks a paid request even on a direct submit', async () => {
	const { app, form, pick, submit, disabled, calls } = setup();
	find(form(), node => node.props?.class === 'team-summary').children[0].props.onclick();
	assert.equal(disabled(), true);
	await submit();
	app.executors.push({ id: 'antigravity', models: [], problem: { says: 'Sign in' } });
	assert.equal(disabled(), true);
	await submit();
	assert.equal(calls.length, 0);
	pick('Who does it', 'fake');
	assert.deepEqual(app.wish.team, []);
	assert.equal(disabled(), false);
});

test('keyboard submit between frames uses the latest team and cannot start a second plan', async () => {
	const { app, form, calls, pick } = setup();
	const previous = form().props.onsubmit;
	app.wish.team = ['codex'];
	pick('Peer review', 'codex');
	// The DOM handler from the previous frame is still installed.
	const event = { preventDefault() {} };
	await Promise.all([previous(event), previous(event)]);
	assert.equal(calls.length, 1);
	assert.deepEqual(calls[0].args.team, ['codex']);
	assert.equal(calls[0].args.reviewer.executor, 'codex');
	assert.equal(app.wish.submitting, false);
	app.executors[1].problem = { says: 'no longer signed in' };
	await previous(event);
	assert.equal(calls.length, 1);
});

test('a missing planner stays visible and must be replaced explicitly', async () => {
	const { app, disabled, submit, pick, calls } = setup();
	app.executors.shift();
	assert.equal(disabled(), true);
	await submit();
	assert.equal(calls.length, 0);
	pick('Who does it', 'codex');
	assert.equal(disabled(), false);
});

test('a template can extend a draft without replacing the user’s directions', () => {
	const { app, form, calls } = setup();
	const templates = () => find(form(), item => item.props?.class === 'examples');
	const insert = () => find(templates(), item => item.tag === 'button').props.onclick();
	app.wish.text = '';
	insert();
	assert.match(app.wish.text, /^Write tests/);
	app.wish.text = 'Keep the public API unchanged.';
	insert();
	assert.match(app.wish.text, /^Keep the public API unchanged\.\nWrite tests/);
	assert.equal(calls.length, 0);
});

test('goal mode follows the selected programs and keeps a review-only limit separate', async () => {
	const { form, calls, submit, pick, app } = setup();
	const input = name => find(form(), node => node.props?.name === name).props;
	input('goal-mode').onchange({ target: { checked: true } });
	pick('Peer review', 'codex');
	input('parallel').oninput(change('15'));
	input('usd-claude').oninput(change('2.5'));
	input('agents-codex').oninput(change('1'));
	await submit();
	assert.deepEqual(calls[0].args.quotas, {
		claude: { usd: 2.5, workers: 15 }, codex: { usd: 3, workers: 1 },
	});
	assert.equal(calls[0].args.workers, 15);
	assert.deepEqual(calls[0].args.team, []);
	pick('Peer review', '');
	await submit();
	assert.deepEqual(Object.keys(calls[1].args.quotas), ['claude']);
	app.wish.goalMode = false;
	await submit();
	assert.equal(calls[2].args.quotas, undefined);
	assert.equal(calls[2].args.workers, undefined);
});

test('mutual supervision requires a distinct service and resets with the reviewer', async () => {
	const { app, calls, form, pick, submit, disabled } = setup();
	app.executors.push({ id: 'gemini', models: [] }, { id: 'antigravity', models: [] });
	pick('Who does it', 'gemini');
	pick('Peer review', 'antigravity');
	const box = () => find(form(), node => node.props?.name === 'supervise');
	assert.equal(box().props.checked, false);
	box().props.onchange({ target: { checked: true } });
	assert.equal(disabled(), true);
	await submit();
	assert.equal(calls.length, 0);
	pick('Peer review', 'codex');
	assert.equal(disabled(), false);
	await submit();
	assert.equal(calls[0].args.supervise, true);
	pick('Peer review', '');
	assert.equal(box(), undefined);
	await submit();
	assert.equal(calls[1].args.supervise, false);
});

test('a bounded report names the omitted categories and keeps critical findings first', async () => {
	const { findings } = await import('../integrity.js');
	const audit = { findings: [
		{ signal: 'duplicate_rule', severity: 'medium', path: 'AGENTS.md', line: 1, count: 2 },
		{ signal: 'deleted_records', severity: 'critical', path: 'records.csv', before: true, line: 5, count: 3 },
	] };
	const list = findings({ ...audit, omitted_signals: ['duplicate_rule'] });
	assert.match(list.children[0].children[0].children[0].text, /Report limit/);
	assert.equal(list.children[0].children[1].children[0].text, 'Repeated rule across files');
	assert.ok(find(list.children[1], node => node.text === 'records.csv'));
	assert.equal(findings(audit).children.length, 2);
});

test('only an owner viewing the current patch can confirm a flagged change', async () => {
	const { integrity } = await import('../integrity.js');
	const calls = [];
	const app = { goal: { needs: [{ items: [{ ticket: 'a', review: 27 }] }] }, tell(command) { calls.push(command); } };
	const ticket = { id: 'a', evidence: { audit: { findings: [
		{ signal: 'removed_test', severity: 'high', path: '<b>test.js</b>', before: true, line: 7, count: 2 },
	] } }, pending_review: { commit: 'same', review: 27, reason: 'ok' } };
	const form = (binding = [27, 'same']) => find(integrity(app, ticket, binding), node => node.tag === 'form');
	for (const old of [null, [26, 'same'], [27, 'wrong']]) assert.equal(form(old), undefined);
	app.guest = true;
	assert.equal(form(), undefined);
	app.guest = false;
	ticket.held = true;
	assert.equal(form(), undefined);
	ticket.held = false;
	const confirm = form().props.onsubmit;
	const event = checked => ({ preventDefault() {}, currentTarget: { elements: { inspected: { checked } } } });
	confirm(event(false));
	assert.deepEqual(calls, []);
	confirm(event(true));
	assert.deepEqual(calls, [{ do: 'confirm_review', ticket: 'a', commit: 'same', review: 27 }]);
	app.goal.needs = [];
	confirm(event(true));
	assert.equal(calls.length, 1);
	assert.equal(form(), undefined);
});
