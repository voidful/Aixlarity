// One ticket, read from left to right: what it was told, what it did, what it
// changed, and what proves that it works. This is where the words are; the
// picture above does without them.

import { unsay } from './desk.js';
import { h } from './dom.js';
import { headline, lines, parse } from './diff.js';
import { form } from './form.js';
import { hasBegun, isOpen } from './layout.js';
import { prose } from './prose.js';
import { ACTS, count, doing, money, STAGES, standing } from './words.js';

const LONGEST = 400;

export function ticket(app) {
	if (app.form) {
		return form(app);
	}
	const row = app.rows[app.selected];
	const stands = standing(row);
	const known = app.dossier?.index === app.selected ? app.dossier : undefined;
	const facts = known && [
		known.data.ticket.attempt > 0 && `try ${known.data.ticket.failures + 1} of ${known.data.ticket.tries}`,
		app.goal.budget_usd !== null && `${money(row.spent_usd)} of ${money(known.data.ticket.budget_usd)}`,
		row.model,
		row.id,
	].filter(Boolean).join(' · ');
	return h('section.drawer', { key: 'drawer', 'aria-label': row.title },
		h('header', {},
			h(`i.swatch.${stands}`, {}),
			h('h2', {}, row.title),
			h('span.dim', {}, stands === 'claimed' && row.promised ? sentence(doing(app, row)) : STAGES[stands], facts && ` · ${facts}`),
			h('button', { type: 'button', onclick: app.unselect, title: 'Close (Esc)' }, 'Close')),
		!known ? h('p.dim', {}, 'Reading…')
			: hasBegun(row) ? h('div.columns', { key: app.selected },
				told(app, known.data, terms(app, known.data.spec)), did(known.data), changed(known), proof(known.data))
				// Nothing happened yet, so there is all the room for what is going to.
				: h('div.columns.few', { key: app.selected },
					told(app, known.data), known.data.suggested && would(known.data),
					column('terms', 'On these terms', h('div.body', {}, terms(app, known.data.spec), toLookAt(known.data.spec)))));
}

const sentence = text => text[0].toUpperCase() + text.slice(1);

function column(name, title, ...content) {
	return h('section', { key: name, class: name }, h('h3', {}, title), ...content);
}

// ---- what it was told ----

function told(app, { spec, ticket }, more) {
	const { goal, rows, selected } = app;
	const isDone = !isOpen(rows[selected]);
	const forAll = new Set(goal.guidance.map(note => note.id));
	const unread = new Set(ticket.notes.filter(note => !note.heard).map(note => note.id));
	const said = (title, notes, more) => notes.length > 0 && [
		h('h4', {}, title),
		// What an agent hears about a change is the whole ticket, which is above already.
		h('ul.said', {}, notes.map(note => h('li', { key: note.id }, note.about === 'change' ? 'You changed the ticket.' : note.text,
			unread.has(note.id) && h('span.dim', {}, ' (not read yet)'), more?.(note)))),
	];
	return column('told', 'Told', h('div.body', {},
		goal.executor === 'fake' && h('p.dim', {}, 'A script, because this agent is pretended:'),
		goal.executor === 'fake' ? h('p.script', {}, spec.instructions) : h('div.prose', {}, prose(spec.instructions)),
		said('From other agents', ticket.notes.filter(note => note.about === 'news')),
		said('And later', ticket.notes.filter(note => note.about !== 'news' && !forAll.has(note.id)),
			note => !isDone && note.about === 'work' && [' ', unsay(app, note)]),
		said('Like everyone', goal.guidance),
		more));
}

/** What it would be told if the user says yes. */
function would({ suggested }) {
	return column('would', 'Suggested instead', h('div.body', {},
		h('p', {}, h('b', {}, suggested.title)),
		h('div.prose', {}, prose(suggested.instructions))));
}

function terms(app, spec) {
	const { write, network = [], unlock = [] } = spec.mandate;
	const others = (title, names = []) => {
		const known = names.map(app.indexOf).filter(index => index >= 0);
		return known.length > 0 && [h('h4', {}, title), h('ul', {}, known.map(index =>
			h('li', { key: index }, h('button.link', { type: 'button', onclick: () => app.select(index) },
				h(`i.swatch.${standing(app.rows[index])}`, {}), app.rows[index].title))))];
	};
	const paths = list => h('ul.paths', {}, list.map(path => h('li', { key: path }, h('code', {}, path))));
	return [
		h('h4', {}, 'May change'), paths(write),
		unlock.length > 0 && [h('h4', {}, 'Even though it is protected'), paths(unlock)],
		network.length > 0 && [h('h4', {}, 'May reach'), paths(network)],
		others('After', spec.depends_on),
		others('Counts on, without waiting', spec.relies_on),
		spec.promise && [h('h4', {}, 'Promises to the others'), h('div.prose', {}, prose(spec.promise))],
		h('h4', {}, 'Done when these pass'),
		h('ul.paths', {}, spec.checks.map((check, i) => h('li', { key: i },
			check.name !== check.run && `${check.name}: `, h('code', {}, check.run)))),
	];
}

// ---- what it did ----

const STORY = {
	started: 'Started', continued: 'Went on', claimed: 'Said it was done', asked: 'Asked you',
	allowed: 'You allowed it', refused: 'You refused', interrupted: 'Was interrupted',
	verified: 'Passed its own checks', integrated: 'Integrated', failed: 'Failed', retried: 'You gave it another try',
	rechecked: 'You had it checked again',
	reopened: 'Went back to its agent, because you had something to say', told: 'You said', untold: 'You took back',
	added: 'Added to the plan',
	changed: 'You changed it', removed: 'You removed it', held: 'You put it on hold', released: 'You let it go on',
	first: 'You put it first',
};

/** `1:05` since an agent began. Nothing for what happened before. */
function since(start, at) {
	const seconds = Math.floor((at - start) / 1000);
	return seconds >= 0 && `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

const isSaid = ({ what, act }) => what === 'claimed' || act === 'say';

function did({ story, activities }) {
	const all = [
		...story.map(entry => ({ ...entry, main: true })),
		...activities.flat(),
	].sort((a, b) => a.at - b.at);
	const start = story.find(entry => entry.what === 'started')?.at;
	const line = (entry, i) => {
		const what = !entry.main ? ACTS[entry.act]
			: entry.what === 'started' && entry.attempt > 1 ? `Started again, try ${entry.attempt}`
				: STORY[entry.what];
		return h('li', { key: i, class: entry.main ? `main ${entry.what}` : entry.act },
			h('time', {}, since(start, entry.at)),
			h('div', {}, h('b', {}, what), ' ', entry.text && (isSaid(entry)
				? h('div.prose', {}, prose(entry.text)) : h('span.text', {}, entry.text))));
	};
	const hidden = Math.max(0, all.length - LONGEST);
	return column('did', 'Did', all.length === 0
		? h('p.dim', {}, 'Nothing yet.')
		: h('ol', {},
			hidden > 0 && h('li.dim', {}, `${hidden} earlier steps are not shown`),
			all.slice(hidden).map((entry, i) => line(entry, hidden + i))));
}

// ---- what it changed ----

function changed({ data, diff }) {
	const files = parse(diff);
	const { restored = [], ignored = [] } = data.ticket.evidence;
	const names = (title, list) => list.length > 0 && [
		h('h4', {}, title), h('ul.paths', {}, list.map(path => h('li', { key: path }, h('code', {}, path)))),
	];
	return column('changed', `Changed${files.length ? ` ${count(files.length, 'file')}` : ''}`, h('div.body', {},
		files.length === 0 && h('p.dim', {}, 'Nothing yet.'),
		files.map((file, i) => h('details', { key: file.name, open: i === 0 },
			h('summary', {}, headline(file)), lines(file))),
		names('Protected, put back', restored),
		names('Ignored by git, not part of the result', ignored)));
}

// ---- what proves it ----

//
// Studies found that people trust a row of green ticks more than it deserves, also
// when the result is wrong. So this begins with what is not proved, then comes what
// failed, and what passed is one quiet line that opens.

const isTogether = entry => entry.what === 'integrated';

function proof({ story, spec }) {
	let tries = 0;
	const rounds = story.filter(entry => entry.checks?.length).map(entry => {
		const title = { verified: 'Alone', integrated: 'Together with all others' }[entry.what];
		return { ...entry, title: title ?? `Try ${++tries}` };
	}).reverse();
	const passed = rounds.some(entry => entry.what === 'verified');
	return column('proof', 'Proof', h('div.body', {},
		toLookAt(spec),
		rounds.length === 0
			? h('p.dim', { key: 'none' }, `Not checked yet. ${count(spec.checks.length, 'check')} will run, first alone, then together with the work of all others.`)
			: passed && !rounds.some(isTogether)
				&& h('p.dim', { key: 'alone' }, 'Not checked together with the work of all others yet.'),
		rounds.map((entry, i) => round(entry, rounds.length - i))));
}

function round(entry, key) {
	const failed = entry.checks.filter(check => !check.passed);
	const passed = entry.checks.filter(check => check.passed);
	const took = check => check.known ? 'the same files as before, not run again' : `${check.seconds.toFixed(1)} s`;
	const output = check => h('pre', {}, check.output || 'No output.');
	return h('div.round', { key },
		h('h4', {}, entry.title),
		failed.map(check => h('details.failed', { key: check.name, open: true },
			h('summary', {}, h('b', {}, 'Failed: '), check.name, h('span.dim', {}, ` ${took(check)}`)), output(check))),
		passed.length > 0 && h('details.passed', { key: 'passed' },
			h('summary', {}, passed.length === 1 ? `Passed: ${passed[0].name}` : `${count(passed.length, 'check')} passed`,
				passed.length === 1 && h('span.dim', {}, ` ${took(passed[0])}`)),
			passed.map(check => h('div', { key: check.name },
				passed.length > 1 && h('p', {}, check.name, h('span.dim', {}, ` ${took(check)}`)),
				!check.known && output(check)))));
}

/** What only a person can say. */
function toLookAt({ look_at = [] }) {
	return look_at.length > 0 && [
		h('h4', {}, 'No check can judge this, only you'),
		h('ul.look-at', {}, look_at.map((text, i) => h('li', { key: i }, text))),
	];
}

