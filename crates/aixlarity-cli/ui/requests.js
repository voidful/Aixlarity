// A request can sit below the six initially visible rows. Navigation must
// preserve every checkbox, even when another agent asks the same question.
import { h } from './dom.js';
import { t } from './i18n.js';
import { serverNow } from './news.js';
import { ticketSearch } from './ticket-search.js';
import { agents, count, digits, duration, fold } from './words.js';

const PAGE = 20;
const isTicket = need => need.kind === 'approve' || need.kind === 'look';
const reason = item => item.context_blocked ? t`Handoff blocked` : item.review != null
	? t`Review needs your attention` : item.call != null ? t`Permission needed` : t`Check a failure`;

export function sameRequest(item, prior) {
	return !!prior && item.ticket === prior.ticket && item.since === prior.since
		&& item.call === prior.call && item.failure_seq === prior.failure_seq;
}

export function currentRequest(app, item) {
	return !app.guest && !!item && sameRequest(item, app.asks.get(item.ticket)?.item);
}

// Ticket names and event numbers are local to a goal. Two projects can
// even have identical journals, so a detached button needs both checks.
export function inGoal(app) {
	const { project, id } = app;
	return () => !app.guest && app.project === project && app.id === id;
}

// Snapshot identities and labels only. Details and commands are shown on
// the original card, never duplicated or treated as search instructions.
export function snapshot(app, within) {
	const items = [];
	if (app.guest) return items;
	for (const need of app.needs) {
		if (!isTicket(need)) continue;
		for (const item of need.items) {
			const { ticket, call, since, failure_seq, title, context_blocked, review, holds_up } = item;
			if (within && !within.has(ticket)) continue;
			const row = app.rows[app.indexOf(ticket)];
			const agent = agents(row?.executor || app.goal.executor);
			const label = [agent, row?.model].filter(Boolean).join(' · ');
			items.push({ ticket, call, since, failure_seq, title, context_blocked, review, holds_up, label });
		}
	}
	return items;
}

export function matching(items, query, oldest) {
	const words = fold(query).trim();
	const found = words ? items.filter(item =>
		fold([item.ticket, item.title, item.label, reason(item)].join(' ')).includes(words)) : [...items];
	return found.sort((a, b) => {
		const age = (a.since || Infinity) - (b.since || Infinity);
		const impact = b.holds_up - a.holds_up;
		return oldest ? age || impact : impact || age;
	});
}

function visit(app, item, here) {
	if (!here()) return;
	if (!currentRequest(app, item)) {
		app.report(t`The request changed. Check the current decisions before answering.`);
		return;
	}
	const back = app.requests;
	app.requests = undefined;
	const location = app.located = { ticket: item.ticket, call: item.call, failure_seq: item.failure_seq, since: item.since, back };
	app.schedule();
	// Focus a read-only row. Pressing Enter again or the approval shortcut
	// here must never submit a batch that the search did not select.
	app.afterDraw = () => {
		if (!here()) return;
		if (!currentRequest(app, item)) {
			app.report(t`The request changed. Check the current decisions before answering.`);
			return;
		}
		if (app.located !== location || app.requests) return;
		const row = document.querySelector('.side [data-located]');
		row?.focus({ preventScroll: true });
		row?.scrollIntoView({ block: 'center' });
	};
}

export function returnToRequests(app) {
	const previous = app.located?.back;
	const here = inGoal(app);
	if (previous) return h('button.link', { type: 'button', 'aria-haspopup': 'dialog', onclick: () => {
		if (!here() || previous !== app.located?.back) return;
		app.requests = previous;
		app.requests.returnTo = app.located.ticket;
		app.schedule();
	} }, t`Back to requests`);
}

function open(app, trigger, within) {
	app.requests = { trigger, within, items: snapshot(app, within), query: '', limit: PAGE };
	app.popover = undefined;
	app.schedule();
}

/** Only restrict the list of destinations, never the answer on the card. */
export function searchRequests(app, found) {
	if (app.guest || !found?.length || !app.asks.size) return;
	const ids = found.map(i => app.rows[i].id).filter(id => app.asks.has(id));
	if (!ids.length) return;
	const one = ids.length === 1 && app.asks.get(ids[0]).item;
	const here = inGoal(app);
	return h('button.find-request', {
		type: 'button', key: one ? one.ticket : 'matches', 'aria-haspopup': one ? undefined : 'dialog',
		onclick: event => one ? visit(app, one, here) : here() && open(app, event.currentTarget, new Set(ids)),
	}, one ? t`Go to request` : t`View requests · ${digits(ids.length)}`);
}

export function requestButton(app) {
	if (app.guest || app.asks.size < 2) return;
	const groups = app.needs.filter(isTicket).length;
	const here = inGoal(app);
	const summary = groups === 1 ? t`${count(app.asks.size, 'ticket')} in one group`
		: t`${count(app.asks.size, 'ticket')} in ${digits(groups)} groups`;
	return h('div.request-index', {},
		h('span.dim', {}, summary),
		h('button', { id: 'find-requests', type: 'button', 'aria-haspopup': 'dialog',
			onclick: event => here() && open(app, event.currentTarget) }, t`Find a request`));
}

export function requests(app) {
	const state = app.requests;
	const here = inGoal(app);
	const dismiss = () => {
		if (!here() || state !== app.requests) return;
		app.requests = undefined;
		app.schedule();
		app.afterDraw = () => (state.trigger.isConnected ? state.trigger : document.querySelector('.needs-title h2'))?.focus();
	};
	const change = query => {
		state.query = query;
		state.limit = PAGE;
		app.schedule();
	};
	const refresh = () => {
		state.items = snapshot(app, state.within);
		change(state.query);
		app.afterDraw = () => document.querySelector('#requests input')?.focus();
	};
	const items = matching(state.items, state.query, state.oldest);
	const now = serverNow(app);
	// A filtered request can disappear during a recheck, then return after
	// the user refreshes an empty list. Count new arrivals in that scope too.
	const total = state.within ? [...state.within].filter(id => app.asks.has(id)).length : app.asks.size;
	const changed = total !== state.items.length || state.items.some(item =>
		!currentRequest(app, item) || item.holds_up !== app.asks.get(item.ticket).item.holds_up);
	const sort = (oldest, label) => h('button', {
		type: 'button', 'aria-pressed': String(oldest === !!state.oldest),
		onclick: () => { state.oldest = oldest; change(state.query); },
	}, label);
	return h('dialog.recap.requests', {
		id: 'requests', 'aria-labelledby': 'requests-title', oncancel: dismiss,
		ref: el => queueMicrotask(() => {
			if (!el.isConnected) return;
			el.showModal();
			(el.querySelector('button[data-return]:enabled') || el.querySelector('input'))?.focus();
			state.returnTo = undefined;
		}),
	},
	h('header', {}, h('h2', { id: 'requests-title' }, t`Find a request`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: dismiss }, '×')),
	h('div.recap-body', {},
		h('p.dim', {}, state.within ? t`Showing matches from the ticket filter. Opening a request keeps your checkboxes as they are.`
			: t`Opening a request keeps your checkboxes as they are.`),
		h('div.request-sort', {}, sort(false, t`Most tickets waiting`), sort(true, t`Longest wait`)),
		ticketSearch({ label: t`Search requests`, placeholder: t`Title, ID, agent or reason`,
			value: state.query, found: items.length, total: state.items.length, change, target: 'li button:enabled' }),
		changed && h('p.dim', { role: 'status' }, t`Requests changed.`, ' ',
			h('button.link', { type: 'button', onclick: refresh }, t`Refresh requests`)),
		h('ul', {}, items.slice(0, state.limit).map(item => {
			const active = currentRequest(app, item);
			return h('li', { key: item.ticket },
				h('button', { type: 'button', disabled: !active, 'data-return': state.returnTo === item.ticket,
					onclick: () => state === app.requests && visit(app, item, here) },
					h('strong', {}, item.title),
					h('span.recap-id', {}, item.ticket, item.label && ' · ', item.label),
					h('span.dim', {}, active ? reason(item) : t`Request changed`,
						active && item.since > 0 && ' · ' + t`Waited ${duration(Math.max(0, now - item.since))}`,
						active && item.holds_up > 0 && ' · ' + t`Holds up ${count(item.holds_up, 'ticket')}`),
					active && h('span.arrow', { 'aria-hidden': 'true' }, '→')));
		})),
		items.length > state.limit && h('button', { type: 'button', onclick: () => {
			const first = state.limit;
			state.limit += PAGE;
			app.schedule();
			app.afterDraw = () => document.querySelectorAll('#requests li button')[first]?.focus();
		} }, t`Show ${Math.min(PAGE, items.length - state.limit)} more`)));
}
