import assert from 'node:assert/strict';
import { test } from 'node:test';
import { buildReport, explainButton, explanation, matching, openExplanation } from '../explain.js';

const item = (id, fields = {}) => ({
	id, title: 'Compute ' + id, assigned: { executor: 'claude', model: 'writer' }, stage: 'waiting',
	depends_on: [], relies_on: [], began_without: [], files: [], manual: 0,
	history: { started: 0, interrupted: 0, withheld: 0, failures: 0, reassigned: 0 },
	...fields,
});
const data = () => ({
	goal: 'goal', sequence: 16, title: 'Report', result_revision: 'a'.repeat(40), state: 'needs_you',
	totals: { tickets: 4, integrated: 2, executed: 3, cached: 1, missing: 1, approved: 0, confirmed: 0 },
	tickets: [
		item('a', { order: 2, stage: 'integrated', proven: true, files: ['lib/api.ts'], depends_on: ['b'], manual: 1 }),
		item('b', { order: 1, stage: 'integrated', proven: false, files: ['lib/api.ts'] }),
		item('c', { relies_on: ['a'], reviewer: { executor: 'codex', model: 'reader' }, stage: 'parked',
			history: { failures: 1, withheld: 1 }, cause: 'context_blocked',
			debug: 'search must never include a hidden diagnostic' }),
		item('d', { depends_on: ['b'], stage: 'working' }),
	],
});
const app = () => ({ project: '/p', id: 'goal', goal: { sequence: 16 }, rows: [], schedule() {} });
const text = node => node?.text ?? node?.children?.map(text).join('') ?? '';

test('follow a promise separately from a prerequisite and keep missing checks distinct', () => {
	const report = buildReport(data());
	assert.deepEqual(report.next.get('b'), ['a', 'd']);
	assert.deepEqual(report.next.get('a'), ['c']);
	assert.deepEqual(matching(report, 'ＣＯＤＥＸ', 'all'), ['c']);
	assert.deepEqual(matching(report, 'reader', 'all'), ['c']);
	assert.deepEqual(matching(report, 'LIB/API.TS', 'all').sort(), ['a', 'b']);
	assert.deepEqual(matching(report, 'diagnostic', 'all'), []);
	assert.deepEqual(matching(report, '', 'missing'), ['b']);
	assert.deepEqual(matching(report, '', 'manual'), ['a']);
	assert.deepEqual(matching(report, '', 'withheld'), ['c']);
	assert.deepEqual(matching(report, '', 'unfinished').sort(), ['c', 'd']);
});

test('decision review shows the proposal apart from the work already checked', async () => {
	const fixture = data();
	const adopted = { choice: 'Retain current accounts', reversibility: 'reversible' };
	const proposal = { ...adopted, choice: 'Migrate to a new account format', reversibility: 'hard_to_reverse' };
	fixture.tickets[0].decision = adopted;
	fixture.plan_decisions = [{ ticket: 'future', title: 'Account migration', decision: proposal }];
	const state = app();
	const methods = [];
	const request = method => {
		methods.push(method);
		return fixture;
	};
	await openExplanation(state, undefined, request, undefined, { filter: 'decisions', plan: true });
	assert.match(text(explanation(state)), /Migrate to a new account format/);
	assert.doesNotMatch(text(explanation(state)), /Retain current accounts/);
	await openExplanation(state, undefined, request, undefined, { filter: 'decisions', detail: true });
	assert.equal(state.explanation.selected, 'a');
	assert.match(text(explanation(state)), /Retain current accounts/);
	assert.doesNotMatch(text(explanation(state)), /Migrate to a new account format/);
	assert.deepEqual(methods, ['goals/explain', 'goals/explain']);
});

test('a reopened goal or another project ignores a slow response and cannot acknowledge a recap', async () => {
	const page = app(), calls = [];
	let reply;
	const fake = (method, params, project) => {
		calls.push([method, params, project]);
		return new Promise(resolve => { reply = resolve; });
	};
	const initial = openExplanation(page, 'a', fake);
	await openExplanation(page, 'b', async () => data());
	const second = page.explanation;
	reply({ ...data(), sequence: 3 });
	await initial;
	assert.equal(page.explanation, second);
	assert.equal(second.selected, 'b');
	assert.deepEqual(calls, [['goals/explain', { goal: 'goal' }, '/p']]);
	assert.equal(page.seenThrough, undefined);
	const pending = openExplanation(page, 'c', fake);
	page.project = '/another';
	reply(data());
	await pending;
	assert.equal(page.explanation.report, undefined);
	page.guest = true;
	assert.equal(explainButton(page), undefined);
	assert.equal(explanation(page), undefined);
	await openExplanation(page, undefined, fake);
	assert.equal(calls.length, 2);
});

test('no false approval, no invented checks and no paths to privileged actions', async () => {
	const page = app();
	await openExplanation(page, 'b', async () => data());
	const visible = text(explanation(page));
	assert.match(visible, /Missing evidence/);
	assert.doesNotMatch(visible, /Peer approved|Mark as read|Accept result|Run now|hidden diagnostic/);
	page.goal.sequence++;
	assert.match(text(explanation(page)), /Show newer activity/);
	await openExplanation(page, 'c', async () => data());
	assert.match(text(explanation(page)), /handoff blocked/i);
});

test('index a deep chain once, without recursion or adding a duplicate on reread', () => {
	const list = Array.from({ length: 5000 }, (_, i) => item('part-' + i, { depends_on: i ? ['part-' + (i-1)] : [] }));
	const map = buildReport({ ...data(), tickets: list });
	assert.equal(map.next.size, 4999);
	assert.deepEqual(matching(map, 'part-4999', 'all'), ['part-4999']);
});

test('a file link shows only the tickets that actually touched this exact path', () => {
	const report = buildReport({ ...data(), tickets: [
		item('title', { title: 'Design lib/api.ts' }),
		item('copy', { files: ['src/lib/api.ts', 'lib/api.tsx', 'lib/API.ts'] }),
		item('late', { order: 2, proven: true, files: ['lib/api.ts'] }),
		item('early', { order: 1, proven: true, files: ['lib/api.ts'] }),
	] });
	assert.equal(matching(report, 'lib/api.ts', 'all').length, 4);
	assert.deepEqual(matching(report, 'lib/api.ts', 'all', true), ['early', 'late']);
	assert.deepEqual(matching(report, 'lib/api.ts', 'unfinished', true), []);
});

test('a resolved setback links to the earlier checkpoint without requesting another decision', async () => {
	const page = app(), snap = data();
	snap.tickets[0].last_failure = { checkpoint: 'review', cause: 'review_rejected', seq: 3 };
	snap.tickets[0].history.failures = 1;
	snap.tickets[1].last_failure = { checkpoint: 'integration', cause: 'conflict', seq: 7 };
	await openExplanation(page, 'a', async () => snap);
	assert.deepEqual(matching(page.explanation.report, '', 'recovered'), ['a']);
	const visible = text(explanation(page));
	assert.match(visible, /Peer review #3/);
	assert.match(visible, /reviewer requested changes/);
	assert.match(visible, /Integrated in position 2/);
	assert.doesNotMatch(visible, /approved by|conflict with newer work|Review the request/);
});

test('distinguish requested models from the tool metadata for each role', async () => {
	const page = app(), snap = data();
	Object.assign(snap.tickets[0], {
		author: { by: { executor: 'claude', model: 'writer' }, seq: 1, attempt: 1, turn: 1,
			model_check: { reported: ['writer-beta'] } },
		review: { by: { executor: 'codex', model: 'reader' }, started: 4, decided: 5,
			verdict: 'approved', model_check: { reported: [] } },
	});
	await openExplanation(page, 'a', async () => snap);
	const rendered = text(explanation(page));
	assert.match(rendered, /Requested model · writer · Reported model · writer-beta/);
	assert.match(rendered, /Requested model · reader · Reported model · Not reported/);
	assert.deepEqual(matching(page.explanation.report, 'writer-beta', 'all'), ['a']);
});

test('file evidence follows integration order and distinguishes subsequent edits and weak checks', async () => {
	const page = app(), snap = data();
	const file = 'lib/api.ts';
	Object.assign(snap.tickets[1], {
		check_gap: 'constant', changed_again: [{ file, ticket: 'a', order: 2 }],
	});
	snap.tickets[2].files = [file]; // a proposal, not a contributor
	const pin = { query: file, exactFile: 'integrated', preview: { revision: snap.result_revision }, detail: true };
	page.preview = pin.preview;
	page.goal.result_revision = pin.preview.revision;
	await openExplanation(page, undefined, async () => snap, null, pin);
	assert.equal(page.explanation.detail, true);
	assert.equal(page.explanation.selected, 'b');
	const { report } = page.explanation;
	assert.deepEqual(matching(report, file, 'all', 'integrated'), ['b', 'a']);
	assert.deepEqual(matching(report, '', 'changed'), ['b']);
	const panel = explanation(page);
	const words = text(panel);
	assert.match(words, /A check always succeeds/);
	assert.match(words, /lib\/api\.ts → a · #2/);
	const find = node => node.props?.['data-later'] === 'a' ? node : node.children?.map(find).find(Boolean);
	find(panel).props.onclick();
	assert.equal(page.explanation.selected, 'a');
	assert.deepEqual(page.explanation.back, ['b']);
	assert.doesNotMatch(text(explanation(page)), /A check always succeeds/);
});

test('file evidence is bound to the visible result, even across refreshes and short paths', async () => {
	const page = app(), snap = data();
	const preview = page.preview = { revision: snap.result_revision };
	page.goal.result_revision = preview.revision;
	const pin = { preview, query: 'api.ts', exactFile: 'integrated', detail: true };
	await openExplanation(page, undefined, async () => snap, null, pin);
	assert.equal(page.explanation.selected, undefined);
	assert.match(text(explanation(page)), /No integrated ticket/);
	for (const update of [
		() => ({ ...snap, result_revision: 'b' }),
		() => { page.preview = { ...preview }; return snap; },
		() => { preview.comparing = true; return snap; },
		() => { page.goal.result_revision = 'c'; return snap; },
	]) {
		page.preview = preview;
		preview.comparing = false;
		await openExplanation(page, undefined, async () => update(), null, pin);
		assert.equal(page.explanation.report, undefined);
		assert.match(text(explanation(page)), /Refresh the result/);
		assert.doesNotMatch(text(explanation(page)), /Try again|Compute/);
	}
});
