// What stands between the user and a kind of agent: a program that is not there, a
// login, a key. The same where a goal begins and where a ticket gets another agent.

import { call } from './api.js';
import { h } from './dom.js';
import { fromProgram, t } from './i18n.js';
import { agents } from './words.js';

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
	const answer = await app.act('goals/help', { executor: id });
	clearInterval(looking);
	if (app.helping === mine) {
		app.helping = undefined;
	}
	if (answer) {
		app.executors = answer.executors;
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
	const again = async () => {
		const answer = await app.act('goals/executors');
		if (answer) {
			app.executors = answer.executors;
			app.schedule();
		}
	};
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

/**
 * Who has no login for an agent, or does not want to use it here, can give it a key.
 * No `<form>`: this stands inside of one.
 */
export function key(app, offer) {
	const { id, key_from: from, has_key: has } = offer;
	const send = async key => {
		const answer = await app.act('goals/key', { executor: id, key });
		if (answer) {
			app.executors = answer.executors;
			app.keying = undefined;
			app.schedule();
		}
	};
	const forget = has && h('button.link', { type: 'button', onclick: () => send(null) }, t`Forget the key`);
	if (has && !offer.problem) {
		return h('p.dim', { key: 'key' }, t`${agents(id)} works with the API key that you gave. Only this program has it, and only until it ends. `, forget);
	}
	// A goal can have two key fields at once. Never copy a key between agents.
	if (app.keying?.id !== id && !offer.problem) {
		return h('p.dim', { key: 'key' }, h('button.link', { type: 'button', onclick: () => {
			app.keying = { id, value: '' };
			app.schedule();
			app.afterDraw = () => document.querySelector(`.key[data-agent=${id}] input`)?.focus();
		} }, t`Use an API key`), t` instead of the login on this computer`);
	}
	const value = app.keying?.id === id ? app.keying.value : '';
	const use = () => value.trim() && send(value.trim());
	return h('div.key', { key: 'key', 'data-agent': id },
		h('label', {}, h('span', {}, t`API key from ${from}`), h('input', {
			type: 'password', value, autocomplete: 'off', spellcheck: 'false',
			oninput: event => {
				app.keying = { id, value: event.target.value };
				app.schedule();
			},
			onkeydown: event => {
				if (event.key === 'Enter') {
					event.preventDefault();
					use();
				}
			},
		})),
		h('button', { type: 'button', disabled: !value.trim(), onclick: use }, t`Use this key`),
		h('p.dim', {}, t`It is kept in memory until Aixlarity ends, is written nowhere, and goes only to ${from}. What the agents use is charged to the account of this key. `, forget));
}
