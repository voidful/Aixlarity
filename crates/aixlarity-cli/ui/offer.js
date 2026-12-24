// What stands between the user and a kind of agent: a program that is not there, a
// login, a key. The same where a goal begins and where a ticket gets another agent.

import { h } from './dom.js';
import { fromProgram, t } from './i18n.js';
import { agents } from './words.js';

/** What keeps the agents from starting, and the way out of it. */
export function obstacle(app, { says, command, page }, more) {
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
		command && h('p', {}, h('code', {}, command), ' ', h('button', { type: 'button', onclick: copy }, t`Copy`)),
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
	if (app.keying === undefined && !offer.problem) {
		return h('p.dim', { key: 'key' }, h('button.link', { type: 'button', onclick: () => {
			app.keying = '';
			app.schedule();
			app.afterDraw = () => document.querySelector('.key input')?.focus();
		} }, t`Use an API key`), t` instead of the login on this computer`);
	}
	const value = app.keying ?? '';
	const use = () => value.trim() && send(value.trim());
	return h('div.key', { key: 'key' },
		h('label', {}, h('span', {}, t`API key from ${from}`), h('input', {
			type: 'password', value, autocomplete: 'off', spellcheck: 'false',
			oninput: event => {
				app.keying = event.target.value;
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
