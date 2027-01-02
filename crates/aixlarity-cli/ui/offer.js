// What stands between the user and a kind of agent: a program that is not there, a
// login, a key. The same where a goal begins and where a ticket gets another agent.

import { call } from './api.js';
import { h } from './dom.js';
import { fromProgram, t } from './i18n.js';
import { agents } from './words.js';
import { sourceFor } from './planning.js';

// Authentication checks can finish in a different order than people switch
// projects or billing sources. A stale response must never choose a payer.
export async function refresh(app, method = 'goals/executors', args = {}) {
	const check = app.checking = {};
	const funding = sourceFor(app);
	const { project, id } = app;
	app.schedule();
	try {
		const answer = await app.act(method, { ...args, funding });
		if (!answer || app.checking !== check || sourceFor(app) !== funding ||
			project !== app.project || id !== app.id || (answer.funding && answer.funding !== funding)) return false;
		Object.assign(app, {
			executors: answer.executors, keyRevision: answer.key_revision, keyUses: answer.key_uses,
			machine: answer.machine, inventory: answer.inventory,
			checkedAt: performance.now(), checkedWall: Date.now(), source: funding,
			// A readiness refresh cannot submit or discard an unsaved key.
			keying: method === 'goals/key' ? undefined : app.keying,
		});
		return true;
	} finally {
		if (app.checking === check) app.checking = undefined;
		app.schedule();
	}
}


/** Often enough that nobody wonders whether it still does something. */
const LOOK = 1000;

/** Let the maker's own program install the agent or sign the user in. */
async function help(app, id, what) {
	const mine = app.helping = { id, what, line: '' };
	const looking = setInterval(async () => {
		// Whatever is wrong with this is said by the call that does the work.
		const news = await call('goals/helping').catch(() => undefined);
		Object.assign(mine, news);
		app.schedule();
	}, LOOK);
	await refresh(app, 'goals/help', { executor: id });
	clearInterval(looking);
	if (app.helping === mine) {
		app.helping = undefined;
	}
	app.schedule();
}

function underWay(app, { what, line, address }) {
	return h('div.under-way', { key: 'under-way', role: 'status' },
		what === 'install' ? [
			h('p', {}, t`The installer of its maker is at work. This can take some minutes.`),
			h('p.mono.dim', { 'aria-hidden': 'true' }, line || '…'),
		] : h('p', {}, t`Sign in on the page that has opened in your browser. The login stays with the program of its maker, and Aixlarity does not see it. `,
			address && h('a', { href: address, target: '_blank', rel: 'noreferrer' }, t`Open the page yourself`)),
		h('button', { type: 'button', onclick: () => call('goals/help_stop').catch(() => {}) }, t`Stop`));
}

/** What keeps the agents of a kind from starting, and the way out of it. */
export function obstacle(app, { id, problem: { says, command, page, help: what } }, more) {
	const copy = () => navigator.clipboard.writeText(command)
		.then(() => app.report(t`Copied. Paste it into a terminal.`), () => app.report(t`Select the command and copy it yourself.`));
	const again = () => refresh(app);
	return h('div.obstacle', { key: 'problem' },
		h('p.warn', {}, fromProgram(says)),
		app.helping?.id === id ? underWay(app, app.helping) : [
			what && h('p', { key: 'help' }, h('button.primary', { type: 'button', onclick: () => help(app, id, what) },
				what === 'install' ? t`Install it` : t`Sign in`)),
			command && h('p', { key: 'command' }, what && h('span.dim', {}, t`This runs `), h('code', {}, command), ' ',
				h('button', { type: 'button', onclick: copy }, t`Copy`)),
		],
		h('p', {}, h('button', { type: 'button', onclick: again }, t`Look again`),
			page && [' ', h('a', { href: page, target: '_blank', rel: 'noreferrer' }, t`How to set it up`)]),
		more);
}

// Show an unverified reminder only beside the session key it belongs to.
// Keep labels out of the goal, local storage, agent context and analytics.
function reminder(app, id) {
	const use = app.keyUses?.[id];
	return use === 'work' ? t`Marked for work` : use === 'personal' ? t`Marked personal` : '';
}

function beginKey(app, id) {
	if (app.keying && app.keying.id !== id && app.keying.value) return;
	if (app.keying?.id !== id) app.keying = { id, value: '' };
	app.afterDraw = () => {
		const field = document.querySelector(`.key[data-agent="${id}"] input`);
		const panel = field?.closest('details.advanced');
		if (panel) panel.open = true;
		field?.focus({ preventScroll: true });
		field?.scrollIntoView({ block: 'center' });
	};
	app.schedule();
}

export function editingKey(app) {
	// A teammate may have been deselected. Keep Cancel reachable even
	// when its password field is no longer visible.
	return Boolean(app.keying);
}

export function billing(app, ids, edit = false) {
	if (app.guest) return;
	const { executors } = app;
	if (!executors) return h('p.dim', {}, t`Check the available tools again.`);
	const sources = [...new Set(ids.filter(Boolean))].map(id => {
		const offer = executors.find(a => a.id === id);
		const source = !offer || offer.problem ? t`Setup needed` :
			offer.has_key ? t`Entered for this session` : t`Configured in ${agents(id)}`;
		const label = offer?.key_from || (offer?.has_key || offer?.problem ? agents(id) : '');
		const text = [label, source, offer?.has_key && reminder(app, id)].filter(Boolean).join(' · ');
		return edit && offer?.key_from && !offer.problem
			? h('button.link', { type: 'button', 'data-key-for': id, disabled: app.checking || app.wish.submitting,
				title: t`Change the key for ${agents(id)}`, onclick: () => beginKey(app, id) }, text)
			: text;
	});
	return h('p.dim.billing-info', { id: 'billing-sources' },
		h('b', {}, t`Key source`), ' ', sources.map((source, i) => [i > 0 && ' / ', source]), ' · ',
		t`Check the billing account with your provider. Aixlarity cannot see it.`);
}

export function goalBilling(app) {
	const { goal } = app;
	if (goal.funding !== 'api' || app.guest) return;
	return billing(app, [goal.executor, ...goal.team ?? [], goal.reviewer?.executor, ...goal.quotas?.map(q => q.executor) ?? []]);
}

/** Nested in the request form. Enter in this field may only save a key. */
export function key(app, offer) {
	const { id, key_from: from, has_key: has } = offer;
	const paid = sourceFor(app) === 'api';
	const active = app.keying?.id === id;
	const pending = !active && !!app.keying?.value;
	const busy = !!app.checking || !!app.wish?.submitting;
	const { project, keyRevision } = app;
	const current = () => app.project === project && app.keyRevision === keyRevision &&
		!app.checking && !app.wish?.submitting && (!app.keying?.value || app.keying.id === id);
	const send = (key, use) => {
		if (!current()) return;
		return refresh(app, 'goals/key', {
			executor: id, key, key_revision: app.keyRevision, key_use: paid && key && use || undefined,
		});
	};
	const forget = has && h('button.link', { type: 'button', disabled: busy || pending, onclick: () => send(null) }, t`Forget the key`);
	if (!active && !offer.problem) {
		const edit = h('button.link', { type: 'button', disabled: busy || pending, onclick: () => beginKey(app, id) },
			has ? t`Change the key for ${agents(id)}` : t`Use an API key`);
		return h('p.dim', { key: 'key' }, has ? [
			t`${agents(id)} works with the API key that you gave. Only this program has it, and only until it ends. `,
			paid && reminder(app, id), ' ', edit, ' · ', forget,
		] : [edit, !paid && t` instead of the login on this computer`]);
	}
	const value = active ? app.keying.value : '';
	const use = active ? app.keying.use : '';
	const update = fields => {
		if (!current()) return;
		const draft = app.keying?.id === id ? app.keying : { id, value: '' };
		app.keying = { ...draft, ...fields };
		app.schedule();
	};
	const cancel = () => {
		if (app.keying?.id !== id || !current()) return;
		app.keying = undefined;
		app.schedule();
	};
	const save = () => {
		const draft = app.keying;
		if (draft?.id === id && draft.value.trim()) return send(draft.value.trim(), draft.use);
	};
	return h('div.key', { key: 'key', 'data-agent': id },
		h('label', {}, h('span', {}, t`API key from ${from}`), h('input', {
			type: 'password', value, autocomplete: 'off', spellcheck: 'false', disabled: busy || pending,
			oninput: event => update({ value: event.target.value }),
			onkeydown: event => {
				if (event.isComposing || event.keyCode === 229) return;
				if (event.key === 'Enter') {
					event.preventDefault();
					if (!event.repeat) save();
				} else if (event.key === 'Escape' && active) {
					event.preventDefault();
					cancel();
				}
			},
		})),
		paid && h('label', {}, h('span', {}, t`Key label (optional)`),
			h('select', { disabled: busy || pending, value: use || '',
				onchange: event => update({ use: event.target.value }) }, h('option', { value: '' }, t`No label`),
			h('option', { value: 'work' }, t`Work`), h('option', { value: 'personal' }, t`Personal`))),
		h('button', { type: 'button', disabled: busy || !value.trim(), onclick: save }, t`Use this key`),
		active && h('button', { type: 'button', disabled: busy, onclick: cancel }, t`Cancel`),
		h('p.dim', {}, t`It is kept in memory until Aixlarity ends, is written nowhere, and goes only to ${from}. What the agents use is charged to the account of this key. `, forget));
}
