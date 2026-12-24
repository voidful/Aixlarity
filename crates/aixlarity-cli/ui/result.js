// The whole result, file by file, before it goes into the project.

import { h } from './dom.js';
import { headline, lines, parse } from './diff.js';
import { editor } from './editor.js';
import { t } from './i18n.js';
import { count, digits } from './words.js';

export function result(app) {
	const back = () => app.see(localStorage.getItem('aixlarity-view') ?? 'timeline');
	if (app.patch === undefined) {
		return h('div.result', { key: 'result' }, h('p.dim', {}, t`Reading…`));
	}
	if (app.files_of !== app.patch) {
		app.files_of = app.patch;
		app.parsed = parse(app.patch);
		app.file = 0;
	}
	const files = app.parsed;
	const [added, removed] = ['added', 'removed'].map(key => files.reduce((sum, file) => sum + file[key], 0));
	const file = files[app.file];
	const done = app.goal.counts.integrated === app.goal.counts.total;
	const show = index => () => {
		app.file = index;
		app.schedule();
	};
	return h('div.result', { key: 'result' },
		h('header', {},
			h('h2', {}, count(files.length, 'file')),
			added > 0 && h('span.plus', {}, `+${digits(added)}`),
			removed > 0 && h('span.minus', {}, `−${digits(removed)}`),
			!done && h('span.dim', {}, t`What is integrated so far`),
			editor(app, file?.name),
			h('button', { type: 'button', onclick: back }, t`Back`)),
		h('nav', { 'aria-label': t`Changed files` }, files.map((file, i) =>
			h('button', { key: file.name, type: 'button', class: i === app.file && 'on', onclick: show(i) }, headline(file)))),
		h('div.file-body', { key: app.file }, file ? [authors(app, file), lines(file)] : h('p.dim', {}, t`Nothing changed.`)));
}

/** Why a file is the way it is stands in the tickets that changed it. */
function authors(app, file) {
	const tickets = (app.authors[file.name] ?? []).filter(index => app.rows[index]);
	return tickets.length > 0 && h('p.authors', {}, h('span.dim', {}, t`Changed by `),
		tickets.map((index, i) => [i > 0 && ', ', h('button.link', {
			key: index, type: 'button', onclick: () => app.select(index),
		}, app.rows[index].title)]));
}
