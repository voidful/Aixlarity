// This screen on another device: the user's phone, or somebody who may only look.
// What a guest may see is decided in the program, see `share.rs`. Here is only the way
// to a link.

import { call } from './api.js';
import { h } from './dom.js';
import { fromProgram, language, t } from './i18n.js';
import { qr } from './qr.js';
import { count } from './words.js';

export function share(app, rpc = call) {
	if (app.guest) return;
	const { sharing, project, id } = app;
	const current = request => !app.guest && app.project === project && app.id === id && app.sharing === request;
	const ask = async (method, params = {}) => {
		if (!current(sharing) || sharing?.busy) return;
		// Never leave the previous code next to the choice of a different level of access.
		const pending = app.sharing = { ...sharing, busy: true, problem: undefined, notice: undefined };
		if (method !== 'share/messages') pending.link = undefined;
		app.schedule();
		try {
			const { link, ...state } = await rpc(method, params, project);
			// A new route gets a new object even if we returned to the same goal.
			if (!current(pending)) return;
			app.sharing = { ...pending, state, busy: false };
			if (method === 'share/link') Object.assign(app.sharing, { link, isGuest: params.guest });
		} catch (error) {
			if (!current(pending)) return;
			app.sharing = { ...pending, busy: false, problem: error.message };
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
			pairing(app, state),
			projectPairing(app),
			h('h3', {}, t`Share in a browser`),
			state.address ? links(app, ask) : way(app, ask),
			messages(app, ask)],
	];
}

// Never paste a project path or a relay URL from the page into a shell.
// The phone shows its own build's command. Only native prompts grant access, never the project page.
export function projectPairing(app) {
	if (app.guest || !app.project || !(app.workspace?.trusted || app.info?.trusted)) return;
	return h('details.project-pair', { key: 'project-pair' },
		h('summary', {}, t`Send goals from your phone · Pro preview`),
		h('p', {}, t`In the local preview, choose Devices → Link desktop → Allow requests on your phone. In Aixlarity Local on Mac, click Link phone in the title bar. For the terminal, run the command shown on the phone from this project folder.`),
		h('p', {}, h('code', {}, 'aixlarity mobile --allow-goals'), ' · ', t`Include the test relay address shown on the phone.`),
		h('p.dim', {}, t`Check the account, project and tools before allowing requests. Each request expires after 30 seconds. Only client quota or local models are used. Apply results on your computer.`));
}

/** Only the foreground CLI can pair. Never interpolate a folder, a title or a URL fragment
 * into a command. Use a complete, server-confirmed ID in the format of engine::new_id. */
function pairing(app, state) {
	const id = app.goal?.id;
	const known = typeof id === 'string' && id === app.id && /^[a-z0-9][a-z0-9-]{0,31}-[a-f0-9]{4}$/.test(id);
	const helper = '/Applications/Aixlarity.app/Contents/Helpers/aixlarity';
	const program = state.mac_app === 'system' ? helper : state.mac_app === 'home' ? '~' + helper : 'aixlarity';
	const guide = language === 'zh-Hant' ? '/many-agents/#mobile' : '/en/many-agents/#mobile';
	const command = known && `${program} mobile ${id}`;
	return h('section.mobile-pair', {},
		h('h3', {}, t`Mobile app · this goal only`),
		h('p', {}, t`Free shows basic progress for one desktop. Pro adds details and remote controls.`),
		command && [
			h('p', {}, t`Run this in a terminal in the project folder.`),
			h('div.pair-actions', {}, copy(app, 'pair', command, t`Copy pairing command`))],
		!command && h('p.dim', {}, t`Run aixlarity goal list in the project folder to check the full goal ID.`),
		h('p.dim', {}, t`In the app, choose Devices → Link desktop. Enter the pairing code in the terminal. Type yes only if both accounts match.`, ' ',
			h('a', { href: 'https://aixlarity.com' + guide, target: '_blank', rel: 'noopener noreferrer' }, t`Pairing guide ↗`)));
}

const send = (ask, method, name) => event => {
	event.preventDefault();
	ask(method, { address: new FormData(event.target).get(name), language });
};

/** How other devices get here is the user's choice, and has to be a safe one. */
function way(app, ask) {
	const command = `tailscale serve --bg ${location.port || 4767}`;
	return [
		h('p', {}, t`Use a private, encrypted connection to open this screen on another device. If you use Tailscale, run this command.`),
		h('p', {}, copy(app, 'tunnel', command)),
		h('form.limit', { onsubmit: send(ask, 'share/address', 'address') },
			h('label', {}, t`Its address `, h('input', { name: 'address', type: 'url', required: true, placeholder: 'https://…', spellcheck: 'false' })),
			h('button', { type: 'submit', disabled: app.sharing.busy }, t`Set`)),
	];
}

function links(app, ask) {
	const { state, link, isGuest, busy } = app.sharing;
	const make = guest => () => ask('share/link', { goal: app.id, guest });
	return [
		h('p.dim', {}, state.address, ' ', !state.is_codespace && h('button.link', {
			type: 'button', disabled: busy, onclick: () => ask('share/address', { address: '' }),
		}, t`Another address`)),
		h('p', {}, t`Use full control only on your own device. It can approve commands. Read-only access includes this goal’s code.`),
		h('div.buttons', {},
			h('button', { type: 'button', disabled: busy, onclick: make(false) }, t`Full control link`),
			h('button', { type: 'button', disabled: busy, onclick: make(true) }, t`Read-only link`)),
		link && h('div.link', { key: link, ref: reveal },
			h('strong', {}, isGuest ? t`Read-only link` : t`Full control link`),
			picture(link),
			h('p.copied', {}, copy(app, 'link', link)),
			h('p.dim', {}, isGuest
				? t`Whoever has this link sees this goal and the code in it, and can change nothing. It works until you end it, or Aixlarity ends.`
				: t`It works once, for ten minutes. That device can then do everything that you can do here, until Aixlarity ends.`)),
		state.guests > 0 && h('p', {}, h('button', {
			type: 'button', disabled: busy, onclick: () => ask('share/end'),
		}, t`Revoke all read-only links`)),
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

// A new QR or a copy error may be below both the popover and the page fold.
// Wait for the view to attach the element. Do not move the keyboard focus.
function reveal(element) {
	queueMicrotask(() => {
		if (!element.isConnected) return;
		const qr = element.querySelector('img.qr');
		(qr ?? element).scrollIntoView({ block: qr ? 'center' : 'nearest' });
	});
}

function copy(app, key, text, label = t`Copy`) {
	const { sharing } = app;
	const take = async event => {
		const button = event.currentTarget;
		let message;
		try {
			await navigator.clipboard.writeText(text);
			message = t`Copied.`;
		} catch {
			const selection = window.getSelection();
			if (!button.isConnected || app.sharing !== sharing) return;
			// Embedded browsers can lack a clipboard API. Select only the intended
			// code so the person can still use their browser's Copy command.
			selection?.selectAllChildren(button.parentElement.querySelector('code'));
			message = selection?.toString() === text ? t`Selected. Use Copy to finish.` : t`Select it and copy it yourself.`;
		}
		if (!button.isConnected || app.sharing !== sharing) return;
		const notice = sharing.notice = { key, message };
		app.schedule();
		setTimeout(() => {
			if (app.sharing === sharing && sharing.notice === notice) {
				sharing.notice = undefined;
				app.schedule();
			}
		}, 6000);
	};
	return [
		h('code', {}, text), ' ', h('button', { type: 'button', onclick: take }, label),
		sharing.notice?.key === key && h('span.copy-status', { role: 'status', ref: reveal }, sharing.notice.message),
	];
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
