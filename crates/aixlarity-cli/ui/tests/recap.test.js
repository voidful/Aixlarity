import assert from 'node:assert/strict';
import { test } from 'node:test';
import { groupChanges, history, markSeen, openRecap, recap } from '../recap.js';

const change = (id, more = {}) => ({
	id, started: 1, claimed: 0, review_started: 0, review_interrupted: 0, checked: 0, failures: 0, asked: 0, interrupted: 0,
	approved: 0, rejected: 0, incomplete: 0, integrated: false, ...more,
});
function page() {
	const rows = ['source', 'reader', 'final'].map((id, i) => ({
		id, stage: 'waiting', title: id, depends_on: i ? [i - 1] : [],
	}));
	return {
		rows, needs: [], asks: new Map(), id: 'goal-A', project: '/project',
		indexOf: id => rows.findIndex(row => row.id === id),
		goal: { sequence: 8, executor: 'fake' }, schedule() {}, report() {},
	};
}
const summary = (tickets, after = 0, through = 8) => ({ tickets, after, through, through_at: 1000, after_at: after && 1000 });
const find = (node, name) => node.props?.id === name ? node : node.children?.flatMap(n => find(n, name) || [])[0];

test('decisions come first, then failures, then downstream impact, even after recovery', () => {
	const app = page();
	const first = change('source');
	const second = change('reader', { integrated: true, rejected: 1, failures: 1, approved: 1 });
	const last = change('final', { asked: 1 });
	app.asks.set(last.id, {});
	const input = [first, second, last];
	const { all, problems, reviews, integrated } = groupChanges(app, input);
	assert.deepEqual(all, [last, second, first]);
	assert.deepEqual(problems, [second]);
	assert.deepEqual(reviews, [second]);
	assert.deepEqual(integrated, [second]);
	assert.equal(history(second), 'Work started ×1 · Changes requested ×1 · Review passed ×1 · Integrated');
	assert.deepEqual(groupChanges(page(), [last, first]).all, [first, last]);
});

test('the receipt stops at the snapshot even when the board moves or two clicks overlap', async () => {
	const app = page();
	const calls = [];
	const send = async (method, params, project) => {
		calls.push([method, params.goal, params.through, project]);
		return method === 'goals/recap' ? summary([change('reader')]) : { after: 8 };
	};
	await openRecap(app, send);
	assert.equal(calls.length, 1);
	assert.ok(!find(recap(app), 'recap-refresh'));
	app.goal.sequence = 10;
	assert.ok(find(recap(app), 'recap-refresh'));
	await Promise.all([markSeen(app, send), markSeen(app, send)]);
	assert.deepEqual(calls, [['goals/recap', 'goal-A', 8, '/project'], ['goals/recap_seen', 'goal-A', 8, '/project']]);
	assert.equal(app.seenThrough, 8);
	assert.equal(app.recap, undefined);
});

test('late replies cannot replace a newer recap, even with the same goal ID', async () => {
	const app = page();
	const first = Promise.withResolvers();
	const old = openRecap(app, () => first.promise);
	app.project = '/another';
	await openRecap(app, () => summary([], 8));
	first.resolve(summary([change('source')]));
	await old;
	assert.equal(app.recap.data.after, 8);
	assert.ok(!find(recap(app), 'recap-seen'));
	await markSeen(app, () => assert.fail());
});

test('a failed read or an unconfirmed receipt does not move the read position', async () => {
	const app = page();
	const fail = async () => { throw Error('private text'); };
	await openRecap(app, fail);
	assert.ok(find(recap(app), 'recap-refresh'));
	assert.ok(!find(recap(app), 'recap-seen'));
	assert.ok(!JSON.stringify(recap(app)).includes('private text'));
	await openRecap(app, () => summary([], 4));
	await markSeen(app, fail);
	assert.equal(app.seenThrough, 4);
	assert.equal(app.recap.saving, false);
	assert.ok(app.recap.error);
	assert.ok(find(recap(app), 'recap-seen'));
});

test('the largest team has a bounded initial list, including removed tickets', async () => {
	const app = page();
	const tickets = Array.from({ length: 5000 }, (_, i) => change('gone-' + i, { interrupted: 1 }));
	await openRecap(app, () => summary(tickets));
	const html = JSON.stringify(recap(app));
	assert.equal((html.match(/data-recap-ticket/g) ?? []).length, 20);
	assert.equal(app.recap.groups.problems.length, 5000);
});

test('the live line identifies the reviewer, even if the author works for another provider', async () => {
	const app = page();
	const source = app.rows[0];
	source.executor = 'claude';
	source.review_by = { executor: 'codex', model: 'peer' };
	await openRecap(app, () => summary([change('source', { review_started: 1 })]));
	assert.equal(app.recap.groups.reviews.length, 1);
	assert.match(JSON.stringify(recap(app)), /waiting for review by Codex · peer/);
	source.stage = 'working';
	assert.match(JSON.stringify(recap(app)), /Codex · peer is reviewing/);
	assert.doesNotMatch(JSON.stringify(recap(app)), /Claude · Working/);
	const broken = change('source', { started: 0, interrupted: 1, review_interrupted: 1 });
	assert.equal(history(broken), 'Review interrupted ×1');
	assert.equal(groupChanges(app, [broken]).reviews.length, 1);
	assert.equal(history(change('source', { started: 0, claimed: 1 })), 'Submitted for checks ×1');
	assert.equal(history(change('source', { started: 0, reassigned: 1 })), 'Reassigned ×1');
});

test('an empty snapshot never claims to be up to date after the goal advances', async () => {
	const app = page();
	await openRecap(app, () => summary([], 8));
	assert.match(JSON.stringify(recap(app)), /up to date/);
	app.goal.sequence++;
	assert.doesNotMatch(JSON.stringify(recap(app)), /up to date/);
	assert.ok(find(recap(app), 'recap-refresh'));
});

test('recovery requires both events on one ticket and returns to other goals only on explicit read', async () => {
	const app = page();
	const origin = { kind: 'recap', changed: 'recovered' };
	const returned = [];
	app.showUnread = hint => returned.push(hint);
	const recovered = change('source', { integrated: true, interrupted: 2, failures: 3 });
	const latest = () => summary([recovered, change('reader', { failures: 1 }), change('final', { integrated: true })]);
	await openRecap(app, latest, origin);
	assert.equal(app.recap.filter, 'recovered');
	assert.deepEqual(app.recap.groups.recovered, [recovered]);
	assert.equal(app.recap.groups.problems.length, 2);
	assert.equal(app.recap.groups.integrated.length, 2);
	assert.equal((JSON.stringify(recap(app)).match(/data-recap-ticket/g) ?? []).length, 1);
	assert.deepEqual(returned, []);
	await markSeen(app, async () => ({ after: 8 }));
	assert.deepEqual(returned, [origin]);

	app.goal.sequence = 10;
	await openRecap(app, () => summary([change('reader')], 8, 10), origin);
	assert.equal(app.recap.filter, 'all');
	assert.ok(app.recap.changed);
	app.goal.sequence = 11;
	await markSeen(app, (_, params) => ({ after: params.through }));
	assert.equal(app.seenThrough, 10);
	assert.equal(returned.length, 1, 'newer work stays visible on the current board');
});

test('another window can finish the requested recap while navigating without silently creating a receipt', async () => {
	const app = page();
	await openRecap(app, () => summary([], 8, 8), { kind: 'recap', changed: 'reviews' });
	assert.equal(find(recap(app), 'recap-seen'), undefined);
	assert.ok(find(recap(app), 'recap-others'));
	await markSeen(app, () => assert.fail('there is nothing to mark as read'));
});
