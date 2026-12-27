// The whole result, file by file, before it goes into the project.

import { isGuest } from './api.js';
import { instructionIssues } from './deliveries.js';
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
		app.source = undefined;
		app.schedule();
	};
	const query = app.fileQuery.trim().toLowerCase();
	const visible = files.map((file, i) => ({ file, i })).filter(({ file }) => file.name.toLowerCase().includes(query));
	return h('div.result', { key: 'result' },
		h('header', {},
			h('h2', {}, count(files.length, 'file')),
			added > 0 && h('span.plus', {}, `+${digits(added)}`),
			removed > 0 && h('span.minus', {}, `−${digits(removed)}`),
			!done && h('span.dim', {}, t`What is integrated so far`),
			instructionIssues(app),
			editor(app, file?.name),
			h('button', { type: 'button', onclick: back }, t`Back`)),
		h('nav', { 'aria-label': t`Changed files` },
			files.length > 1 && h('input', { type: 'search', placeholder: t`Filter changed files`, 'aria-label': t`Filter changed files`,
				value: app.fileQuery, oninput: event => {
					app.fileQuery = event.target.value;
					app.schedule();
				} }),
			!visible.length && files.length > 0 && h('p.dim', {}, t`No files match.`),
			visible.map(({ file, i }) =>
				h('button', { key: file.name, type: 'button', class: i === app.file && 'on', onclick: show(i) }, headline(file)))),
		h('div.file-body', { key: app.file }, file ? [authors(app, file), inspect(app, file)] : h('p.dim', {}, t`Nothing changed.`)));
}

/** Why a file is the way it is stands in the tickets that changed it. */
function authors(app, file) {
	const tickets = (app.authors[file.name] ?? []).filter(index => app.rows[index]);
	return tickets.length > 0 && h('p.authors', {}, h('span.dim', {}, t`Changed by `),
		tickets.map((index, i) => [i > 0 && ', ', h('button.link', {
			key: index, type: 'button', onclick: () => app.select(index),
		}, app.rows[index].title)]));
}

/** Source always belongs to the same revision as the diff. An open result
 * must not move the line a person is looking at when another ticket lands. */
function inspect(app, file) {
	if (isGuest() || !app.revision || ['deleted', 'binary'].includes(file.what)) {
		return lines(file);
	}
	const source = app.source;
	const open = async () => {
		const view = app.source = { loading: true };
		const answer = await app.act('goals/changed_text', { path: file.name, revision: app.revision });
		if (app.source === view) {
			app.source = answer;
			app.schedule();
		}
	};
	const close = () => {
		app.source = undefined;
		app.schedule();
	};
	return [
		h('div.source-tabs', {},
			h('button', { type: 'button', 'aria-pressed': String(!source), onclick: close }, t`Changes`),
			h('button', { type: 'button', 'aria-pressed': String(!!source), disabled: source?.loading, onclick: open }, t`Full file`),
			source?.source && !app.goal.accepted && h('span.dim', {}, t`Choose a line number to draft a follow-up.`)),
		!source ? lines(file)
			: source.loading ? h('p.dim', {}, t`Reading…`)
				: source.stale ? h('button', { type: 'button', onclick: app.look }, t`New work was integrated. Refresh the result.`)
					: source.source == null ? h('p.dim', {}, t`Open the result in your editor for binary files, links or files over 512 KiB.`)
						: sourceLines(app, file, source),
	];
}

function sourceLines(app, file, source) {
	// Only draft a location. Never send code or spend money on a navigation click.
	const draft = number => {
		app.unselect();
		app.verb = 'plan';
		app.words.plan += (app.words.plan ? '\n' : '') + `${file.name}:${number} `;
		app.see(localStorage.getItem('aixlarity-view') ?? 'timeline');
		app.focusDesk();
	};
	const text = source.source.replace(/\n$/, '').split('\n');
	const limit = source.limit ?? 500;
	return [h('table.diff.source', {}, h('tbody', {}, text.slice(0, limit).map((line, i) =>
		h('tr', { key: i },
			h('td.at', {}, app.goal.accepted ? i + 1 : h('button.link', { type: 'button',
				'aria-label': t`Draft a follow-up for line ${i + 1}`, onclick: () => draft(i + 1) }, i + 1)),
			h('td', {}, line))))),
	text.length > limit && h('button', { type: 'button', onclick: () => {
		source.limit = limit + 500;
		app.schedule();
	} }, t`More lines`)];
}
