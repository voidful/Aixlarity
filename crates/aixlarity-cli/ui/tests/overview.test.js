import assert from 'node:assert/strict';
import { test } from 'node:test';
import { activity, destination, goalGroup, otherGoals, overview, refreshOverview, switcher, watchOverview } from '../overview.js';

const goal = (id, needs = [], more = {}) => ({
	id, title: id, needs, running: true, state: 'running', updated_at: 4,
	counts: { working: 2, integrated: 3, total: 10 }, ...more,
});
const permission = { kind: 'approve', most_held_up: 3 };
const done = id => goal(id, [{ kind: 'accept' }], { running: false, state: 'finished' });
const project = (path, ...activity) => ({ path, activity });
const page = (...projects) => ({
	overview: { limit: 4 }, hall: { known: { projects } }, schedule() {},
	opened: [], go(...args) { this.opened.push(args); },
});
const nodes = node => [node, ...(node.children || []).flatMap(nodes)];
const text = node => node.text ?? node.children.map(text).join('');
const rows = app => nodes(overview(app)).filter(node => node.props?.class === 'activity-row');
const search = app => nodes(overview(app)).find(node => node.props?.role === 'searchbox');
const type = (app, value) => search(app).props.oninput({ target: { value } });
const tab = (app, key) => nodes(overview(app)).find(node => node.key === key && node.tag === 'button');
const choose = (app, attr, value) => nodes(overview(app)).find(node =>
	node.tag === 'select' && node.props[attr] !== undefined).props.onchange({ target: { value } });

test('pending work stays live and only owner decisions change the attention count', () => {
	const pending = { no_ticket: 0, held: 0, pending: 2, ready: 0 };
	const projects = [project('/team',
		goal('busy', [], { corrections: pending }),
		goal('fix', [], { corrections: { ...pending, no_ticket: 1 } }),
		{ ...done('verify'), corrections: { ...pending, ready: 3, pending: 0 } },
		{ ...done('history'), accepted: true, corrections: { ...pending, ready: 4 } },
		goal('read-error', [], { checks_unavailable: true }), done('ordinary'))];
	const { groups } = activity(projects);
	assert.deepEqual(groups.running.map(row => row.goal.id), ['busy']);
	assert.deepEqual(groups.attention.map(row => row.goal.id), ['fix', 'verify', 'read-error']);
	assert.deepEqual(groups.review.map(row => row.goal.id), ['ordinary']);
	const app = page(...projects);
	tab(app, 'attention').props.onclick();
	choose(app, 'data-reason', 'corrections');
	assert.equal(rows(app).length, 2);
	assert.match(text(rows(app)[0]), /Changes requested.*No follow-up yet · 1.*Pending integration · 2/);
	assert.match(text(rows(app)[1]), /Ready to verify · 3/);
	rows(app)[1].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/team', 'verify', { kind: 'corrections' }]);
	choose(app, 'data-reason', 'checks_unavailable');
	assert.match(text(rows(app)[0]), /Instruction checks unavailable/);
});

test('corrections in the same goal as an approval never preselect an approval', () => {
	const request = { ...permission, tickets: 2, oldest_since: 123456 };
	const app = page(project('/one', goal('g', [request], { corrections: { ready: 2 } })));
	tab(app, 'attention').props.onclick();
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/one', 'g', request]);
	choose(app, 'data-reason', 'corrections');
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/one', 'g', { kind: 'corrections' }]);
	assert.doesNotMatch(text(rows(app)[0]), /Permission|Longest wait|held up/);
});

test('unrelated activity cannot bury an older request, and sorting changes the intended group', () => {
	const now = Date.now();
	const short = { ...permission, tickets: 1, oldest_since: now - 30000 };
	const long = { ...permission, tickets: 1, oldest_since: now - 300000 };
	const held = { kind: 'look', context_blocked: true, tickets: 2, oldest_since: now - 900000, most_held_up: 1 };
	const review = { kind: 'look', review_pending: true, tickets: 1, oldest_since: now - 600000, most_held_up: 0 };
	const app = page(project('/team', goal('busy', [long], { updated_at: now }), goal('quiet', [short]),
		goal('mixed', [held, { ...short, most_held_up: 6 }]), goal('reviewer', [review]),
		goal('cost', [{ kind: 'budget' }])));
	tab(app, 'attention').props.onclick();
	assert.match(text(rows(app)[0]), /Handoff blocked.*Permission needed.*mixed.*6 tickets held up/);
	assert.match(text(rows(app)[1]), /busy.*Longest wait 5 min/);
	assert.match(text(rows(app)[2]), /quiet/);
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/team', 'mixed', { ...short, most_held_up: 6 }]);
	choose(app, 'data-priority', 'oldest');
	assert.match(text(rows(app)[1]), /Review needs your attention.*reviewer/);
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/team', 'mixed', { ...held, oldestFirst: true }]);
	// Simulate a fast Enter before the native select's first redraw.
	const beforeDraw = rows(app);
	choose(app, 'data-reason', 'handoff');
	beforeDraw[1].props.onclick();
	assert.equal(app.opened.length, 0);
	beforeDraw[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/team', 'mixed', { ...held, oldestFirst: true }]);
	assert.equal(rows(app).length, 1);
	assert.match(text(rows(app)[0]), /Handoff blocked.*1 ticket held up.*Longest wait 15 min/);
	assert.doesNotMatch(text(rows(app)[0]), /Permission needed/);
	app.hall.known.projects[0].activity.splice(2, 1);
	assert.equal(rows(app).length, 0);
	assert.match(text(overview(app)), /Select all reasons/);
	choose(app, 'data-reason', '');
	type(app, 'review needs');
	assert.equal(rows(app).length, 1);
	assert.match(text(rows(app)[0]), /reviewer/);
	type(app, 'cost');
	assert.doesNotMatch(text(rows(app)[0]), /Longest wait/);
});

test('a request with a missing, changed or ambiguous destination never selects another decision', () => {
	const target = { kind: 'look', tickets: 2, oldest_since: 40, most_held_up: 5, review_pending: true };
	const request = { kind: 'look', items: [
		{ ticket: 'one', since: 50, holds_up: 5, review: 8 }, { ticket: 'two', since: 40, holds_up: 4, review: 9 },
	] };
	assert.equal(destination([request], target), request);
	assert.equal(destination([], target), undefined);
	assert.equal(destination([request, request], target), undefined);
	for (const change of [{ oldest_since: 49 }, { tickets: 1 }, { kind: 'approve' },
		{ context_blocked: true }, { review_pending: false }, { most_held_up: 9 }]) {
		assert.equal(destination([request], { ...target, ...change }), undefined);
	}
});

test('a changed guest or route invalidates both successful and failed reads even with a retained snapshot', async () => {
	const app = page(project('/original'));
	const late = Promise.withResolvers();
	const pending = refreshOverview(app, () => late.promise);
	app.guest = true;
	late.resolve({ projects: [project('/private')] });
	await pending;
	assert.equal(overview(app), undefined);
	assert.equal(app.hall.known.projects[0].path, '/original');
	app.guest = false;
	const error = Promise.withResolvers();
	const next = refreshOverview(app, () => error.promise);
	app.project = '/elsewhere';
	error.reject(Error('offline'));
	await next;
	assert.equal(app.overview.stale, undefined);
});

test('a running goal can need permission, and the largest blocked branch is first', () => {
	const { groups, unreadable } = activity([
		project('/a', goal('active'), goal('later', [permission]), goal('unfinished', [], { state: 'interrupted', running: false })),
		project('/b', goal('old', [permission], { updated_at: 1 }),
			goal('many', [{ kind: 'look', most_held_up: 2 }, { kind: 'held', most_held_up: 6 }]),
			done('ready'), goal('plan', [{ kind: 'suggestion' }]), goal('draft', [], { state: 'draft', running: false }),
			goal('accepted', [permission], { accepted: true })),
		{ unreadable: 2 },
	]);
	assert.deepEqual(groups.attention.map(({ goal, impact }) => [goal.id, impact]),
		[['many', 6], ['old', 3], ['later', 3], ['unfinished', 0]]);
	assert.deepEqual(groups.running.map(row => row.goal.id), ['active']);
	assert.deepEqual(groups.review.map(row => row.goal.id), ['ready', 'plan']);
	assert.equal(unreadable, 2);
});

test('identical goal names open the correct project, even after filtering and paging', () => {
	const app = page(project('/client-a', goal('release', [permission])),
		project('/client-b', goal('release', [permission]), goal('a'), goal('b'), goal('c'), done('done')));
	assert.equal(rows(app).length, 4);
	assert.match(text(rows(app)[0]), /Permission needed.*client-a.*3 of 10 integrated.*2 working.*3 tickets held up/);
	rows(app)[1].props.onclick();
	assert.deepEqual(app.opened, [['/client-b', 'release']]);
	nodes(overview(app)).find(node => node.props?.class === 'link').props.onclick();
	assert.equal(rows(app).length, 6);
	tab(app, 'review').props.onclick();
	assert.deepEqual(rows(app).map(row => row.props['data-group']), ['review']);
	assert.equal(tab(app, 'review').props['aria-pressed'], 'true');
	// The last review can finish in another window. Its filter must still be removable.
	app.hall.known.projects[1].activity.pop();
	assert.match(text(overview(app)), /None found/);
	assert.equal(tab(app, 'review').props.disabled, false);
	tab(app, 'review').props.onclick();
	assert.equal(rows(app).length, 4);
	assert.equal(tab(app, 'review').props.disabled, true);
});

test('duplicate project names retain full paths, including while filtered', () => {
	const app = page({ ...project('/team/site', done('done')), name: 'site' },
		{ ...project('/client/site', goal('release')), name: 'site' },
		{ ...project('/client/notebook', goal('release')), name: 'notebook' });
	tab(app, 'running').props.onclick();
	assert.match(text(rows(app)[0]), /\/client\/site/);
	assert.match(text(rows(app)[1]), /notebook/);
	assert.doesNotMatch(text(rows(app)[1]), /\/client/);
});

test('a search reaches every one of 500 goals without paging, including duplicates across projects', () => {
	const projects = Array.from({ length: 25 }, (_, p) => ({
		path: `/team-${String(p).padStart(2, '0')}/shop`, name: 'shop',
		activity: Array.from({ length: 20 }, (_, i) => goal(`deploy-${String(i).padStart(2, '0')}`,
			i % 2 ? [permission] : [], { title: '發佈 Café' })),
	}));
	const app = page(...projects);
	assert.equal(rows(app).length, 4);
	assert.match(text(rows(app)[0]), /deploy-01/);
	for (const { path, activity } of projects) {
		for (const { id } of activity) {
			type(app, ` ${id.toUpperCase()}   ${path}  發佈  Ｃａｆｅ\u0301`);
			const result = rows(app);
			assert.equal(result.length, 1);
			assert.ok(text(result[0]).includes(id));
			result[0].props.onclick();
			assert.deepEqual(app.opened.pop(), [path, id]);
		}
	}
	assert.equal(text(otherGoals(app)), 'Other goals');
});

test('search and status filters compose and survive updates without changing the global alert count', async () => {
	const app = page();
	Object.assign(app, { project: '/my', id: 'current' });
	const refresh = (...more) => refreshOverview(app, () => ({ projects: [
		project('/my', goal('current', [permission]), goal('a', [permission])),
		project('/shared', done('release'), ...more),
	] }));
	await refresh(goal('b', [permission]));
	otherGoals(app).props.onclick();
	app.overview.limit = 12;
	type(app, 'shared');
	assert.equal(app.overview.limit, 4);
	assert.equal(rows(app).length, 2);
	tab(app, 'attention').props.onclick();
	assert.match(text(rows(app)[0]), /Permission needed/);
	assert.equal(text(otherGoals(app)), 'Other goals2');
	await refresh();
	assert.equal(search(app).props.value, 'shared');
	assert.equal(rows(app).length, 0);
	assert.match(text(overview(app)), /No matches in this group/);
	assert.equal(tab(app, 'attention').props.disabled, false);
	tab(app, 'attention').props.onclick();
	assert.match(text(rows(app)[0]), /release/);
	type(app, 'current');
	assert.equal(rows(app).length, 0);
	switcher(app).props.oncancel();
	otherGoals(app).props.onclick();
	assert.equal(search(app).props.value, '');
	assert.equal(rows(app).length, 2);
});

test('a project updates permissions and failures without replacing trust or opening a goal', async () => {
	const app = page();
	app.project = '/project';
	app.workspace = { goals: [goal('a')], trusted: true };
	const calls = [];
	const poll = (...goals) => refreshOverview(app, (...args) => {
		calls.push(args);
		return { goals };
	});
	await poll(goal('a', [permission]), done('b'), { error: 'private' });
	assert.equal(app.workspace.trusted, true);
	assert.match(text(overview(app)), /Could not read 1 goal.*Permission needed.*Review the result/);
	assert.equal(text(overview(app)).includes('private'), false);
	await poll(goal('a'), done('b'));
	assert.equal(tab(app, 'attention').props.disabled, true);
	assert.equal(text(overview(app)).includes('Permission needed'), false);
	assert.deepEqual(calls[0], ['goals/list', { summary: true }, '/project']);
	assert.deepEqual(app.opened, []);
});

test('the switcher omits the current goal, never a matching ID in another project', async () => {
	const app = page();
	Object.assign(app, { project: '/alias', goal: { workspace: '/project' }, id: 'current' });
	const calls = [];
	await refreshOverview(app, (...args) => {
		calls.push(args);
		return { projects: [
			project('/project', goal('current', [permission]), goal('waiting', [permission]), goal('active'), done('done')),
			project('/another', goal('current', [permission])),
		] };
	});
	assert.deepEqual(calls, [['projects/list', { current: '/project', skip: 'current' }]]);
	const button = otherGoals(app);
	assert.equal(text(button), 'Other goals2');
	button.props.onclick();
	assert.equal(app.overview.open, true);
	assert.equal(switcher(app).tag, 'dialog');
	assert.equal(rows(app).length, 4);
	tab(app, 'attention').props.onclick();
	assert.equal(rows(app).length, 2);
	rows(app)[1].props.onclick();
	assert.deepEqual(app.opened, [['/another', 'current']]);
	switcher(app).props.oncancel();
	assert.equal(app.overview.open, false);
	otherGoals(app).props.onclick();
	assert.equal(rows(app).length, 4);
});

test('a failed read stays distinct from zero, and a late reply cannot follow the owner into a guest view', async () => {
	const app = page();
	Object.assign(app, { project: '/project', id: 'current' });
	assert.match(text(overview(app)), /Reading/);
	const offline = () => { throw Error('offline'); };
	await refreshOverview(app, offline);
	assert.match(text(overview(app)), /unavailable/);
	assert.equal(text(otherGoals(app)), 'Other goals!');
	await refreshOverview(app, () => ({ projects: [{ unreadable: 2 }, project('/a', done('ready'))] }));
	assert.equal(text(otherGoals(app)), 'Other goals!');
	assert.match(text(overview(app)), /Could not read 2 goals/);
	await refreshOverview(app, offline);
	assert.match(text(overview(app)), /Updates interrupted.*ready/);
	await refreshOverview(app, () => ({ projects: [project('/project')] }));
	assert.match(text(overview(app)), /No other goals/);
	assert.equal(text(otherGoals(app)), 'Other goals');
	const late = Promise.withResolvers();
	const request = refreshOverview(app, () => late.promise);
	app.overview = undefined;
	late.resolve({ projects: [project('/secret', goal('private'))] });
	await request;
	assert.equal(otherGoals(app), undefined);
});

test('a switcher can inspect other goals but cannot discard local edits', async () => {
	const app = page();
	Object.assign(app, { project: '/project', id: 'current' });
	await refreshOverview(app, () => ({ projects: [project('/other', done('ready'))] }));
	// A text-only project draft may leave a missing wish image list.
	assert.equal(rows({ ...app, pictures: { wish: undefined } })[0].props.disabled, false);
	for (const edit of [{ words: { plan: 'keep' } }, { remarks: ['keep'] }, { pictures: { wish: undefined, tell: ['keep'] } },
		{ form: {} }, { refusing: 'command', instead: 'no' }]) {
		const editing = { ...app, ...edit };
		assert.match(text(switcher(editing)), /finish or discard/);
		assert.equal(rows(editing)[0].props.disabled, true);
	}
	assert.equal(rows(app)[0].props.disabled, false);
	assert.deepEqual(app.opened, []);
});

test('a slow poll cannot overlap, restore a forgotten project or write into a new route', async () => {
	const app = page(project('/old'));
	const first = Promise.withResolvers();
	const updating = refreshOverview(app, () => first.promise);
	let requests = 0;
	await refreshOverview(app, () => { requests++; });
	assert.equal(requests, 0);
	app.hall.known = { projects: [] };
	first.resolve({ projects: [project('/old')] });
	await updating;
	assert.deepEqual(app.hall.known.projects, []);
	app.project = '/a';
	app.workspace = { goals: [] };
	const second = Promise.withResolvers();
	const changing = refreshOverview(app, () => second.promise);
	app.workspace = { goals: [goal('new')] };
	second.resolve({ goals: [goal('old')] });
	await changing;
	assert.equal(app.workspace.goals[0].id, 'new');
	const third = Promise.withResolvers();
	const leaving = refreshOverview(app, () => third.promise);
	app.overview = undefined;
	third.resolve({ goals: [goal('old')] });
	await leaving;
	assert.equal(app.workspace.goals[0].id, 'new');
	assert.equal(overview(app), undefined);
	await refreshOverview(app, () => { requests++; });
	assert.equal(requests, 0);
});

test('returning to a visible tab refreshes stale results and abort stops the watcher', async t => {
	const app = page(project('/a', goal('a')));
	await refreshOverview(app, () => { throw Error('network'); });
	assert.match(text(overview(app)), /Updates interrupted/);
	assert.equal(rows(app).length, 1);
	const controller = new AbortController();
	t.after(() => controller.abort());
	const updated = Promise.withResolvers();
	app.schedule = updated.resolve;
	const requests = [];
	const document = Object.assign(new EventTarget(), { hidden: true });
	Object.assign(globalThis, {
		document, location: { hash: '' }, sessionStorage: { getItem: () => 'test' },
		fetch: async (path, { body }) => {
			requests.push([path, JSON.parse(body).method]);
			return Response.json({ result: { projects: [project('/a', goal('a', [permission]))] } });
		},
	});
	watchOverview(app, controller.signal);
	assert.equal(requests.length, 0);
	document.hidden = false;
	document.dispatchEvent(new Event('visibilitychange'));
	await updated.promise;
	assert.equal(app.overview.stale, false);
	assert.match(text(overview(app)), /Permission needed/);
	controller.abort();
	document.dispatchEvent(new Event('visibilitychange'));
	assert.deepEqual(requests, [['/api/call', 'projects/list']]);
});

test('the foreground owner sees external checks without disturbing an open comparison', async t => {
	const app = { ...page(), id: 'chosen', project: '/a', goal: goal('chosen'), instructionIssues: { checkedAt: 0 } };
	const controller = new AbortController();
	t.after(() => controller.abort());
	const document = Object.assign(new EventTarget(), { hidden: true });
	Object.assign(globalThis, {
		document, location: { hash: '' }, sessionStorage: { getItem: () => 'test' },
		fetch: async () => Response.json({ result: { projects: [] } }),
	});
	let checks = 0;
	const wake = async () => {
		document.dispatchEvent(new Event('visibilitychange'));
		await new Promise(resolve => setImmediate(resolve));
	};
	watchOverview(app, controller.signal, () => { checks++; });
	await wake();
	assert.equal(checks, 0);
	document.hidden = false;
	app.deliveries = {};
	await wake();
	assert.equal(checks, 0);
	app.deliveries = undefined;
	await wake();
	assert.equal(checks, 1);
	app.instructionIssues.checkedAt = Date.now();
	await wake();
	assert.equal(checks, 1);
	app.instructionIssues.checkedAt -= 5001;
	await wake();
	assert.equal(checks, 2);
	app.goal.accepted = true;
	await wake();
	app.goal.accepted = false;
	app.guest = true;
	await wake();
	app.guest = false;
	controller.abort();
	await wake();
	assert.equal(checks, 2);
});

test('unread is a lens on active goals, preserving the real decision count and project identity', () => {
	const recovered = { updated: 3, problems: 2, recovered: 1, reviews: 1, integrated: 2 };
	const other = { updated: 2, problems: 1, recovered: 0, reviews: 1, integrated: 1 };
	const app = page(project('/A', goal('same', [permission], { unread: recovered }), done('read')),
		project('/B', goal('same', [], { unread: other }),
			{ ...done('accepted'), accepted: true, unread: recovered }));
	assert.equal(rows(app).length, 3);
	assert.equal(text(tab(app, 'attention')), 'Needs you1');
	assert.equal(text(tab(app, 'unread')), 'Unread progress2');
	const old = rows(app)[0];
	tab(app, 'unread').props.onclick();
	old.props.onclick();
	assert.deepEqual(app.opened, []);
	assert.equal(rows(app).length, 2);
	assert.match(text(rows(app)[0]), /Had setbacks · 2.*Later integrated · 1/);
	const prior = rows(app)[1];
	choose(app, 'data-changed', 'recovered');
	prior.props.onclick();
	assert.deepEqual(app.opened, []);
	assert.equal(rows(app).length, 1);
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/A', 'same', { kind: 'recap', changed: 'recovered' }]);
	choose(app, 'data-changed', 'reviews');
	assert.equal(rows(app).length, 2);
	type(app, '/B same');
	assert.equal(rows(app).length, 1);
	assert.equal(text(tab(app, 'unread')), 'Unread progress1');
	assert.doesNotMatch(text(rows(app)[0]), /Later integrated/);
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.pop(), ['/B', 'same', { kind: 'recap', changed: 'reviews' }]);
	type(app, '');
	tab(app, 'unread').props.onclick();
	assert.equal(text(tab(app, 'attention')), 'Needs you1');
	assert.equal(rows(app).length, 3);
});

test('an unavailable recap does not erase a real approval or pretend the goal has been read', () => {
	const app = page(project('/one', goal('g', [permission], { recap_unavailable: true })));
	assert.match(text(overview(app)), /Could not check unread progress for 1 goal/);
	assert.match(text(rows(app)[0]), /Permission needed.*Could not load the recap/);
	tab(app, 'unread').props.onclick();
	assert.equal(rows(app).length, 0);
	assert.doesNotMatch(text(overview(app)), /No unread ticket activity in active goals/);
	tab(app, 'attention').props.onclick();
	assert.equal(rows(app).length, 1);
});

test('a second owner or CLI can advance the selected position, and an older response cannot rewind it', async () => {
	const app = page();
	Object.assign(app, { project: '/one', id: 'active', seenThrough: 3 });
	const refresh = seen_through => refreshOverview(app, () => ({ projects: [], seen_through }));
	await refresh(10);
	await refresh(7);
	await refresh('not a number');
	assert.equal(app.seenThrough, 10);
	app.recap = { data: { through: 10 } };
	await refresh(15);
	assert.equal(app.seenThrough, 10);
	app.recap = undefined;
	await refresh(15);
	assert.equal(app.seenThrough, 15);
	app.guest = true;
	await refresh(20);
	assert.equal(app.seenThrough, 15);
});

test('the handoff activity filter includes recovered work without creating a current request', () => {
	const app = page(project('/A',
		goal('fixed', [], { unread: { updated: 1, recovered: 1, problems: 1, withheld: 1, integrated: 1 } }),
		goal('failed-check', [], { unread: { updated: 1, problems: 1 } })));
	tab(app, 'unread').props.onclick();
	choose(app, 'data-changed', 'withheld');
	assert.equal(rows(app).length, 1);
	assert.match(text(rows(app)[0]), /Tickets with blocked handoffs · 1/);
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened, [['/A', 'fixed', { kind: 'recap', changed: 'withheld' }]]);
});

test('activity gaps span groups, keep approval counts unchanged and only route to live work', () => {
	const quiet = (longest_ms, working, reviewing) => ({ quiet: { longest_ms, working, reviewing } });
	const projects = [
		project('/client', goal('one', [permission], { ...quiet(183000, 1, 0), unread: { updated: 3 } }), goal('recent', [], quiet(180000, 0, 1))),
		project('/service', goal('two', [], quiet(421000, 0, 1)), { ...done('done'), ...quiet(550000, 2, 0) }),
	];
	const app = page(...projects);
	assert.match(text(tab(app, 'attention')), /1$/);
	assert.match(text(tab(app, 'quiet')), /2$/);
	tab(app, 'quiet').props.onclick();
	const [first, second] = rows(app);
	assert.equal(rows(app).length, 2);
	assert.match(text(first), /two.*Longest gap · 7 min 1 s.*Reviews without updates · 1/);
	assert.match(text(second), /one.*Working without updates · 1.*Unread changes · 3 tickets/);
	first.props.onclick();
	assert.deepEqual(app.opened, [['/service', 'two', { kind: 'quiet' }]]);
	type(app, 'client');
	first.props.onclick();
	assert.equal(app.opened.length, 1, 'no navigation from a stale search');
	assert.equal(rows(app).length, 1);
	rows(app)[0].props.onclick();
	assert.deepEqual(app.opened.at(-1), ['/client', 'one', { kind: 'quiet' }]);
	tab(app, 'attention').props.onclick();
	second.props.onclick();
	assert.equal(app.opened.length, 2, 'no accidental permission navigation during tab switch');
	type(app, '');
	tab(app, 'quiet').props.onclick();
	for (const p of projects) for (const g of p.activity) delete g.quiet;
	assert.equal(rows(app).length, 0);
	assert.match(text(overview(app)), /No active tickets have gone/);
	tab(app, 'quiet').props.onclick();
	assert.equal(tab(app, 'quiet'), undefined);
	assert.match(text(tab(app, 'attention')), /1$/);
	app.guest = true;
	assert.equal(overview(app), undefined);
});

test('project, workspace and switcher waits use their own last successful snapshot', async () => {
	const since = 1_700_000_000_000;
	const request = goal('check', [{ ...permission, tickets: 1, oldest_since: since }]);
	const projects = [project('/work', request)];
	for (const source of ['home', 'project', 'other']) {
		const app = page(...projects);
		app.hall.known.at = since + 10000;
		if (source !== 'home') {
			app.project = '/work';
			app.workspace = { at: since + 11000, goals: [request] };
		}
		if (source === 'other') app.id = 'current';
		else assert.match(text(rows(app)[0]), source === 'home' ? /Longest wait 10 s/ : /Longest wait 11 s/);
		const read = at => refreshOverview(app, () => ({ at, projects, goals: [request] }));
		await read(since + 15000);
		assert.match(text(rows(app)[0]), /Longest wait 15 s/);
		await refreshOverview(app, () => { throw Error('offline'); });
		assert.match(text(rows(app)[0]), /Longest wait 15 s/);
		await read(since + 31000);
		assert.match(text(rows(app)[0]), /Longest wait 31 s/);
	}
});

test('the same goal is ready for review in the list and the decision panel', () => {
	assert.equal(goalGroup(done('a')), 'review');
	assert.equal(goalGroup(goal('a', [{ kind: 'suggestion' }])), 'review');
	assert.equal(goalGroup(goal('a', [{ kind: 'accept' }, permission])), 'attention');
	assert.equal(goalGroup({ ...done('a'), checks_unavailable: true }), 'attention');
	assert.equal(goalGroup({ ...done('a'), accepted: true }), undefined);
});

test('a link through an alias polls the repository root used to create the goal', async () => {
	const app = page();
	app.project = '/alias/subfolder';
	app.workspace = { workspace: '/project', goals: [done('review')] };
	await refreshOverview(app, (method, params, project) => {
		assert.equal(method, 'goals/list');
		return { goals: project === '/project' ? [done('review')] : [] };
	});
	assert.equal(app.workspace.goals[0]?.id, 'review');
});
