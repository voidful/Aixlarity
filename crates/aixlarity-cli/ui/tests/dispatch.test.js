import assert from 'node:assert/strict';
import { test } from 'node:test';
import { dispatchFilters, dispatchReason, dispatchText } from '../dispatch.js';
import { arranged } from '../list.js';

const text = node => node.text ?? node.children.map(text).join('');
const job = (reason, extra = {}) => ({ stage: 'waiting', ready: true, dispatch: { reason, ...extra } });

test('the list removes a scheduled ticket as soon as another gets the slot', () => {
	const app = {
		rows: [job('ready'), job('workers'), job('quota'), job('overlap'), job('prerequisite')],
		clips: [], inUse: Infinity, filter: '', matches: () => true,
	};
	const groups = () => arranged(app).map(g => [g.name, g.indexes]);
	assert.deepEqual(groups(), [['next', [0]], ['queued', [1, 2, 3]], ['later', [4]]]);
	app.rows[0] = job('workers');
	app.rows[1] = job('ready');
	assert.deepEqual(groups(), [['next', [1]], ['queued', [0, 2, 3]], ['later', [4]]]);
});

test('a conflict can lead back to ticket zero, whose title is always plain text', () => {
	let selected;
	const app = { rows: [{ title: '<file>' }], select: i => { selected = i; }, goal: {} };
	const conflict = dispatchReason(app, job('overlap', { other: 0 }));
	assert.equal(conflict.props['data-reason'], 'overlap');
	const link = conflict.children.find(c => c.tag === 'button');
	assert.equal(link.children[0].text, '<file>');
	link.props.onclick();
	assert.equal(selected, 0);
	const need = job('check_dependency', { other: 0 });
	assert.doesNotMatch(text(dispatchReason(app, need)), /file/);
	assert.match(text(dispatchReason(app, need, true)), /<file>/);
	assert.equal(dispatchReason(app, {}), undefined);
});

test('an active reason remains removable when the last match starts', () => {
	let redraws = 0;
	const app = { rows: [job('workers'), job('workers')], teamLimit: 72, schedule() { redraws++; } };
	const button = () => dispatchFilters(app, [0, 1]).children.find(c => c.key === 'workers');
	assert.match(text(button()), /2/);
	button().props.onclick();
	assert.equal(app.dispatchFilter, 'workers');
	assert.equal(app.teamLimit, undefined);
	app.rows = [{}, {}];
	assert.equal(button().props['aria-pressed'], 'true');
	assert.match(text(button()), /0/);
	button().props.onclick();
	assert.equal(app.dispatchFilter, undefined);
	assert.equal(dispatchFilters(app, [0, 1]), undefined);
	assert.equal(redraws, 2);
});

test('reviews, adaptive limits, cooldowns and budget each explain a different decision', () => {
	const app = { goal: { workers: 12, room: { agents: 4, brake: 'starting' } } };
	const row = job('ready', { executor: 'codex' });
	assert.match(dispatchText(app, { ...row, review_by: { executor: 'codex' } }), /review · Codex/);
	assert.match(dispatchText(app, job('workers')), /4 of 12/);
	const reasons = ['ready', 'workers', 'held', 'overlap', 'budget', 'quota', 'provider_capacity',
		'prerequisite', 'check_dependency', 'draining', 'planning', 'cooldown'];
	const labels = reasons.map(reason => dispatchText(app, job(reason, { executor: 'claude', until: 5000 })));
	assert.equal(new Set(labels).size, 12);
	assert.ok(labels.every(Boolean));
	assert.match(labels.at(-1), /Claude rate limit until/);
});
