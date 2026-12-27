// Inspired by DeskFleet's shared backlog. Only journal receipts can change a
// delivery label. A later message and an accepted result are separate facts.
import { call, Locked } from './api.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { isWanted } from './layout.js';
import { readable } from './pictures.js';
import { agents, digits, standing, STAGES } from './words.js';

const PAGE = 24;

export function deliveriesButton(app) {
	return app.goal.has_messages && h('button.recap-open', {
		id: 'deliveries-open', type: 'button', 'aria-haspopup': 'dialog', onclick: () => openDeliveries(app),
	}, t`Track instructions`);
}

export function openDeliveries(app, request = call) {
	if (app.guest || !app.goal) return;
	app.toast = app.popover = undefined;
	app.deliveries = { filter: 'all', limit: PAGE, search: '', request };
	return load(app, app.deliveries);
}

function close(app) {
	app.deliveries = undefined;
	app.schedule();
	app.afterDraw = () => (document.getElementById('deliveries-open') ?? document.getElementById('recap-open'))?.focus({ preventScroll: true });
}

// A live poll can race a selection, a withdrawal, a project switch or a
// second tab. Never substitute an older reply or silently choose another id.
async function load(app, state, note = state.note) {
	const { id, project } = app;
	const token = state.token = {};
	const current = () => app.deliveries === state && state.token === token && app.project === project && app.id === id && !app.guest;
	if (!current()) return;
	state.note = note;
	state.loading = true;
	state.error = undefined;
	const sequence = app.goal.sequence;
	app.schedule();
	try {
		const data = await state.request('goals/deliveries', { goal: id, note }, project);
		if (!current()) return;
		if (data.sequence < sequence || data.sequence < (state.data?.sequence ?? 0) ||
			(note && data.selected && note !== data.selected)) throw new Error();
		state.data = data;
		state.note ??= data.selected ?? undefined;
		if (!data.selected) state.confirm = false;
	} catch (error) {
		if (!current()) return;
		state.error = error instanceof Locked ? t`Reopen the app to reconnect.` : t`Could not refresh delivery status.`;
	}
	if (!current()) return;
	state.loading = false;
	app.schedule();
	if (!state.error && dataBehind(app, state)) refreshDeliveries(app);
}

const dataBehind = (app, state) => state.data && app.goal.sequence > state.data.sequence;

export function refreshDeliveries(app) {
	const state = app.deliveries;
	if (!state || state.loading || state.saving || state.timer || !dataBehind(app, state)) return;
	// Coalesce a burst of ticket events. The last response still has to
	// cover activity that happened while the request was in flight.
	state.timer = setTimeout(() => {
		state.timer = undefined;
		if (app.deliveries === state && !state.loading && !state.saving && dataBehind(app, state)) load(app, state);
	}, 350);
}

export function buckets(recipients) {
	const groups = { all: recipients, waiting: [], included: [], received: [], needs: [] };
	for (const item of recipients) {
		if (item.delivery === 'received') groups.received.push(item);
		else if (item.delivery === 'queued') {
			if (!item.closed) groups.waiting.push(item);
		} else groups.included.push(item);
		if (!item.closed && (item.needs_user || item.held || item.blocked)) groups.needs.push(item);
	}
	return groups;
}

function label(item) {
	if (item.delivery === 'received') return t`Delivered`;
	if (item.delivery === 'at_start') return t`Included at start`;
	if (item.delivery === 'sent') return t`Included in this turn`;
	if (item.closed) return t`Closed before delivery`;
	return t`Awaiting delivery`;
}

function recipient(app, item) {
	const index = app.indexOf(item.ticket);
	const row = app.rows[index];
	const disabled = !row || !isWanted(row);
	const inspect = () => {
		close(app);
		app.select(index);
		if (app.selected === index) app.afterDraw = () => document.querySelector('.drawer header button')?.focus();
	};
	const stage = item.blocked ? t`Handoff blocked` : item.held && !item.closed ? t`Work on hold` :
		item.needs_user ? t`Needs you` : row ? STAGES[standing(row)] : '';
	return h('li', { key: item.ticket }, h('button', {
		type: 'button', 'data-delivery-ticket': item.ticket, disabled, onclick: inspect,
	}, h('strong', {}, row?.title || item.ticket),
	h('span.dim', {}, [item.ticket, row && agents(row.executor || app.goal.executor), row?.model].filter(Boolean).join(' · ')),
	h('span', { class: item.blocked || item.needs_user ? 'delivery-attention' : 'recap-current' }, [label(item), stage].filter(Boolean).join(' · ')),
	!disabled && h('span.arrow', { 'aria-hidden': 'true' }, '↗')));
}

function receipt(app, state) {
	const { recipients, text } = state.data;
	const groups = buckets(recipients);
	const filters = { all: t`All tickets`, waiting: t`Awaiting delivery`, included: t`In the prompt`, received: t`Delivered`, needs: t`Needs you` };
	const search = state.search.trim().toLowerCase();
	const visible = groups[state.filter].filter(item => {
		if (!search) return true;
		const row = app.rows[app.indexOf(item.ticket)];
		return [item.ticket, row?.title, agents(row?.executor || app.goal.executor), row?.model].join(' ').toLowerCase().includes(search);
	});
	const select = filter => {
		state.filter = filter;
		state.limit = PAGE;
		app.schedule();
	};
	return [
		h('p.delivery-note', { dir: 'auto' }, readable(text)),
		h('div.recap-filters.delivery-filters', { role: 'group', 'aria-label': t`Delivery status` },
			Object.entries(filters).map(([key, title]) => h('button', { type: 'button', key, 'data-delivery-filter': key,
				'aria-pressed': String(state.filter === key), onclick: () => select(key),
			}, h('b', {}, digits(groups[key].length)), title))),
		h('p.dim', {}, t`In the prompt means the instruction was included at launch. Delivered means the agent showed activity after receiving it. Check the work to see whether it followed it.`),
		h('input', { type: 'search', value: state.search, placeholder: t`Find a ticket, agent or model`, 'aria-label': t`Find a ticket, agent or model`,
			oninput: e => { state.search = e.target.value; select(state.filter); } }),
		visible.length ? h('ul', {}, visible.slice(0, state.limit).map(item => recipient(app, item))) :
			h('p.dim', { role: 'status' }, t`No matching tickets.`),
		visible.length > state.limit && h('button', { type: 'button', onclick: () => { state.limit += PAGE; app.schedule(); } }, t`Show more`),
	];
}

async function withdraw(app, state, id) {
	if (app.deliveries !== state || state.saving || id !== state.data?.selected || id !== state.note || app.guest) return;
	state.saving = true;
	app.schedule();
	const result = await app.tell({ do: 'unsay', note: id });
	if (state !== app.deliveries) return;
	state.saving = state.confirm = false;
	if (result) {
		state.withdrawn = id;
		await load(app, state, id);
	} else {
		state.error = t`Check delivery status before trying to take this instruction back again.`;
		app.schedule();
	}
}

export function deliveries(app) {
	const state = app.deliveries;
	const { loading, error, data, saving, confirm } = state;
	const current = data?.selected && data.selected === state.note;
	const message = current && data.messages.find(note => note.id === state.note);
	const hasOther = data?.messages.length > 0;
	const choose = id => {
		Object.assign(state, { search: '', limit: PAGE, filter: 'all', confirm: false, withdrawn: undefined });
		load(app, state, id);
	};
	const closeIt = () => close(app);
	return h('dialog.recap.delivery', {
		id: 'deliveries', 'aria-labelledby': 'delivery-title', 'aria-busy': String(loading || Boolean(saving)),
		ref: el => queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }),
		oncancel: closeIt,
	}, h('header', {},
		h('h2', { id: 'delivery-title' }, t`Track instructions`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: closeIt }, '×')),
	h('div.recap-body', {},
		hasOther && h('label.direction-choice', {}, h('span.dim', {}, t`Instruction`),
			h('select', { disabled: saving, value: String(state.note ?? ''), onchange: e => choose(Number(e.target.value)) },
				!current && !data.messages.some(m => m.id === state.note) && h('option', { value: String(state.note ?? ''), disabled: true }, t`Choose an instruction`),
				data.messages.map(m => h('option', { key: m.id, value: String(m.id) }, '#', String(m.id), ' · ',
					m.everyone ? t`Everyone` : t`Selected tickets`, ' · ', readable(m.preview))))),
		!current && !error && h('p.dim', { role: 'status' }, loading ? t`Reading…` : state.withdrawn ? t`Instruction taken back. Actions already performed remain in place.` :
			state.note ? t`This instruction is no longer active.` : t`There are no active instructions.`),
		current && [
			message.everyone && h('p.dim', {}, t`This applies to everyone, including agents that start later.`),
			receipt(app, state),
		]),
	h('footer', {},
		error && h('p.bad', { role: 'alert' }, error),
		current && confirm && h('p', { role: 'status' }, t`Take this instruction back for all its recipients? Actions already performed will remain in place.`),
		h('div', {},
			current && !confirm && h('button', { type: 'button', disabled: saving || Boolean(error) || Boolean(app.goal.accepted), onclick: () => { state.confirm = true; app.schedule(); } }, t`Take back`),
			confirm && current && [
				h('button', { type: 'button', disabled: saving, onclick: () => { state.confirm = false; app.schedule(); } }, t`Cancel`),
				h('button.primary', { type: 'button', disabled: saving || Boolean(error) || Boolean(app.goal.accepted),
					onclick: () => withdraw(app, state, data.selected) }, t`Confirm withdrawal`),
			],
			(!confirm || error) && h('button', { type: 'button', disabled: loading || saving, onclick: () => load(app, state) }, t`Refresh status`))));
}
