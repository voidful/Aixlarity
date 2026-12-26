// A preview is a read of the goal. Never use the command path to get one:
// even an apparently harmless command may wake a waiting engine.
import { call } from './api.js';
import { reasons } from './dispatch.js';
import { h } from './dom.js';
import { fromProgram, t } from './i18n.js';
import { agents, digits } from './words.js';

export const limits = rows => Object.fromEntries(rows.map(({ executor, usd, workers }) => [executor, { usd, workers }]));
const fields = ['usd', 'workers'];
const differs = (a, b) => fields.some(key => a[key] !== b?.[key]);
export const same = (a, b) => Object.keys(a).length === Object.keys(b).length &&
	Object.keys(a).every(id => !differs(a[id], b[id]));

// Keep the original text while typing. An empty number box is not a request
// to stop dispatch. Only send a complete, finite proposal to the scheduler.
function proposal(values) {
	const quotas = {};
	for (const [id, { usd, workers }] of Object.entries(values)) {
		if (String(usd).trim() === '' || !Number.isFinite(+usd) || +usd < 0 ||
			!Number.isInteger(+workers) || +workers < 1 || +workers > 100) return;
		quotas[id] = { usd: +usd, workers: +workers };
	}
	return quotas;
}

export function forgetLimits(app) {
	clearTimeout(app.quotaEdit?.timer);
	app.quotaEdit = undefined;
	app.schedule();
}

// One edit object per input. A late reply is useless after a newer keystroke,
// after a reset, or on another project that happens to have the same goal ID.
export function previewLimits(app, previous, values, request = call, delay = 200) {
	clearTimeout(app.quotaEdit?.timer);
	const goal = app.goal.id;
	const project = app.project;
	const quotas = proposal(values);
	const edit = { previous, values, quotas };
	app.quotaEdit = edit;
	const current = () => app.quotaEdit === edit && app.goal?.id === goal && app.project === project;
	app.schedule();
	if (!quotas) return;
	if (same(previous, quotas) && same(previous, limits(app.goal.quotas))) {
		forgetLimits(app);
		return;
	}
	edit.timer = setTimeout(async () => {
		if (!current()) return;
		const sent = Date.now();
		try {
			const result = await request('goals/preview_quotas', { goal, quotas }, project);
			if (!current()) return;
			edit.result = result;
			// The server clock may be different from the browser's. Use a
			// duration and err on the early side by including transit time.
			if (result.valid_until != null) {
				edit.expires = sent + result.valid_until - result.at;
				const wait = edit.expires - Date.now();
				if (wait > 0 && wait <= 2147483647) {
					edit.timer = setTimeout(() => { if (current()) app.schedule(); }, wait);
				}
			}
		} catch (error) {
			if (current()) edit.error = fromProgram(error.message || '') || t`Could not preview this batch.`;
		}
		if (current()) app.schedule();
	}, delay);
}

// Preserve only fields the user changed. Copying an entire row would silently
// put an old spending limit back when the user only edited the worker count.
export function rebase(edit, latest) {
	const values = {};
	for (const [id, row] of Object.entries(latest)) {
		values[id] = { ...row };
		for (const key of fields) {
			const value = edit.values[id]?.[key];
			if (value != null && (value === '' || Number(value) !== edit.previous[id]?.[key])) values[id][key] = value;
		}
	}
	return values;
}

export function previewStatus(app) {
	const edit = app.quotaEdit;
	if (!edit) return 'clean';
	const result = edit.result;
	if (!same(edit.previous, limits(app.goal.quotas))) return 'conflict';
	if (!edit.quotas) return 'invalid';
	if (edit.error) return 'error';
	if (!result) return 'pending';
	if (!same(edit.previous, limits(result.before.providers))) return 'behind';
	if (result.sequence < app.goal.sequence || Date.now() >= edit.expires) return 'older';
	return 'ready';
}

const effects = {
	wait: t`Now waiting`, start: t`Can start`, switch: t`Reassigned`, resize: t`Reservation changed`,
};

// Keep sub-cent changes visible when comparing two reservations.
const amount = value => '$' + value.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 9 });
function route(decision, usd, before) {
	const service = decision.executor !== before?.executor && agents(decision.executor);
	return [service, usd == null ? reasons[decision.reason] : amount(usd), decision.other].filter(Boolean).join(' · ');
}

function ticket(app, change) {
	const index = app.indexOf?.(change.ticket);
	const name = [change.ticket, change.title].join(' · ');
	return h('li', { key: change.ticket },
		h('b', { class: change.effect === 'wait' && 'warn' }, effects[change.effect]),
		change.review && h('b', {}, ' · ', t`Peer review`),
		index >= 0 && app.rows[index]?.id === change.ticket
			? h('button.link', { type: 'button', onclick: () => app.select(index) }, name)
			: h('div', {}, name),
		h('div.dim.quota-route', {}, h('span', {}, route(change.before, change.before_usd)), ' → ',
			h('span', {}, route(change.after, change.after_usd, change.before))));
}

function comparison(app, { before, after, changes, mode }) {
	// Include causes that went away. Only looking at the new queue hides
	// which constraint was lifted, especially if another takes its place.
	const waiting = Object.keys({ ...before.waiting, ...after.waiting });
	const item = (label, was, next) => h('div.quota-pair', {},
		h('span', {}, label), h('b', {}, was, ' → ', next));
	return [
		h('div.quota-totals', {},
			item(t`Tickets in this batch`, before.starts, after.starts),
			item(t`New reservations · US$`, amount(before.reserve_usd), amount(after.reserve_usd))),
		after.providers.map((q, i) => item(agents(q.executor), before.providers[i].next, q.next)),
		mode !== 'running' && mode !== 'draining' && h('p.dim', {}, t`These tickets can start when the goal runs.`),
		changes.length ? h('ol.quota-changes', {}, changes.slice(0, 4).map(change => ticket(app, change)))
			: h('p', {}, t`The next batch is unchanged.`),
		changes.length > 4 && h('details', {}, h('summary', {}, t`Show ${digits(changes.length - 4)} more`),
			h('ol.quota-changes', {}, changes.slice(4).map(change => ticket(app, change)))),
		waiting.length > 0 && h('div.dim.quota-waits', {}, h('b', {}, t`Waiting tickets by reason`),
			waiting.map(why => item(reasons[why], digits(before.waiting[why] ?? 0), digits(after.waiting[why] ?? 0)))),
	];
}

export function previewPanel(app, status) {
	const edit = app.quotaEdit;
	if (!edit) return h('p.dim', {}, t`Edit a limit to preview the next batch. Nothing changes until you apply.`);
	const refresh = () => previewLimits(app, edit.previous, edit.values);
	const latest = limits(app.goal.quotas);
	const conflict = status === 'conflict';
	const ready = status === 'ready' || status === 'older';
	return h('div.quota-preview', { key: 'preview', 'aria-busy': status === 'pending' ? 'true' : 'false' },
		h('strong', {}, t`Next batch preview`),
		h('div', { role: 'status' },
			status === 'pending' && t`Comparing limits…`,
			status === 'invalid' && t`Enter a budget of zero or more and 1 to 100 agents for each service.`,
			status === 'error' && edit.error,
			status === 'behind' && t`The limits changed. Waiting for the current settings.`,
			status === 'older' && t`Progress or availability changed. This preview may be out of date.`,
			conflict && t`The limits changed elsewhere. Check the new limits before applying your edits.`,
			ready && t`Current → proposed`),
		conflict && [
			Object.entries(latest).filter(([id, row]) => differs(row, edit.previous[id])).map(([id, row]) =>
				h('p', {}, t`${agents(id)} now has a ${amount(row.usd)} limit and ${row.workers} agent slots.`)),
			h('button', { type: 'button', onclick: () => previewLimits(app, latest, rebase(edit, latest)) }, t`Keep my edits and compare`),
		],
		['older', 'behind', 'error'].includes(status) && h('button', { type: 'button', onclick: refresh }, t`Refresh preview`),
		ready && comparison(app, edit.result));
}
