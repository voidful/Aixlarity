// The keys, and what the user can set for this page: its language, and whether it
// calls them.

import { appearance, icon, wordmark } from './appearance.js';
import { feedbackUrl } from './api.js';
import { h } from './dom.js';
import { language, LANGUAGES, speakIn, t } from './i18n.js';
import { callMe, canCall, willCall } from './notify.js';
import { usageButton } from './usage-settings.js';

const command = /mac|iphone|ipad/i.test(globalThis.navigator?.platform ?? '') ? '⌘' : 'Ctrl ';

const KEYS = [
	[[t`Space`], t`To what waits for you next`],
	[['J', 'K'], t`Next or previous decision`],
	[['Y', 'N'], t`Yes or no, to the decision that has the frame`],
	[['T'], t`Write to the agents or to the planner`],
	[['/'], t`Find a ticket`],
	[['←', '↑', '↓', '→'], t`From ticket to ticket, Enter opens one`],
	[['X'], t`Select the ticket, or not`],
	[[`${command}A`], t`Select everything that is left to do`],
	[['Esc'], t`Close, or select nothing`],
	[['?'], t`This list`],
];

export function help(app) {
	return [
		h('h2', {}, t`Keys`),
		h('dl.keys', {}, app.overview && [h('dt', {}, h('kbd', {}, 'G')), h('dd', {}, t`Other goals`)], KEYS.map(([keys, does]) => [
			h('dt', {}, keys.map(key => h('kbd', {}, key))), h('dd', {}, does)])),
		h('p.dim', {}, t`With the mouse: drag over tickets or Shift-click them to select several.`),
		calling(app),
		h('div.preferences', {}, appearance(), languages(), usageButton(app)),
		feedback(app),
	];
}

/** A private choice on the official site. An unfinished task matters as
 * much as one the owner accepted. Never send a request just to show a link. */
export function feedback(app, afterTask = false) {
	if (app.guest) return;
	if (afterTask && (!app.goal || app.goal.running || app.goal.executor === 'fake' ||
		['draft', 'planning'].includes(app.goal.state))) return;
	return h('p.task-feedback', { key: 'feedback' },
		h('a', { href: feedbackUrl(language), target: '_blank', rel: 'noopener noreferrer',
			referrerpolicy: 'no-referrer' }, t`Share feedback about a task ↗`),
		h('span.dim', {}, t`Unfinished tasks are welcome. The form can prefill only the interface and build.`));
}

/** Also shown where nothing else is to do for the user, because that is when they leave. */
export function calling(app) {
	const turn = async on => {
		const willCall = await callMe(on);
		app.report(willCall ? t`You will be called when something waits for you, also when this page is in the background.`
			: on ? t`Your browser does not allow it. Its settings for this page can change that.` : t`You will not be called any more.`);
	};
	return canCall() && h('label.exactly', { key: 'calling' },
		h('input', { type: 'checkbox', checked: willCall(), onchange: event => turn(event.target.checked) }),
		h('span', {}, t`Call me when I am needed or everything is done`));
}

export function languages() {
	return h('p.languages', { key: 'languages' }, Object.entries(LANGUAGES).map(([id, name]) =>
		h('button.link', { key: id, type: 'button', lang: id, 'aria-pressed': String(id === language), disabled: id === language, onclick: () => speakIn(id) }, name)));
}

export function preferences(app) {
	return h('details.preferences-menu', { key: 'preferences' },
		h('summary', { title: t`Settings` }, icon('tune'), t`Settings`),
		h('div.preferences', {}, appearance(), languages(), usageButton(app)));
}

export function masthead(action, app) {
	return h('header.masthead', {}, wordmark(), h('div.preferences', {}, action, usageButton(app), appearance(), languages()));
}
