// Follow the scheduler's current waits. A downstream relationship in the
// plan can be useful context even when neither agent has to stop for it.
import { dispatchText } from './dispatch.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { isOpen } from './layout.js';
import { agents, digits, doing, reviewerName, standing, stageLabel, STATES } from './words.js';
import { labels, pathToSource, reason, traceWait, waitingFor, waitPath } from './wait-graph.js';

const PAGE = 12;
// Path labels describe what the previous ticket needs from the next one.
const links = {
	prerequisite: t`Starts after`,
	check_dependency: t`Checks depend on`,
	overlap: t`Overlapping files`,
};

function total({ waiting, sources }) {
	return t`Waiting tickets · ${digits(waiting)}  /  Sources · ${digits(sources.length)}`;
}

function goalLabel(app) {
	return app.guest && app.goal.state === 'needs_you' ? t`Waits for an answer` : STATES[app.goal.state];
}

function preview(goal) {
	return !goal.running || ['draft', 'stopped', 'paused'].includes(goal.mode);
}

export function waitOverviewButton(app) {
	const summary = app.waitSummary;
	if (!summary?.waiting) return;
	return h('button.wait-overview', {
		type: 'button', 'aria-haspopup': 'dialog',
		onclick: event => {
			if (!app.waitSummary?.waiting) return;
			app.waits = { overview: true, opener: event.currentTarget, limit: PAGE };
			app.popover = undefined;
			app.schedule();
		},
	}, h('strong', {}, t`Wait overview`),
		preview(app.goal) && h('span.wait-preview', {}, t`Preview`),
		h('span.wait-count', {}, total(summary)),
		summary.shared > 0 && h('span', {}, t`Multiple sources · ${digits(summary.shared)}`),
		h('span.wait-chevron', { 'aria-hidden': 'true' }, '›'));
}

function more(app, count, field = 'limit') {
	const state = app.waits;
	const remaining = count - state[field];
	if (remaining <= 0) return;
	return h('button.wait-more', { type: 'button', onclick: () => {
		state[field] += PAGE;
		app.schedule();
	} }, t`Show ${digits(Math.min(remaining, PAGE))} more`);
}

export function waitButton(app, index) {
	const row = app.rows[index];
	if (!reason(row)) return;
	return h('button.wait-open', {
		type: 'button', 'aria-haspopup': 'dialog', 'aria-label': t`Trace the wait for ${row.title}`,
		onclick: event => {
			if (app.rows[index]?.id !== row.id) return;
			app.waits = { index, id: row.id, title: row.title, opener: event.currentTarget, limit: PAGE };
			app.popover = undefined;
			app.schedule();
		},
	}, t`Trace wait`, h('span', { 'aria-hidden': 'true' }, ' ↗'));
}

function close(app, index) {
	const state = app.waits;
	app.waits = undefined;
	if (index !== undefined) app.select(index);
	app.schedule();
	app.afterDraw = () => {
		const original = index === undefined && state.opener?.isConnected && state.opener;
		const fallback = document.querySelector('.drawer header button, .team-heading button');
		(original || (index !== undefined && document.querySelector('.drawer header button')) || fallback)?.focus({ preventScroll: true });
	};
}

function current(app, row) {
	if (row.held) return row.dispatch ? dispatchText(app, row) : stageLabel(app, 'held');
	if (app.guest && ['asking', 'parked'].includes(standing(row))) return t`Only the owner can respond to this request or retry the ticket.`;
	switch (standing(row)) {
		case 'asking': return t`Review the exact request before deciding.`;
		case 'parked': return t`Check what failed before trying again.`;
		case 'working': return doing(app, row);
		case 'claimed': if (!row.dispatch) return t`Checks are running on this ticket.`; break;
		case 'verified': if (!row.dispatch) return t`Checks passed. Waiting for integration.`; break;
	}
	return row.dispatch ? dispatchText(app, row) : stageLabel(app, standing(row));
}

function inspect(app, index, label) {
	const row = app.rows[index], state = app.waits;
	return h('button.wait-ticket', {
		type: 'button', 'data-ticket': row.id, disabled: Boolean(app.form),
		onclick: () => {
			// A row can disappear between the pointer press and the next frame.
			if (state === app.waits && app.rows[index]?.id === row.id && isOpen(app.rows[index])) close(app, index);
		},
	}, label, h('span', { 'aria-hidden': 'true' }, ' →'));
}

function route(app, path) {
	const state = app.waits;
	const offset = Math.min(state.offset, Math.floor((path.length - 1) / PAGE) * PAGE);
	const change = n => () => {
		state.offset = n;
		app.schedule();
		app.afterDraw = () => document.querySelector('.wait-path')?.focus();
	};
	return h('div.wait-path', { tabindex: -1, id: 'wait-path' },
		h('ol', { start: offset + 1 }, path.slice(offset, offset + PAGE).map((i, k) => {
			const row = app.rows[i];
			const label = links[reason(app.rows[path[offset + k - 1]])];
			return h('li', { key: row.id },
				label && h('span.dim', {}, label),
				inspect(app, i, row.title), h('code', {}, row.id));
		})),
		path.length > PAGE && h('div.wait-pages', {},
			h('button', { type: 'button', onclick: change(offset - PAGE), disabled: !offset }, t`Previous`),
			h('span', {}, t`${digits(offset + 1)}–${digits(Math.min(path.length, offset + PAGE))} of ${digits(path.length)}`),
			h('button', { type: 'button', onclick: change(offset + PAGE), disabled: offset + PAGE >= path.length }, t`Next`)));
}

// Reveal the new route without moving focus or scrolling the project behind
// this dialog. For a long chain, keep the toggle and the first steps in view.
function revealPath() {
	const body = document.querySelector('dialog.waits[open] .wait-body');
	const path = body?.querySelector('.wait-path');
	const toggle = body?.querySelector('.wait-route[aria-expanded=true]');
	if (!path || !toggle) return;
	const frame = body.getBoundingClientRect();
	const room = toggle.getBoundingClientRect().top - frame.top;
	const hidden = path.getBoundingClientRect().bottom - frame.bottom;
	if (hidden > 0) body.scrollTop += Math.min(hidden + 8, Math.max(0, room - 8));
}

function details(app, row) {
	const owner = row.review_by ? reviewerName(row.review_by) : [agents(row.dispatch?.executor || row.executor || app.goal.executor), row.model].filter(Boolean).join(' · ');
	return [
		h('div.wait-meta', {},
			h('span', {}, h(`i.swatch.${standing(row)}`, {}), stageLabel(app, standing(row))),
			h('span.dim', {}, owner), h('code', {}, row.id)),
		h('h3', {}, row.title),
		h('p', {}, current(app, row)),
	];
}

function cause(app, trace, index) {
	const row = app.rows[index], state = app.waits;
	const open = state.expanded === row.id;
	const depth = trace.seen.get(index).depth;
	return h('section.wait-cause', { key: row.id, 'data-root': row.id },
		details(app, row),
		h('div.wait-controls', {},
			inspect(app, index, t`Open ticket`),
			h('button.wait-route', {
				type: 'button', 'aria-expanded': String(open), 'aria-controls': open && 'wait-path',
				onclick: () => {
					state.expanded = open ? undefined : row.id;
					state.offset = 0;
					if (!open) app.afterDraw = revealPath;
					app.schedule();
				},
			}, open ? t`Hide path` : t`Show path · ${digits(depth + 1)} tickets`)),
		open && route(app, waitPath(trace, index)));
}

// A broad goal can have thousands of sources or waiters. Search the entire
// list, including the part not rendered yet. Never touch the Team filters.
function search(app, rows, child) {
	const state = app.waits;
	const key = child ? 'childQuery' : 'query';
	const label = child ? t`Find a waiting ticket` : t`Find a source ticket`;
	const value = state[key] ?? '';
	if (rows.length <= PAGE && !value) return [rows];
	const matches = entry => {
		const row = app.rows[child ? entry : app.indexOf(entry.ticket)];
		return row && (row.id + ' ' + row.title).toLowerCase().includes(query);
	};
	const query = value.trim().toLowerCase();
	const found = query ? rows.filter(matches) : rows;
	const change = text => {
		state[key] = text;
		state[child ? 'childLimit' : 'limit'] = PAGE;
		app.schedule();
	};
	const controls = h('div.wait-search', {},
		h('label', {}, label, h('span.dim', { role: 'status', 'aria-atomic': 'true' },
			digits(found.length), ' / ', digits(rows.length)),
			h('input', { type: 'text', role: 'searchbox', placeholder: t`Title or ID`, 'aria-label': label,
				autocomplete: 'off', spellcheck: 'false', autocapitalize: 'none', value,
				oninput: event => change(event.target.value),
				onkeydown: event => {
					if (event.isComposing || event.keyCode === 229) return;
					if (event.key === 'Escape' && value) {
						event.preventDefault();
						event.stopPropagation();
						change('');
					} else if (event.key === 'Enter' && found.length) {
						event.preventDefault();
						event.target.closest('.wait-search').parentElement
							.querySelector(child ? '.wait-route' : '.wait-expand')?.focus();
					}
				},
			})),
		value && h('button', { type: 'button', 'aria-label': t`Clear search`, onclick: event => {
			event.currentTarget.parentElement.querySelector('input').focus();
			change('');
		} }, '×'),
		!found.length && h('p.dim', {}, t`None found`));
	return [found, controls];
}

function affectedTickets(app, root) {
	const state = app.waits;
	const { via, order } = state.affected ??= waitingFor(app.rows, root);
	const shared = state.shared;
	const [found, controls] = search(app, order, true);
	return h('div.wait-children', { id: 'wait-children' }, controls,
		state.path && !via.has(app.indexOf(state.path)) && h('p.dim', { role: 'status' },
			t`The selected ticket no longer waits on this source.`),
		found.slice(0, state.childLimit).map(index => {
			const row = app.rows[index], open = state.path === row.id;
			return h('section.wait-child', { key: row.id, 'data-waiter': row.id },
				h('div.wait-controls', {},
					h('div', {},
						h('div.dim', {}, via.get(index) === root ? t`Direct wait` : t`Indirect wait`,
							shared.has(index) && [' · ', t`Also waiting on other sources`]),
						h('strong', {}, row.title), h('code', {}, row.id)),
					h('button.wait-route', {
						type: 'button', 'aria-expanded': String(open), 'aria-controls': open && 'wait-path',
						'aria-label': open ? t`Hide path for ${row.title}` : t`Show path for ${row.title}`,
						onclick: () => {
							if (app.waits !== state || app.rows[index]?.id !== row.id) return;
							state.path = open ? undefined : row.id;
							state.offset = 0;
							if (!open) app.afterDraw = revealPath;
							app.schedule();
						},
					}, open ? t`Hide path` : t`Show path`)),
				open && route(app, pathToSource(via, index)));
		}),
		more(app, found.length, 'childLimit'));
}

function source(app, item) {
	const index = app.indexOf(item.ticket), row = app.rows[index], state = app.waits;
	if (!row || !isOpen(row) || reason(row)) return;
	const open = state.expanded === row.id;
	return h('section.wait-cause', { key: row.id, 'data-root': row.id },
		details(app, row),
		h('div.wait-totals', {},
			h('strong', {}, t`Waiting · ${digits(item.waiting)}`),
			h('span', {}, t`Direct · ${digits(item.direct)}`),
			item.shared > 0 && h('span', {}, t`Also waiting on other sources · ${digits(item.shared)}`)),
		h('div.wait-controls', {},
			inspect(app, index, t`Open ticket`),
			h('button.wait-expand', {
				type: 'button', 'aria-expanded': String(open), 'aria-controls': open && 'wait-children',
				onclick: () => {
					if (app.waits !== state || app.rows[index]?.id !== row.id) return;
					state.expanded = open ? undefined : row.id;
					state.path = state.affected = undefined;
					state.childLimit = PAGE;
					state.childQuery = '';
					if (!open) app.afterDraw = () => document.querySelector('.wait-expand[aria-expanded=true]')?.scrollIntoView({ block: 'nearest' });
					app.schedule();
				},
			}, open ? t`Hide waiting tickets` : t`Show waiting tickets`)),
		open && affectedTickets(app, index));
}

function overview(app) {
	const state = app.waits, summary = app.waitSummary;
	if (!summary?.waiting) return h('p.wait-target', { role: 'status' }, t`No tickets are waiting on other tickets.`);
	if (state.last !== summary) {
		// Preserve the order during inspection. A newly urgent request should
		// never replace a different one underneath a finger or keyboard focus.
		const byId = new Map(summary.sources.map(s => [s.ticket, s]));
		const stillHere = (state.order ?? []).filter(id => byId.has(id));
		const old = new Set(stillHere);
		state.order = stillHere.concat([...byId.keys()].filter(id => !old.has(id)));
		state.sources = state.order.map(id => byId.get(id));
		state.shared = new Set(summary.shared_rows);
		state.last = summary;
	}
	const [found, controls] = search(app, state.sources, false);
	const removed = state.expanded && !state.order.includes(state.expanded);
	return [
		h('div.wait-target', { role: 'status' },
			h('span', {}, [goalLabel(app), preview(app.goal) ? t`Dispatch preview` : t`Whole goal`].filter(Boolean).join(' · ')),
			h('strong', {}, total(summary)),
			summary.shared > 0 && h('p', {}, t`Waiting on multiple sources · ${digits(summary.shared)}. Each ticket counts once in the total.`)),
		summary.unresolved > 0 && h('p.bad', {}, t`Incomplete paths · ${digits(summary.unresolved)}. Some tickets wait on each other or have missing links.`),
		summary.overlaps > 0 && h('p.dim', {}, t`Each file conflict shows one other ticket. More may overlap.`),
		removed && h('p.dim', { role: 'status' }, t`The selected ticket is no longer a wait source.`),
		summary.sources.length > 0 && h('p.dim', {}, t`Resolving one source may leave other conditions to meet.`),
		controls,
		found.slice(0, state.limit).map(s => source(app, s)),
		more(app, found.length),
	];
}

function single(app) {
	const state = app.waits;
	const row = app.rows[state.index];
	const valid = row?.id === state.id && isOpen(row);
	const trace = state.trace ??= traceWait(app.rows, state.index);
	const waiting = valid && reason(row);
	const roots = waiting ? trace.roots : [];
	const count = roots.length;
	return [
		h('div.wait-target', {},
			h('span.dim', {}, labels[waiting] || t`Ticket`, ' · ', state.id),
			h('strong', {}, valid ? row.title : state.title),
			h('p', { role: 'status' }, !waiting ? t`This ticket is no longer waiting on another ticket.`
				: t`Sources of this wait · ${digits(count)}`),
			!waiting && valid && h('p.dim', {}, current(app, row))),
		waiting && preview(app.goal) && h('p.dim', {}, [goalLabel(app), t`Dispatch preview`].filter(Boolean).join(' · ')),
		waiting && trace.incomplete && h('p.bad', {}, t`Some links are unavailable. Check the latest ticket status.`),
		count > 0 && h('p.dim', {}, t`One shortest path per source. Other conditions may still apply.`),
		roots.slice(0, state.limit).map(i => cause(app, trace, i)),
		more(app, count),
	];
}

export function waits(app) {
	return h('dialog.waits', {
		key: 'waits', 'aria-labelledby': 'wait-title',
		ref: el => queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }),
		oncancel: () => close(app),
	},
	h('header', {},
		h('h2', { id: 'wait-title' }, app.waits.overview ? t`Wait overview` : t`Trace wait`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: () => close(app) }, '×')),
	h('div.wait-body', {},
		app.lost && h('p.bad', { role: 'alert' }, t`Disconnected. Showing the last known state.`),
		app.form && h('p.dim', {}, t`Save or cancel this first.`),
		app.waits.overview ? overview(app) : single(app)));
}
