// Follow the scheduler's current waits. A downstream relationship in the
// plan can be useful context even when neither agent has to stop for it.
import { dispatchText } from './dispatch.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { isOpen } from './layout.js';
import { agents, digits, doing, reviewerName, standing, STAGES, STATES } from './words.js';

const PAGE = 12;
const labels = {
	prerequisite: t`Waiting to start`,
	check_dependency: t`Waiting to run checks`,
	overlap: t`Overlapping files`,
};

// Path labels describe what the previous ticket needs from the next one.
const links = {
	prerequisite: t`Starts after`,
	check_dependency: t`Checks depend on`,
	overlap: t`Overlapping files`,
};

function reason(row) {
	return row && isOpen(row) && !row.held && Object.hasOwn(labels, row.dispatch?.reason)
		? row.dispatch.reason : undefined;
}

const priority = row => {
	if (['asking', 'parked', 'held'].includes(standing(row))) return 0;
	if (['quota', 'budget'].includes(row.dispatch?.reason)) return 1;
	return 2;
};

/** A breadth-first walk keeps one shortest route to each root. Retain only
 * parent pointers, even for 5,000 tickets with many shared dependencies. */
export function traceWait(rows, start) {
	const seen = new Map([[start, { depth: 0 }]]);
	const queue = [start], roots = [];
	const parents = new Map(), degree = new Map();
	let incomplete = false;
	for (let cursor = 0; cursor < queue.length; cursor++) {
		const index = queue[cursor], row = rows[index];
		const why = reason(row);
		if (!why) {
			if (index !== start) roots.push(index);
			continue;
		}
		// "other" is one actual scope conflict. For dependencies the row
		// carries every edge, including alternatives to that first example.
		const candidates = why === 'overlap' ? [row.dispatch.other]
			: why === 'prerequisite' ? row.depends_on : row.relies_on;
		let linked = false;
		for (const next of candidates ?? []) {
			if (!Number.isInteger(next) || next === index || !rows[next]) {
				incomplete = true;
				continue;
			}
			if (!isOpen(rows[next])) continue;
			linked = true;
			if (!parents.has(next)) parents.set(next, []);
			parents.get(next).push(index);
			degree.set(index, (degree.get(index) ?? 0) + 1);
			if (seen.has(next)) continue;
			seen.set(next, { from: index, why, depth: seen.get(index).depth + 1 });
			queue.push(next);
		}
		if (!linked) incomplete = true;
	}
	// A conflict can form a cycle on just one branch. Peeling the leaves
	// distinguishes it from two valid routes to the same waiting ticket.
	const done = queue.filter(index => !degree.has(index));
	for (let i = 0; i < done.length; i++) {
		for (const parent of parents.get(done[i]) ?? []) {
			degree.set(parent, degree.get(parent) - 1);
			if (degree.get(parent) === 0) done.push(parent);
		}
	}
	roots.sort((a, b) => priority(rows[a]) - priority(rows[b]) || seen.get(a).depth - seen.get(b).depth);
	return { roots, seen, incomplete: incomplete || done.length !== queue.length };
}

export function waitPath(trace, root) {
	const path = [];
	for (let at = root; trace.seen.has(at); at = trace.seen.get(at).from) path.push(at);
	return path.reverse();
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
	if (row.held) return t`Release this ticket to put it back in the queue.`;
	switch (standing(row)) {
		case 'asking': return t`Review the exact request before deciding.`;
		case 'parked': return t`Check what failed before trying again.`;
		case 'working': return doing(app, row);
		case 'claimed': if (!row.dispatch) return t`Checks are running on this ticket.`; break;
		case 'verified': if (!row.dispatch) return t`Checks passed. Waiting for integration.`; break;
	}
	return row.dispatch ? dispatchText(app, row) : STAGES[standing(row)];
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

function route(app, trace, root) {
	const state = app.waits;
	const path = waitPath(trace, root);
	const offset = Math.min(state.offset, Math.floor((path.length - 1) / PAGE) * PAGE);
	const change = n => () => {
		state.offset = n;
		app.schedule();
		app.afterDraw = () => document.querySelector('.wait-path')?.focus();
	};
	return h('div.wait-path', { tabindex: -1, id: 'wait-path' },
		h('ol', { start: offset + 1 }, path.slice(offset, offset + PAGE).map(i => {
			const row = app.rows[i];
			const label = links[trace.seen.get(i).why];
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

function cause(app, trace, index) {
	const row = app.rows[index], state = app.waits;
	const open = state.expanded === row.id;
	const owner = row.review_by ? reviewerName(row.review_by) : [agents(row.dispatch?.executor || row.executor || app.goal.executor), row.model].filter(Boolean).join(' · ');
	const depth = trace.seen.get(index).depth;
	return h('section.wait-cause', { key: row.id, 'data-root': row.id },
		h('div.wait-meta', {},
			h('span', {}, h(`i.swatch.${standing(row)}`, {}), STAGES[standing(row)]),
			h('span.dim', {}, owner), h('code', {}, row.id)),
		h('h3', {}, row.title),
		h('p', {}, current(app, row)),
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
		open && route(app, trace, index));
}

export function waits(app) {
	const state = app.waits;
	const row = app.rows[state.index];
	const valid = row?.id === state.id && isOpen(row);
	const trace = state.trace ??= traceWait(app.rows, state.index);
	const waiting = valid && reason(row);
	const roots = waiting ? trace.roots : [];
	const count = roots.length;
	return h('dialog.waits', {
		key: 'waits', 'aria-labelledby': 'wait-title',
		ref: el => queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }),
		oncancel: () => close(app),
	},
	h('header', {},
		h('h2', { id: 'wait-title' }, t`Trace wait`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: () => close(app) }, '×')),
	h('div.wait-body', {},
		app.lost && h('p.bad', { role: 'alert' }, t`Disconnected. Showing the last known state.`),
		h('div.wait-target', {},
			h('span.dim', {}, labels[waiting] || t`Ticket`, ' · ', state.id),
			h('strong', {}, valid ? row.title : state.title),
			h('p', { role: 'status' }, !waiting ? t`This ticket is no longer waiting on another ticket.`
				: t`Sources of this wait · ${digits(count)}`),
			!waiting && valid && h('p.dim', {}, current(app, row))),
		waiting && !app.goal.running && h('p.dim', {}, [STATES[app.goal.state], t`Dispatch preview`].filter(Boolean).join(' · ')),
		waiting && trace.incomplete && h('p.bad', {}, t`Some links are unavailable. Check the latest ticket status.`),
		app.form && h('p.dim', {}, t`Save or cancel this first.`),
		count > 0 && h('p.dim', {}, t`One shortest path per source. Other conditions may still apply.`),
		roots.slice(0, state.limit).map(i => cause(app, trace, i)),
		count > state.limit && h('button', { type: 'button', onclick: () => {
			state.limit += PAGE;
			app.schedule();
		} }, t`Show ${digits(Math.min(count - state.limit, PAGE))} more`)));
}
