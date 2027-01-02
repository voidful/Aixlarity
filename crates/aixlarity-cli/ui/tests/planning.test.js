import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { syncReviewRules } from '../../../../experiments/desktop/review_rules.mjs';
import { refresh } from '../offer.js';
import { amounts, asksForPlan, choosePlanner, needsRefresh, newWish, preferred, suggestPlanner, usageReading, usageWindow, workload } from '../planning.js';
import { start } from '../start.js';

test('the offline site, desktop and phone use the Rust review phrases', () => syncReviewRules());

const find = (node, match) => match(node) ? node : node.children?.map(child => find(child, match)).find(Boolean);
const offer = (id, percent_left, compatible = true) => ({
	id, compatible, most_workers: 8, models: [], local: id === 'ollama',
	window: percent_left == null ? undefined : { percent_left, until: 2_000_000 },
});
function workspace() {
	const sent = [];
	const app = {
		project: '/test', workspace: { workspace: '/test', trusted: true, goals: [] },
		executors: [offer('claude', 30), offer('codex', 90), offer('gemini', 100, false)],
		machine: { checked_at: 1000, processors: 8, free_bytes: 20 * 2 ** 30, sandbox: true },
		wish: { ...newWish(), text: 'Fix all tests' }, pictures: {}, checkedAt: performance.now(),
		schedule() {}, act(method, params) { sent.push({ method, params }); },
	};
	const frame = () => find(start(app), node => node.props?.class === 'wish');
	const run = (current = frame()) => current.props.onsubmit({ preventDefault() {} });
	const disabled = () => find(frame(), node => node.props?.type === 'submit').props.disabled;
	return { app, sent, frame, run, disabled };
}

test('a missing login offers recovery before any optional spending controls', () => {
	const { app, frame, disabled } = workspace();
	const jump = () => find(frame(), node => node.props?.['data-type-limit']);
	assert.ok(jump());
	app.wish.text = '  ';
	assert.equal(jump(), undefined);
	app.wish.text = 'Check the latest changes';
	for (const tool of app.executors) tool.problem = 'Sign in first';
	assert.ok(disabled());
	assert.equal(jump(), undefined);
	assert.equal(find(frame(), node => node.props?.class === 'skip-setting').children[0].text, 'Check again');
});

test('browser and phone estimate the same amount of parallel work', () => {
	const table = new URL('../../../aixlarity-core/src/goals/readiness/workload.tsv', import.meta.url);
	for (const row of readFileSync(table, 'utf8').trim().split(/\r?\n/)) {
		const [parts, text] = row.split('\t');
		assert.equal(workload(text.replaceAll('\\n', '\n')), Number(parts), text);
	}
});

test('the request can ask to wait for review in both languages', () => {
	const table = new URL('../../../aixlarity-core/src/goals/readiness/review.tsv', import.meta.url);
	for (const row of readFileSync(table, 'utf8').trim().split(/\r?\n/)) {
		const [intent, prompt] = row.split('\t');
		assert.equal(asksForPlan(prompt), intent === 'plan', prompt);
	}
});

test('the optional pair shortcut grants access only to the two tools named in the button', async () => {
	const { app, frame, run, sent } = workspace();
	const pair = () => find(frame(), node => node.props?.['data-pair']);
	assert.equal(pair().props['data-pair'], 'claude');
	assert.equal(app.wish.reviewer, '');
	const stale = pair();
	app.executors[0].window.percent_left = 0;
	stale.props.onclick();
	assert.deepEqual(app.wish.team, []);
	assert.ok(!pair());
	app.executors[0].window.percent_left = 30;
	pair().props.onclick();
	assert.equal(sent.length, 0);
	assert.ok(!pair());
	await run();
	assert.equal(sent[0].params.executor, 'codex');
	assert.deepEqual(sent[0].params.team, ['claude']);
	assert.equal(sent[0].params.reviewer.executor, 'claude');
	assert.equal(sent[0].params.supervise, true);
});

test('a paired choice can reverse roles but never starts work or changes limits on its own', async () => {
	const { app, frame, run, sent } = workspace();
	Object.assign(app.wish, { reviewFirst: true, usd: '1.25', parallel: '2' });
	const pick = () => find(frame(), node => node.props?.['data-lead'] === 'claude');
	const previous = pick();
	assert.equal(previous.props['data-pair'], 'codex');
	app.wish = { ...app.wish };
	previous.props.onclick();
	assert.equal(app.wish.reviewer, '');
	pick().props.onclick();
	assert.equal(sent.length, 0);
	await run();
	const { executor, team, reviewer, supervise, budget_usd, workers, run: execute } = sent[0].params;
	assert.deepEqual([executor, team, reviewer.executor, supervise], ['claude', ['codex'], 'codex', true]);
	assert.deepEqual([budget_usd, workers, execute], [1.25, 2, false]);
});

test('no required budget or model choices for a trusted project with a ready client', async () => {
	const { app, sent, run } = workspace();
	await run();
	assert.equal(sent.length, 1);
	const { method, params } = sent[0];
	assert.equal(method, 'goals/plan');
	assert.equal(params.run, true);
	assert.equal(params.funding, 'client');
	assert.equal(params.executor, 'codex');
	assert.equal(params.workers, 6);
	assert.equal(params.budget_usd, 8);
	assert.deepEqual(params.quotas, { codex: { usd: 8, workers: 6 } });
	assert.deepEqual(params.team, []);
	assert.equal(params.model, null);
	assert.equal(app.wish.usd, '');
	await run();
	assert.equal(sent[1].params.submission, params.submission);
	app.wish.text = '先規劃，確認後才動手';
	await run();
	assert.equal(sent[2].params.run, false);
	assert.notEqual(sent[2].params.submission, params.submission);
});

test('client-only submissions match phone preflight across prompts, quotas and hardware', async () => {
	const cases = new URL('../../../aixlarity-core/tests/data/client-selection.json', import.meta.url);
	for (const row of JSON.parse(readFileSync(cases, 'utf8'))) {
		const { app, sent, run, disabled } = workspace();
		const { text, cpu, diskMiB, lead, workers, usd } = row;
		app.wish.text = text;
		app.machine.processors = cpu;
		app.machine.free_bytes = diskMiB == null ? null : diskMiB * 2 ** 20;
		app.machine.low_disk = diskMiB != null && diskMiB < 1024;
		app.executors = [
			{ ...offer('claude', row.claude), most_workers: 4 },
			offer('codex', row.codex),
			{ ...offer('openai', 100, false), most_workers: 12 },
		];
		if (row.local) app.executors.push({ ...offer('ollama'), most_workers: 4 });
		const reason = JSON.stringify(row);
		assert.equal(disabled(), !lead, reason);
		await run();
		assert.equal(sent.length, lead ? 1 : 0, reason);
		if (!lead) continue;
		const { params } = sent[0];
		assert.deepEqual([params.funding, params.executor, params.team], ['client', lead, []], reason);
		assert.deepEqual([params.workers, params.budget_usd, params.run], [workers, usd, !row.review], reason);
		assert.deepEqual(params.quotas, { [lead]: { workers, usd } }, reason);
	}
});

test('the auto planner respects attachment support, source, resource and quota limits', () => {
	const { app, disabled } = workspace();
	assert.equal(app.wish.executor, 'claude');
	amounts(app);
	assert.equal(app.wish.executor, 'claude', 'a validation cannot change the audience');
	suggestPlanner(app);
	assert.equal(app.wish.executor, 'codex');
	app.machine.free_bytes = 1.5 * 2 ** 30;
	assert.equal(amounts(app).parallel, 1);
	app.machine.free_bytes = 20 * 2 ** 30;
	app.machine.processors = 4;
	assert.equal(amounts(app).parallel, 3);
	app.executors.push({ ...offer('ollama'), text_only: true });
	assert.equal(preferred(app).id, 'ollama');
	app.pictures.wish = [{ name: 'test.png' }];
	assert.equal(preferred(app).id, 'codex');
	app.executors[1].window.percent_left = 0;
	assert.equal(preferred(app).id, 'claude');
	app.executors[0].window.percent_left = 0;
	assert.equal(preferred(app), undefined);
	app.pictures.wish = [];
	app.machine.low_disk = true;
	assert.equal(disabled(), true);
	app.machine.low_disk = false;
	app.machine.sandbox = false;
	assert.equal(disabled(), true);
	app.machine.sandbox = true;
	app.workspace.trusted = false;
	assert.equal(disabled(), true);
});

test('current readings win and expired, future or differently billed history is discarded', () => {
	const { app } = workspace();
	const client = { at: 100, percent_left: 80, until: 5_000_000 };
	const api = { ...client, percent_left: 15 };
	app.workspace.recent = { client: { claude: client }, api: { claude: api } };
	assert.equal(usageWindow(app, offer('claude', 10), 1000).percent_left, 10);
	assert.equal(usageWindow(app, offer('claude'), 1000), client);
	app.wish.funding = 'api';
	assert.equal(usageWindow(app, offer('claude'), 1000), api);
	for (const at of [99, 900101, 5_000_000]) assert.equal(usageWindow(app, offer('claude'), at), undefined);
});

test('unknown, expired and small positive readings have different meanings', () => {
	const { app, frame } = workspace();
	const tiny = offer('claude', .3);
	assert.deepEqual(usageReading(app, offer('claude'), 1), {});
	assert.deepEqual(usageReading(app, offer('claude', -1), 4_000_000), {});
	assert.deepEqual(usageReading(app, tiny, 2_000_000), { expired: true });
	assert.equal(usageWindow(app, tiny, 1_999_999), tiny.window);
	app.workspace.recent = { client: { claude: { at: 1000, percent_left: 33, until: 4_000_000 } } };
	assert.deepEqual(usageReading(app, offer('claude'), 999), {});
	assert.deepEqual(usageReading(app, offer('claude'), 902_000), { expired: true });
	app.executors[0] = tiny;
	assert.ok(find(frame(), n => n.text === '<1% left'));
	app.machine.checked_at = 1_999_900;
	app.checkedAt = performance.now() - 500;
	assert.equal(needsRefresh(app), true);
	assert.ok(find(frame(), n => n.text === 'Reading expired'));
	app.machine.checked_at = 2_000_000;
	assert.equal(needsRefresh(app), false);
});

test('an early shortcut gives feedback without queuing work for an unseen planner', async () => {
	for (const funding of ['client', 'api']) {
		const { app, frame, sent, run } = workspace();
		app.wish.funding = funding;
		const restored = app.executors;
		app.checking = {};
		app.executors = undefined;
		await run();
		assert.match(app.routeWarning, /Not sent/);
		app.executors = restored;
		app.checking = undefined;
		assert.ok(find(frame(), n => n.text === app.routeWarning));
		assert.deepEqual(sent, []);
		assert.equal(app.wish.text, 'Fix all tests');
		if (funding === 'client') {
			await run();
			assert.equal(sent.length, 1);
			assert.equal(sent[0].params.funding, 'client');
			assert.equal(app.routeWarning, undefined);
		}
	}
});

test('automatic changes require a new click, even after an older quota reading expired', async () => {
	const { app, frame, sent, run } = workspace();
	const old = frame();
	assert.equal(app.wish.executor, 'codex');
	app.checkedAt -= 600_000;
	for (const agent of app.executors) agent.window.until = 10;
	let rechecks = 0;
	app.act = (method, params) => {
		if (method === 'goals/executors') {
			rechecks++;
			return { funding: 'client', executors: [offer('claude', 70), offer('codex', 0)] };
		}
		sent.push(params);
	};
	await run(old);
	assert.equal(rechecks, 1);
	assert.equal(sent.length, 0);
	assert.equal(app.wish.executor, 'claude');
	assert.ok(app.routeWarning);
	await run();
	assert.equal(sent.length, 1);
	assert.equal(sent[0].executor, 'claude');
});

test('an API credential replaced in another tab requires a fresh review, even on the same provider', async () => {
	const { app, frame, run, sent } = workspace();
	app.wish.funding = 'api';
	app.keyRevision = 2;
	app.executors = [{ ...offer('claude'), key_from: 'Anthropic', has_key: true }];
	const old = frame();
	app.checkedAt -= 600_000;
	app.act = (method, params) => {
		if (method === 'goals/executors') return { funding: 'api', key_revision: 3, executors: app.executors };
		sent.push(params);
	};
	await run(old);
	assert.equal(sent.length, 0);
	assert.ok(app.routeWarning);
	await run();
	assert.equal(sent.length, 1);
	assert.equal(sent[0].key_revision, 3);
	assert.equal(sent[0].funding, 'api');
	// A missing HTTP reply followed by a refresh still refers to
	// the same request. A credential revision is a guard, not an intent.
	app.keyRevision = 4;
	await run();
	assert.equal(sent[1].submission, sent[0].submission);
	assert.equal(sent[1].key_revision, 4);
});

test('API billing names all participants once and omits inactive keys', () => {
	const { app, frame } = workspace();
	Object.assign(app.wish, { funding: 'api', automatic: false, executor: 'claude', team: ['codex'], reviewer: 'codex' });
	Object.assign(app.executors[0], { key_from: 'Anthropic', has_key: true });
	const notice = find(frame(), n => n.props?.id === 'billing-sources');
	const words = node => node.text ?? node.children?.map(words).join('') ?? '';
	const message = words(notice);
	assert.match(message, /Anthropic · Entered for this session/);
	assert.match(message, /Configured in Codex/);
	assert.equal(message.match(/Codex/g).length, 1);
	assert.doesNotMatch(message, /Gemini/);
	assert.match(message, /billing account/);
	app.wish.funding = 'client';
	assert.equal(find(frame(), n => n.props?.id === 'billing-sources'), undefined);
});

test('a late probe must not replace another source, project or a manually selected reviewer', async () => {
	const { app } = workspace();
	let release;
	app.act = () => new Promise(resolve => { release = resolve; });
	const pending = refresh(app);
	app.wish.funding = 'api';
	release({ funding: 'client', executors: [] });
	assert.equal(await pending, false);
	assert.ok(app.executors.length);
	const next = refresh(app);
	app.project = '/elsewhere';
	release({ funding: 'api', executors: [] });
	assert.equal(await next, false);
	assert.ok(app.executors.length);
	Object.assign(app.wish, { funding: 'client', usd: '1.25', parallel: '2', team: ['codex'], reviewer: 'claude' });
	assert.ok(choosePlanner(app, 'codex'));
	assert.equal(choosePlanner(app, 'gemini'), false);
	suggestPlanner(app);
	assert.equal(app.wish.executor, 'codex');
	assert.deepEqual(app.wish.team, ['claude']);
	assert.equal(app.wish.reviewer, 'claude');
	assert.equal(amounts(app).total, 1.25);
	assert.equal(amounts(app).parallel, 2);
});

test('editing or navigating during a refresh cannot submit something else', async () => {
	for (const change of [app => { app.wish.text += ' Edited'; }, app => { app.panel = 'history'; },
		app => { app.wish = newWish(); }, app => { app.pictures.wish = []; }]) {
		const { app, sent, run } = workspace();
		app.checkedAt -= 90_000;
		app.act = (method, args) => {
			if (method === 'goals/executors') {
				change(app);
				return { executors: app.executors };
			}
			sent.push(args);
		};
		await run();
		assert.equal(sent.length, 0);
	}
});

test('the allocation explanation uses the same limits as dispatch, including unknown quota and overrides', () => {
	const { app, frame } = workspace();
	app.wish.automatic = false;
	app.machine.processors = 4;
	app.executors[0] = offer('claude');
	app.workspace.prices = { claude: { own: true, low_usd: .1, high_usd: 1.3, tickets: 4 } };
	const why = () => find(frame(), node => node.props?.class === 'allocation-reason');
	const words = node => node.text ?? node.children?.map(words).join('') ?? '';
	const { workers, budget, factors } = amounts(app);
	assert.deepEqual([workers, budget], [3, 10]);
	assert.deepEqual([factors.processors, factors.available, factors.unknown, factors.perTicket], [3, 3, true, 1.3]);
	assert.match(words(why()), /Up to 3 agents/);
	assert.match(words(why()), /US\$10\.00/);
	assert.match(words(why()), /no recent reading/);
	Object.assign(app.wish, { parallel: '2', usd: '1.25' });
	assert.match(words(why()), /2 agents/);
	assert.match(words(why()), /US\$1\.25/);
	app.executors[0] = offer('claude', 10);
	app.machine.free_bytes = null;
	const result = amounts(app);
	assert.deepEqual([result.factors.available, result.factors.disk, result.factors.unknown], [1, null, false]);
	assert.doesNotMatch(words(why()), /no recent reading/);
	assert.deepEqual([result.parallel, result.total], [2, 1.25]);
});

test('an older stored reading taking over from a live one also requires rechecking', () => {
	const { app } = workspace();
	app.executors[0].window.until = 1100;
	app.workspace.recent = { client: { claude: { at: 900, percent_left: 80, until: 40_000 } } };
	app.checkedAt = performance.now() - 500;
	assert.equal(usageWindow(app, app.executors[0]).percent_left, 80);
	assert.equal(needsRefresh(app), true);
});

test('a draft key stays separate from the active credential and cannot be submitted as a request', async () => {
	const { app, disabled, frame, run, sent } = workspace();
	app.wish.funding = 'api';
	app.keyRevision = 1;
	app.executors[1].key_from = 'OpenAI';
	app.executors[1].has_key = true;
	app.keyUses = { codex: 'personal' };
	const findEditor = () => find(frame(), n => n.props?.['data-agent'] === 'codex');
	const change = find(frame(), n => n.props?.['data-key-for'] === 'codex');
	assert.match(change.children[0].text, /Marked personal/);
	change.props.onclick();
	assert.ok(disabled());
	const editor = findEditor();
	const input = find(editor, n => n.props?.type === 'password');
	const select = find(editor, n => n.tag === 'select');
	// Two events delivered before the next paint must not lose the label
	// or substitute the previous field value.
	input.props.oninput({ target: { value: 'fixture' } });
	select.props.onchange({ target: { value: 'work' } });
	assert.deepEqual(app.keying, { id: 'codex', value: 'fixture', use: 'work' });
	await run();
	assert.equal(sent.length, 0);
	app.executors[0].window.percent_left = 95;
	suggestPlanner(app);
	assert.equal(app.wish.executor, 'codex');
	app.act = method => method === 'goals/executors' && { key_revision: 1, funding: 'api',
		executors: app.executors, key_uses: app.keyUses };
	await refresh(app);
	assert.ok(disabled());
	assert.equal(app.keying.value, 'fixture');
	find(findEditor(), n => n.props?.type === 'password').props.onkeydown({ key: 'Escape', preventDefault() {} });
	assert.equal(app.keying, undefined);
	assert.equal(app.keyUses.codex, 'personal');
	assert.equal(disabled(), false);
});

test('removing a teammate with an unsaved key leaves a visible cancellation path', async () => {
	const { app, frame, run, sent, disabled } = workspace();
	Object.assign(app.wish, { funding: 'api', automatic: false, team: ['codex'] });
	app.keying = { id: 'codex', value: 'fixture', use: 'work' };
	app.wish.team = [];
	assert.equal(disabled(), true);
	await run();
	assert.equal(sent.length, 0);
	const cancel = find(frame(), n => n.children?.[0]?.text === 'Cancel');
	cancel.props.onclick();
	assert.equal(app.keying, undefined);
	assert.equal(disabled(), false);
});
