// This screen on another device: the user's phone, or somebody who may only look.
// What a guest may see is decided in the program, see `share.rs`. Here is only the way
// to a link.

import { call } from './api.js';
import { h } from './dom.js';
import { fromProgram, language, t } from './i18n.js';
import { qr } from './qr.js';
import { count } from './words.js';

export function share(app) {
	const { sharing } = app;
	const ask = async (method, params, more) => {
		app.sharing = { ...app.sharing, busy: true, problem: undefined };
		app.schedule();
		try {
			const answer = await call(method, params);
			app.sharing = { ...app.sharing, ...more, ...(answer.link && { link: answer.link }), state: answer, busy: false };
		} catch (error) {
			app.sharing = { ...app.sharing, busy: false, problem: error.message };
		}
		app.schedule();
	};
	if (!sharing) {
		ask('share/state');
	}
	const { state, problem } = sharing ?? {};
	return [
		h('h2', {}, t`On another device`),
		problem && h('p.warn', { key: 'problem', role: 'alert' }, fromProgram(problem)),
		!state ? !problem && h('p.dim', {}, t`Reading…`) : [
			state.address ? links(app, ask) : way(app, ask),
			messages(app, ask)],
	];
}

const send = (ask, method, name) => event => {
	event.preventDefault();
	ask(method, { address: new FormData(event.target).get(name), language });
};

/** How other devices get here is the user's choice, and has to be a safe one. */
function way(app, ask) {
	const command = `tailscale serve --bg ${location.port || 4767}`;
	return [
		h('p', {}, t`This screen is only for this computer. Another device needs an encrypted way here that only your own people can use. With Tailscale it is this command:`),
		h('p', {}, h('code', {}, command), ' ', copy(app, command)),
		h('form.limit', { onsubmit: send(ask, 'share/address', 'address') },
			h('label', {}, t`Its address `, h('input', { name: 'address', type: 'url', required: true, placeholder: 'https://…', spellcheck: 'false' })),
			h('button', { type: 'submit', disabled: app.sharing.busy }, t`Set`)),
	];
}

function links(app, ask) {
	const { state, link, isGuest, busy } = app.sharing;
	const make = isGuest => () => ask('share/link', { goal: app.id, guest: isGuest }, { isGuest });
	return [
		h('p.dim', {}, state.address, ' ', !state.is_codespace && h('button.link', {
			type: 'button', onclick: () => ask('share/address', { address: '' }, { link: undefined }),
		}, t`Another address`)),
		h('div.buttons', {},
			h('button', { type: 'button', disabled: busy, onclick: make(false) }, t`Link for my phone`),
			h('button', { type: 'button', disabled: busy, onclick: make(true) }, t`Link to look on`)),
		link && h('div.link', { key: link },
			picture(link),
			h('p.copied', {}, h('code', {}, link), copy(app, link)),
			h('p.dim', {}, isGuest
				? t`Whoever has this link sees this goal and the code in it, and can change nothing. It works until you end it, or Aixlarity ends.`
				: t`It works once, for ten minutes. That device can then do everything that you can do here, until Aixlarity ends.`)),
		state.guests > 0 && h('p', {}, h('button', {
			type: 'button', disabled: busy, onclick: () => ask('share/end', {}, { link: undefined }),
		}, t`End all links to look on`)),
	];
}

/** Drawn here, because a link like this must not go through anybody's service. */
function picture(link) {
	const rows = qr(link);
	if (!rows) {
		return null;
	}
	const size = rows.length + 8;
	const dark = rows.flatMap((row, y) => row.map((is, x) => is ? `M${x + 4} ${y + 4}h1v1h-1z` : '')).join('');
	const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}" shape-rendering="crispEdges"><path fill="#fff" d="M0 0h${size}v${size}H0z"/><path d="${dark}"/></svg>`;
	return h('img.qr', { src: `data:image/svg+xml,${encodeURIComponent(svg)}`, alt: t`The link, for the camera of a phone` });
}

function messages(app, ask) {
	const { state, busy } = app.sharing;
	return [
		h('h3', {}, t`A message when I am needed`),
		state.messages ? [
			h('p', {}, t`${state.messages} gets one when something has waited for a minute, and when everything is done. It does not say what it is about.`),
			h('button', { type: 'button', disabled: busy, onclick: () => ask('share/messages', { address: '' }) }, t`Send no more`),
		] : [
			h('p', {}, t`To your phone or your team, when something has waited for a minute. It takes an address of ntfy, Slack, Teams, Mattermost or Discord. Whoever runs that can read that you are needed, but not what for.`),
			h('form.limit', { onsubmit: send(ask, 'share/messages', 'messages') },
				h('label', {}, t`Address `, h('input', { name: 'messages', type: 'url', required: true, placeholder: 'https://ntfy.sh/…', spellcheck: 'false' })),
				h('button', { type: 'submit', disabled: busy }, t`Send one to try`)),
		],
	];
}

function copy(app, text) {
	const take = () => navigator.clipboard.writeText(text)
		.then(() => app.report(t`Copied.`), () => app.report(t`Select it and copy it yourself.`));
	return h('button', { type: 'button', onclick: take }, t`Copy`);
}

// ---- what a guest sees instead of the decisions ----

/** The goal is not read yet, was deleted, or the address was changed by hand. */
export function nothingToSee(app) {
	return h('main.start', {}, app.id && !app.problem ? h('p.dim', {}, t`Reading…`) : [
		h('h1', {}, t`This link shows one goal`),
		h('p', {}, t`Open the link that you were given once more.`)]);
}

export function looksOn(app) {
	const { goal } = app;
	const waits = goal.needs.length;
	return h('aside.side', { key: 'guest', 'aria-label': t`You look on` },
		h('h2', {}, t`You look on`),
		h('p', {}, t`Somebody shows you what their agents do. You can read everything here, and change nothing.`),
		waits > 0 && !goal.accepted && [
			h('h3', {}, t`Waits for them`),
			h('ul', {}, goal.needs.map(need => h('li', { key: `${need.kind} ${need.title}` }, need.kind === 'accept' ? t`The result, before it goes into their project` : fromProgram(need.title),
				need.items?.length > 1 && ` (${count(need.items.length, 'ticket')})`)))],
		goal.accepted && h('p', {}, t`The result is in their project.`),
		goal.counts.integrated > 0 && app.view !== 'result'
			&& h('div.buttons', {}, h('button', { type: 'button', onclick: app.look }, t`Look at the result`)));
}
