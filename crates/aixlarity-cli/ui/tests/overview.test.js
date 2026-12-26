import assert from 'node:assert/strict';
import { test } from 'node:test';
import { activity, otherGoals, overview, refreshOverview, switcher, watchOverview } from '../overview.js';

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
const tab = (app, key) => nodes(overview(app)).find(node => node.key === key && node.tag === 'button');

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
	assert.match(text(rows(app)[0]), /Permission needed.*client-a.*3 of 10 integrated.*2 working.*holds up 3 tickets/);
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
	Object.assign(app, { project: '/project', id: 'current' });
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
	for (const edit of [{ words: { plan: 'keep' } }, { remarks: ['keep'] }, { pictures: { tell: ['keep'] } },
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
