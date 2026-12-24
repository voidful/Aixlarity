// What the user says about single tickets of a plan. People find several things
// while they read one, and a new plan takes half a minute. So remarks are collected
// and go to the planner together, as one wish.

import { h } from './dom.js';
import { t } from './i18n.js';
import { forServer } from './pictures.js';

/** The user reads it as well, so it has titles. The planner gets the names besides. */
export function wishOf(app, remarks) {
	const name = id => `“${titleOf(app, id)}”`;
	return remarks.map(({ tickets, text }) =>
		tickets.length > 0 ? `${tickets.map(name).join(', ')}: ${text}` : text).join('\n');
}

const titleOf = (app, id) => app.rows[app.indexOf(id)]?.title ?? id;

/** Ask for a new plan with everything that was said, `text` included. */
export async function sendRemarks(app, tickets, text, pictures = []) {
	const all = text ? [...app.remarks, { tickets, text, pictures }] : app.remarks;
	const about = [...new Set(all.flatMap(remark => remark.tickets))];
	const sent = await app.tell({ do: 'request', text: wishOf(app, all), about },
		{ pictures: forServer(all.flatMap(remark => remark.pictures ?? [])) });
	if (sent) {
		app.remarks = [];
	}
	return sent;
}

/** What was said about tickets that are gone has nothing to be about. */
export function forgetGone(app) {
	const isThere = id => app.indexOf(id) >= 0 && app.rows[app.indexOf(id)].stage !== 'dropped';
	app.remarks = app.remarks.filter(({ tickets }) => tickets.length === 0 || tickets.some(isThere));
}

export function listRemarks(app) {
	const without = remark => () => {
		app.remarks = app.remarks.filter(other => other !== remark);
		app.schedule();
	};
	return h('ul.words', {}, app.remarks.map((remark, i) => h('li', { key: i },
		h('span.dim', {}, remark.tickets.length > 0
			? remark.tickets.map(id => titleOf(app, id)).join(', ') : t`The whole plan`),
		h('p', {}, remark.text),
		remark.pictures?.map((picture, i) => h('img', { key: i, src: picture.url, alt: picture.name })),
		h('button.link', { type: 'button', onclick: without(remark) }, t`Remove`))));
}
