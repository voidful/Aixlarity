// The result stays still while the team works. Its version comes from the
// same snapshot as its contents, never from a later progress update.

import { instructionIssues } from './deliveries.js';
import { h } from './dom.js';
import { headline, lines, parse } from './diff.js';
import { editor } from './editor.js';
import { openExplanation } from './explain.js';
import { t } from './i18n.js';
import { count, digits } from './words.js';

function pane(data) {
	const files = parse(data.diff, data.file_index);
	const total = key => files.reduce((sum, file) => sum + file[key], 0);
	return {
		files, added: total('added'), removed: total('removed'), authors: data.authors ?? {},
		truncated: data.truncated, integrated: data.integrated, since: data.since, file: 0, query: '',
	};
}

export async function readResult(app, recent = false) {
	const { id, project, guest } = app;
	const since = recent && !guest ? app.preview?.revision : undefined;
	const trigger = document.activeElement;
	const fromCard = trigger?.closest?.('[data-result], .decision.accept, .result-update');
	const token = app.readingResult = {};
	app.resultFailed = false;
	app.schedule();
	const answer = await app.act('goals/diff', since ? { since } : {});
	if (app.readingResult !== token || app.id !== id || app.project !== project || app.guest !== guest) return;
	app.readingResult = undefined;
	if (app.view !== 'result') return;
	// A failed read is different from a successful, empty patch. Keep the
	// previous file and scroll position available if a refresh fails.
	if (!answer?.revision || typeof answer.diff !== 'string' ||
		(since && (answer.recent?.since !== since || typeof answer.recent.diff !== 'string'))) {
		app.resultFailed = true;
	} else {
		const changes = since && answer.recent.integrated > 0 ? pane(answer.recent) : undefined;
		app.preview = { revision: answer.revision, full: pane(answer), recent: changes, comparing: !!changes };
	}
	// Follow a deliberate keyboard action into the preview, without taking
	// focus away from someone who moved on while the patch was loading.
	if (fromCard) {
		app.afterDraw = () => {
			if (app.view !== 'result' || app.id !== id || app.project !== project || app.readingResult) return;
			if (document.activeElement !== trigger && document.activeElement !== document.body
				&& !document.activeElement?.matches('.side h2')) return;
			document.querySelector(app.resultFailed ? '.result-update button' : '.result header h2')?.focus();
		};
	}
	app.schedule();
}

export function outdated(app) {
	const view = app.preview;
	return !!view && (view.stale || view.revision !== app.goal.result_revision);
}

// A direct action from a finished goal refers to the version on the card.
// After a preview the user must return to the complete, current result.
// Never turn a comparison of two files into permission to send every file.
export function chosenRevision(app) {
	if (app.guest || app.sendingResult || app.readingResult || app.resultFailed || outdated(app)
		|| app.preview?.comparing || (!app.preview && app.view === 'result')) return;
	return app.preview?.revision || app.goal.result_revision;
}

export function resultNotice(app) {
	const view = app.preview;
	if (app.readingResult) return h('p.dim', { role: 'status' }, t`Reading…`);
	if (app.resultFailed) {
		return h('div.result-update', { role: 'alert' },
			h('span', {}, t`Could not load the latest result.`),
			h('button', { type: 'button', onclick: app.look }, t`Try again`));
	}
	if (!outdated(app)) return;
	const more = app.goal.counts.integrated - view.full.integrated;
	const compare = !app.guest && more > 0;
	return h('div.result-update', { role: 'status' },
		h('span', {}, more > 0
			? t`Integrated since this preview · ${count(more, 'ticket')}`
			: t`This preview and the current result are different.`),
		compare && h('button', { type: 'button', 'data-result': 'compare', onclick: () => app.look(true) },
			t`Review new changes`),
		h('button', { type: 'button', 'data-result': 'refresh', onclick: app.look }, t`Refresh the result`));
}

function scopes(app, view) {
	if (!view.recent) return;
	const scope = (recent, title, number) => h('button', {
		type: 'button', 'data-result': recent ? 'recent' : 'all',
		'aria-pressed': String(view.comparing === recent),
		onclick: () => {
			view.comparing = recent;
			app.schedule();
		},
	}, h('span', {}, title), ' ', h('b', {}, count(number, 'ticket')));
	return h('div.result-scopes', { role: 'group', 'aria-label': t`Compare results` },
		scope(true, t`New changes`, view.recent.integrated),
		scope(false, t`All changes`, view.full.integrated));
}

export function result(app) {
	const back = () => app.see(localStorage.getItem('aixlarity-view') ?? 'timeline');
	const view = app.preview;
	const leave = h('button', { key: 'back', type: 'button', onclick: back }, t`Back`);
	if (!view) {
		return h('div.result', { key: 'result' }, h('header', {}, leave, resultNotice(app)));
	}
	const current = view.comparing ? view.recent : view.full;
	const { files, added, removed, authors } = current;
	const file = files[current.file];
	const done = view.full.integrated === app.goal.counts.total;
	const show = index => () => {
		if (app.preview !== view || current !== (view.comparing ? view.recent : view.full)) return;
		current.file = index;
		current.source = undefined;
		app.schedule();
	};
	const query = current.query.trim().toLowerCase();
	const visible = files.map((file, i) => ({ file, i })).filter(({ file }) => file.name.toLowerCase().includes(query));
	const key = `${view.revision} ${view.comparing}`;
	return h('div.result', { key: 'result' },
		h('header', {},
			h('h2', { tabindex: -1 }, count(files.length, 'file')),
			added > 0 && h('span.plus', {}, `+${digits(added)}`),
			removed > 0 && h('span.minus', {}, `−${digits(removed)}`),
			!done && !outdated(app) && h('span.dim', {}, t`What is integrated so far`),
			instructionIssues(app),
			!outdated(app) && editor(app, file?.name),
			scopes(app, view), leave, resultNotice(app),
			current.truncated && !app.guest && h('p.truncated', { role: 'status' },
				t`This preview is shortened. For the full patch, run`, ' ',
				h('code', {}, diffCommand(app, current)))),
		h('nav', { key, 'aria-label': t`Changed files` },
			files.length > 1 && h('input', { type: 'search', placeholder: t`Filter changed files`, 'aria-label': t`Filter changed files`,
				value: current.query, oninput: event => {
					current.query = event.target.value;
					app.schedule();
				} }),
			!visible.length && files.length > 0 && h('p.dim', {}, t`No files match.`),
			visible.map(({ file, i }) =>
				h('button', { key: file.name, type: 'button', 'aria-current': i === current.file && 'true',
					class: i === current.file && 'on', onclick: show(i) }, headline(file)))),
		h('div.file-body', { key: key + ' ' + current.file, 'data-file': file?.name }, file
			? [h('p.result-file', { dir: 'auto' }, file.name),
				byTicket(app, authors[file.name], file, view), inspect(app, file, view, current)]
			: h('p.dim', {}, view.comparing ? t`These tickets left the files unchanged.` : t`Nothing changed.`)));
}

/** Why a file is the way it is stands in the tickets that changed it. */
function byTicket(app, authors, file, view) {
	const tickets = Array.isArray(authors) ? authors.filter(index => app.rows[index]) : [];
	const current = () => app.view === 'result' && app.preview === view && !app.form && view.revision &&
		chosenRevision(app) === view.revision && view.full.files[view.full.file] === file;
	return (tickets.length > 0 || current()) && h('p.authors', {},
		tickets.length > 0 && h('span.dim', {}, t`Changed by `),
		tickets.map((index, i) => [i > 0 && ', ', h('button.link', {
			key: index, type: 'button', onclick: () => app.select(index),
		}, app.rows[index].title)]),
		current() && h('button.link.file-evidence', {
			type: 'button', 'data-result': 'evidence', 'aria-haspopup': 'dialog',
			onclick: event => {
				if (current()) return openExplanation(app, undefined, undefined, event.currentTarget,
					{ query: file.name, exactFile: 'integrated', detail: true, preview: view });
			},
		}, t`Checks for this file`));
}

function diffCommand(app, current) {
	return `aixlarity goal diff ${app.id}${current.since ? ' --since ' + current.since : ''}`;
}

function inspect(app, file, view, current) {
	const patch = () => lines(file, !app.guest && !current.truncated && diffCommand(app, current));
	if (app.guest || ['deleted', 'binary'].includes(file.what)) return patch();
	const source = current.source;
	// A keyboard event can reach the previous file's tab before the next
	// paint. The current result, scope and file must all agree.
	const here = () => !app.guest && app.view === 'result' && app.preview === view
		&& (view.comparing ? view.recent : view.full) === current && current.files[current.file] === file;
	const open = async () => {
		if (!here() || current.source?.loading || outdated(app)) return;
		const loading = current.source = { loading: true };
		app.schedule();
		const answer = await app.act('goals/changed_text', { path: file.name, revision: view.revision, since: current.since });
		if (app.preview === view && current.files[current.file] === file && current.source === loading) {
			current.source = answer;
			if (answer?.stale) view.stale = true;
			app.schedule();
		}
	};
	const close = () => {
		if (!here()) return;
		current.source = undefined;
		app.schedule();
	};
	return [
		h('div.source-tabs', {},
			h('button', { type: 'button', 'aria-pressed': String(!source), onclick: close }, t`Changes`),
			// Native disabled would drop focus when a newer integration arrives.
			h('button', { type: 'button', 'aria-pressed': String(!!source),
				'aria-disabled': String(!!source?.loading || outdated(app)), onclick: open }, t`Full file`),
			source?.source && !app.goal.accepted && !outdated(app) && h('span.dim', {}, t`Choose a line number to draft a follow-up.`)),
		!source ? patch()
			: source.loading ? h('p.dim', {}, t`Reading…`)
				: source.stale ? patch()
					: source.source == null ? h('p.dim', {}, t`Open the result in your editor for binary files, links or files over 512 KiB.`)
						: sourceLines(app, file, source, () => here() && current.source === source),
	];
}

function sourceLines(app, file, source, visible) {
	// Only draft a location. Never send code or spend money on a navigation click.
	const draft = number => {
		if (!visible() || app.goal.accepted || outdated(app)) return;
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
			h('td.at', {}, app.goal.accepted || outdated(app) ? i + 1 : h('button.link', { type: 'button',
				'aria-label': t`Draft a follow-up for line ${i + 1}`, onclick: () => draft(i + 1) }, i + 1)),
			h('td', {}, line))))),
	text.length > limit && h('button', { type: 'button', onclick: () => {
		source.limit = limit + 500;
		app.schedule();
	} }, t`More lines`)];
}
