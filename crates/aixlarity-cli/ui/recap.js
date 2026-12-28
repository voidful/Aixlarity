// A goal can recover from a failure before the next frame. Use the journal
// for what happened, and the live board only for what to do about it now.
import { call, Locked } from './api.js';
import { graph } from './coordination.js';
import { h } from './dom.js';
import { place, t } from './i18n.js';
import { isWanted } from './layout.js';
import { agents, digits, doing, RECAP_FILTERS, standing, STAGES } from './words.js';

const PAGE = 20;
const at = ms => new Date(ms).toLocaleString(place, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' });

export function recapButton(app) {
	const fresh = app.goal.sequence > app.seenThrough;
	return h('button.recap-open', {
		id: 'recap-open', type: 'button', 'aria-haspopup': 'dialog',
		title: fresh ? t`New activity` : t`Catch up`, onclick: () => openRecap(app),
	}, h('svg', { viewBox: '0 0 24 24', width: 17, height: 17, 'aria-hidden': 'true', fill: 'none',
		stroke: 'currentColor', 'stroke-width': 2, 'stroke-linejoin': 'round', 'stroke-linecap': 'round' },
		h('path', { d: 'M3 4v5h5M3.6 9A9 9 0 1 1 4 16M12 7v5l3 2' })),
	t`Catch up`, fresh && h('i', { role: 'img', 'aria-label': t`New activity` }));
}

// Sort once when a recap arrives. Live activity must not swap two tickets
// while the owner is reading one of them. A ticket may be in several groups.
export function groupChanges(app, tickets) {
	const { links } = graph(app);
	const rank = tickets.map(item => {
		const i = app.indexOf(item.id);
		const problem = item.failures > 0 || item.interrupted > 0;
		return { item, problem, waiting: app.asks.has(item.id), impact: links[i]?.impact ?? 0 };
	});
	rank.sort((a, b) => b.waiting - a.waiting || b.problem - a.problem || b.impact - a.impact);
	const all = rank.map(r => r.item);
	return {
		all,
		problems: rank.filter(r => r.problem).map(r => r.item),
		reviews: all.filter(r => r.review_started || r.flagged || r.confirmed || r.review_interrupted || r.approved || r.rejected || r.incomplete),
		integrated: all.filter(r => r.integrated),
		recovered: rank.filter(r => r.problem && r.item.integrated).map(r => r.item),
	};
}

// Requests belong to one opening of one goal, even if the same goal ID
// exists in two projects or a slower response arrives after a reopen.
export async function openRecap(app, request = call, origin) {
	const state = app.recap = { loading: true, filter: 'all', limit: PAGE, origin };
	app.popover = undefined;
	app.schedule();
	try {
		const data = await request('goals/recap', { goal: app.id, through: app.goal.sequence }, app.project);
		if (state !== app.recap) return;
		state.groups = groupChanges(app, data.tickets);
		state.data = data;
		if (origin && state.groups[origin.changed]?.length) state.filter = origin.changed;
		else if (origin && data.tickets.length) state.changed = true;
		app.seenThrough = Math.max(app.seenThrough ?? 0, data.after);
	} catch (error) {
		if (state !== app.recap) return;
		state.error = error instanceof Locked ? t`Reopen the app to reconnect.` : t`Could not load the recap.`;
	}
	state.loading = false;
	app.schedule();
}

function close(app) {
	app.recap = undefined;
	app.schedule();
	app.afterDraw = () => document.getElementById('recap-open')?.focus({ preventScroll: true });
}

export async function markSeen(app, request = call) {
	const state = app.recap;
	if (!state?.data || state.saving || state.data.after >= state.data.through) return;
	state.saving = true;
	state.error = undefined;
	app.schedule();
	try {
		// A live update may already have moved goal.sequence past the snapshot.
		const { after } = await request('goals/recap_seen', { goal: app.id, through: state.data.through }, app.project);
		if (state !== app.recap) return;
		app.seenThrough = Math.max(app.seenThrough ?? 0, after);
		close(app);
		if (state.origin && app.goal.sequence <= after) app.showUnread(state.origin);
		app.report(t`Recap marked as read.`);
	} catch {
		if (state !== app.recap) return;
		state.saving = false;
		state.error = t`Could not confirm the read position. Try again.`;
		app.schedule();
	}
}

function filters(app, state) {
	const select = key => {
		state.filter = key;
		state.limit = PAGE;
		app.schedule();
	};
	return h('div.recap-filters', { role: 'group', 'aria-label': t`Filter tickets` },
		Object.entries(RECAP_FILTERS).map(([key, label]) => {
			const number = state.groups[key].length;
			if (key === 'recovered' && !number) return;
			return h('button', { type: 'button', key, 'data-change': key, disabled: !number, 'aria-pressed': String(state.filter === key),
				onclick: () => select(key) }, h('b', {}, digits(number)), label);
		}));
}

/** A rejection/incomplete review also counts as a failed attempt in the journal. */
export function history(item) {
	const interrupted = item.interrupted - item.review_interrupted;
	const failed = item.failures - item.rejected - item.incomplete;
	return [
		item.reassigned && t`Reassigned ×${item.reassigned}`,
		item.started && t`Work started ×${item.started}`,
		item.asked && t`Permission requested ×${item.asked}`,
		item.claimed && !item.checked && t`Submitted for checks ×${item.claimed}`,
		failed > 0 && t`Failed attempts ×${failed}`,
		interrupted > 0 && t`Interrupted ×${interrupted}`,
		item.checked && t`Checks passed ×${item.checked}`,
		item.review_started > item.approved + (item.flagged || 0) + item.incomplete + item.rejected + item.review_interrupted && t`Peer review started`,
		item.review_interrupted && t`Review interrupted ×${item.review_interrupted}`,
		item.rejected && t`Changes requested ×${item.rejected}`,
		item.incomplete && t`Incomplete reviews ×${item.incomplete}`,
		item.flagged && t`Held for inspection ×${item.flagged}`,
		item.confirmed && t`Confirmed by you ×${item.confirmed}`,
		item.approved && t`Review passed ×${item.approved}`,
		item.integrated && t`Integrated`,
	].filter(Boolean).join(' · ');
}

function line(app, item) {
	const index = app.indexOf(item.id);
	const row = app.rows[index];
	const disabled = !row || !isWanted(row);
	const inspect = () => {
		close(app);
		app.select(index);
		if (app.selected === index) app.afterDraw = () => document.querySelector('.drawer header button')?.focus();
	};
	const impact = graph(app).links[index]?.impact;
	const stage = row && standing(row);
	const peer = row?.review_by && (stage === 'working' || stage === 'waiting');
	const now = disabled ? STAGES.dropped : [
		peer ? doing(app, row) : agents(row.executor || app.goal.executor),
		!peer && STAGES[stage], impact && t`${digits(impact)} downstream`,
	].filter(Boolean).join(' · ');
	return h('li', { key: item.id },
		h('button', { type: 'button', 'data-recap-ticket': item.id, disabled, onclick: inspect },
			h('strong', {}, row?.title || item.id),
			h('span.dim', {}, history(item)),
			h('span.recap-current', {}, t`Now · ${now}`),
			!disabled && h('span.arrow', { 'aria-hidden': 'true' }, '↗')));
}

function rows(app, state) {
	const items = state.groups[state.filter];
	const more = Math.min(PAGE, items.length - state.limit);
	return [
		filters(app, state),
		h('ul', { key: state.filter }, items.slice(0, state.limit).map(item => line(app, item))),
		more > 0 && h('button', { type: 'button', onclick: () => {
			const first = state.limit;
			state.limit += PAGE;
			app.schedule();
			app.afterDraw = () => document.querySelectorAll('#recap li button')[first]?.focus();
		} }, t`Show ${more} more`),
	];
}

function range(data, fresh) {
	if (fresh && data.after >= data.through) return t`New activity`;
	if (data.after >= data.through) return t`You’re up to date.`;
	return data.after_at == null ? t`From the start through ${at(data.through_at)}`
		: t`Since your last read · ${at(data.after_at)} – ${at(data.through_at)}`;
}

export function recap(app) {
	const state = app.recap;
	const { data, loading, saving, error } = state;
	const unread = data && data.after < data.through;
	const fresh = data && app.goal.sequence > data.through;
	const need = app.needs[0];
	const showNeeds = () => {
		close(app);
		app.show(need.kind);
	};
	const dismiss = () => close(app);
	return h('dialog.recap', {
		id: 'recap', 'aria-labelledby': 'recap-title', 'data-after': data?.after, 'data-through': data?.through,
		ref: el => queueMicrotask(() => { if (el.isConnected) el.showModal(); }),
		oncancel: dismiss,
	},
	h('header', {},
		h('h2', { id: 'recap-title' }, t`Catch up`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: dismiss }, '×')),
	h('div.recap-body', { key: data ? data.through : 'loading' },
		h('p.dim', { role: 'status' }, loading ? t`Reading…` : data && range(data, fresh)),
		state.changed && h('p.dim', { role: 'status' },
			t`The selected activity changed. Showing all unread tickets.`),
		need && h('button.recap-action', { type: 'button', onclick: showNeeds },
			t`Needs you now · ${app.needs.length}`, h('span', {}, t`View requests`, ' →')),
		unread && (data.tickets.length ? rows(app, state) : h('p', {}, t`No new ticket activity in this period.`))),
	h('footer', {},
		error && h('p.bad', { role: 'alert' }, error),
		unread && h('p.dim', {}, t`Marks this whole recap as read across your devices. No requests are approved.`),
		h('div', {},
			(fresh || error && !data) && h('button', { id: 'recap-refresh', type: 'button', disabled: saving, onclick: () => openRecap(app, call, state.origin) },
				fresh ? t`Show newer activity` : t`Try again`),
			state.origin && !unread && !loading && h('button', { type: 'button', id: 'recap-others',
				onclick: () => { close(app); app.showUnread(state.origin); } }, t`Other unread goals`),
			unread && h('button.primary', { id: 'recap-seen', type: 'button', disabled: saving, onclick: () => markSeen(app) },
				state.origin && !fresh ? t`Mark as read and see other goals` : t`Mark as read`))));
}
