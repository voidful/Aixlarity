// One ticket, read from left to right: what it was told, what it did, what it
// changed, and what proves that it works. This is where the words are; the
// picture above does without them.

import { isGuest } from './api.js';
import { unsay } from './desk.js';
import { dispatchReason } from './dispatch.js';
import { h } from './dom.js';
import { explainButton } from './explain.js';
import { headline, lines, parse, partial } from './diff.js';
import { form } from './form.js';
import { fromProgram, t } from './i18n.js';
import { integrity } from './integrity.js';
import { hasBegun, isOpen } from './layout.js';
import { readable } from './pictures.js';
import { prose } from './prose.js';
import { waitButton } from './waits.js';
import { ACTS, agents, count, doing, money, reviewerName, stageLabel, standing } from './words.js';

const LONGEST = 400;

export function ticket(app) {
	if (app.form) {
		return form(app);
	}
	const row = app.rows[app.selected];
	const stands = standing(row);
	const known = app.dossier?.index === app.selected ? app.dossier : undefined;
	const facts = known && [
		known.data.ticket.attempt > 0 && t`try ${known.data.ticket.failures + 1} of ${known.data.ticket.tries}`,
		app.goal.funding !== 'client' && app.goal.budget_usd !== null && t`${money(row.spent_usd)} of ${money(known.data.ticket.budget_usd)}`,
		(app.goal.team?.length || row.executor) && agents(row.executor || app.goal.executor),
		row.model,
		row.id,
	].filter(Boolean).join(' · ');
	return h('section.drawer', { key: 'drawer', 'aria-label': row.title },
		h('header', {},
			h(`i.swatch.${stands}`, {}),
			h('h2', {}, row.title),
			h('span.dim', {}, (stands === 'claimed' && row.promised) || row.review_by ? sentence(doing(app, row)) : stageLabel(app, stands), facts && ` · ${facts}`),
			h('button', { type: 'button', onclick: app.unselect, title: t`Close (Esc)` }, t`Close`)),
		!known ? h('p.dim', {}, t`Reading…`)
			: hasBegun(row) ? h('div.columns', { key: app.selected },
				told(app, known.data, terms(app, known.data.spec)), did(known.data), changed(app, known), proof(app, known))
				// Nothing happened yet, so there is all the room for what is going to.
				: h('div.columns.few', { key: app.selected },
					told(app, known.data), known.data.suggested && would(known.data),
					column('terms', t`On these terms`, h('div.body', {}, terms(app, known.data.spec), toLookAt(known.data.spec)))));
}

const sentence = text => text[0].toUpperCase() + text.slice(1);

function column(name, title, ...content) {
	return h('section', { key: name, class: name, tabindex: name === 'proof' ? -1 : undefined }, h('h3', {}, title), ...content);
}

// ---- what it was told ----

function told(app, { spec, ticket }, more) {
	const { goal, rows, selected } = app;
	const isDone = !isOpen(rows[selected]);
	const forAll = new Set(ticket.guidance_ids ?? goal.guidance.map(note => note.id));
	const unread = new Set(ticket.notes.filter(note => !note.heard).map(note => note.id));
	const said = (title, notes, more) => notes.length > 0 && [
		h('h4', {}, title),
		// What an agent hears about a change is the whole ticket, which is above already.
		h('ul.said', {}, notes.map(note => h('li', { key: note.id }, note.about === 'change' ? t`You changed the ticket.` : readable(note.text),
			unread.has(note.id) && h('span.dim', {}, t` (not read yet)`), !isGuest() && more?.(note)))),
	];
	return column('told', t`Told`, h('div.body', {},
		rows[selected].suggested !== 'add' && explainButton(app, rows[selected].id),
		dispatchReason(app, rows[selected], true),
		waitButton(app, selected),
		ticket.reviewer && h('p.dim', {}, t`Peer reviewer: ${reviewerName(ticket.reviewer)}`),
		goal.executor === 'fake' && h('p.dim', {}, t`A script, because this agent is pretended:`),
		goal.executor === 'fake' ? h('p.script', {}, spec.instructions) : h('div.prose', {}, prose(spec.instructions)),
		said(t`From other agents`, ticket.notes.filter(note => note.about === 'news')),
		said(t`And later`, ticket.notes.filter(note => note.about !== 'news' && !forAll.has(note.id)),
			note => !isDone && note.about === 'work' && [' ', unsay(app, note)]),
		said(t`Like everyone`, goal.guidance.filter(note => forAll.has(note.id))),
		more));
}

/** What it would be told if the user says yes. */
function would({ suggested }) {
	return column('would', t`Suggested instead`, h('div.body', {},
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
		h('h4', {}, t`May change`), paths(write),
		unlock.length > 0 && [h('h4', {}, t`Even though it is protected`), paths(unlock)],
		network.length > 0 && [h('h4', {}, t`May reach`), paths(network)],
		others(t`After`, spec.depends_on),
		others(t`Counts on, without waiting`, spec.relies_on),
		spec.promise && [h('h4', {}, t`Promises to the others`), h('div.prose', {}, prose(spec.promise))],
		h('h4', {}, t`Done when these pass`),
		h('ul.paths', {}, spec.checks.map((check, i) => h('li', { key: i },
			check.name !== check.run && `${check.name}: `, h('code', {}, check.run)))),
		spec.checks.some(check => check.localhost) && h('p', { key: 'ports' },
			t`They may open ports on this computer, for a server that they start. Your programs that already use one stay out of reach.`),
	];
}

// ---- what it did ----

const STORY = {
	started: t`Started`, continued: t`Went on`, claimed: t`Said it was done`, asked: t`Asked you`,
	allowed: t`You allowed it`, refused: t`You refused`, interrupted: t`Was interrupted`,
	verified: t`Passed its own checks`, integrated: t`Integrated`, failed: t`Failed`, retried: t`You gave it another try`,
	revised_and_restarted: t`You changed the ticket and started over`,
	rechecked: t`You had it checked again`,
	review_flagged: t`Risk found, waiting for you`, review_confirmed: t`You confirmed this revision`,
	review_started: t`Peer review started`, review_approved: t`Reviewer approved`,
	review_rejected: t`Reviewer requested changes`, review_incomplete: t`Review needs your attention`,
	reopened: t`Went back to its agent, because you had something to say`, told: t`You said`, untold: t`You took back`,
	added: t`Added to the plan`,
	routed: t`Automatically reassigned to`, changed: t`You changed it`, removed: t`You removed it`, held: t`You put it on hold`, released: t`You let it go on`,
	first: t`You put it first`,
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
			: entry.what === 'started' && entry.attempt > 1 ? t`Started again, try ${entry.attempt}`
				: STORY[entry.what];
		return h('li', { key: i, class: entry.main ? `main ${entry.what}` : entry.act },
			h('time', {}, since(start, entry.at)),
			h('div', {}, h('b', {}, what), ' ', entry.text && (isSaid(entry)
				? h('div.prose', {}, prose(entry.text)) : h('span.text', {}, readable(entry.text)))));
	};
	const hidden = Math.max(0, all.length - LONGEST);
	return column('did', t`Did`, all.length === 0
		? h('p.dim', {}, t`Nothing yet.`)
		: h('ol', {},
			hidden > 0 && h('li.dim', {}, t`${hidden} earlier steps are not shown`),
			all.slice(hidden).map((entry, i) => line(entry, hidden + i))));
}

// ---- what it changed ----

function changed(app, { data, diff, file_index }) {
	const files = parse(diff, file_index);
	const command = !app.guest && `aixlarity goal ticket ${data.ticket.id} --goal ${app.id} --diff`;
	const { restored = [], ignored = [] } = data.ticket.evidence;
	const names = (title, list) => list.length > 0 && [
		h('h4', {}, title), h('ul.paths', {}, list.map(path => h('li', { key: path }, h('code', {}, path)))),
	];
	return column('changed', t`Changed${files.length ? ` ${count(files.length, 'file')}` : ''}`, h('div.body', {},
		files.length === 0 && h('p.dim', {}, t`Nothing yet.`),
		command && files.some(partial) && h('p.preview-note', { role: 'status' },
			data.ticket.pending_review ? t`Before deciding, review the full text diff with` : t`For the full text diff, run`,
			' ', h('code', {}, command)),
		files.map((file, i) => h('details', { key: file.name, open: i === 0 },
			h('summary', {}, headline(file)), lines(file))),
		names(t`Protected, put back`, restored),
		names(t`Ignored by git, not part of the result`, ignored)));
}

// ---- what proves it ----

//
// Studies found that people trust a row of green ticks more than it deserves, also
// when the result is wrong. So this begins with what is not proved, then comes what
// failed, and what passed is one quiet line that opens.

const isTogether = entry => entry.what === 'integrated';

function proof(app, { data: { story, spec, ticket }, binding }) {
	let tries = 0;
	const rounds = story.filter(entry => entry.checks?.length).map(entry => {
		const title = { verified: t`Alone`, integrated: t`Together with all others` }[entry.what];
		return { ...entry, title: title ?? t`Try ${++tries}` };
	}).reverse();
	const passed = rounds.some(entry => entry.what === 'verified');
	return column('proof', t`Proof`, h('div.body', {},
		ticket.context_blocked && ticket.last_failure && h('section.guard-stop', {},
			h('h4', {}, t`Handoff blocked`), h('p', {}, fromProgram(ticket.last_failure.detail)),
			h('p.dim', {}, t`The reply was withheld. Check the task before starting a new session.`)),
		integrity(app, ticket, binding),
		toLookAt(spec),
		ticket.approval && [h('h4', {}, t`Reviewer approved`), h('p', {}, ticket.approval)],
		rounds.length === 0
			? h('p.dim', { key: 'none' }, t`Not checked yet. ${count(spec.checks.length, 'check')} will run, first alone, then together with the work of all others.`)
			: passed && !rounds.some(isTogether)
				&& h('p.dim', { key: 'alone' }, t`Not checked together with the work of all others yet.`),
		rounds.map((entry, i) => round(entry, rounds.length - i))));
}

function round(entry, key) {
	const failed = entry.checks.filter(check => !check.passed);
	const passed = entry.checks.filter(check => check.passed);
	const took = check => check.known ? t`the same files as before, not run again` : `${check.seconds.toFixed(1)} s`;
	const output = check => h('pre', {}, check.output || t`No output.`);
	return h('div.round', { key },
		h('h4', {}, entry.title),
		failed.map(check => h('details.failed', { key: check.name, open: true },
			h('summary', {}, h('b', {}, t`Failed: `), check.name, h('span.dim', {}, ` ${took(check)}`)), output(check))),
		passed.length > 0 && h('details.passed', { key: 'passed' },
			h('summary', {}, passed.length === 1 ? t`Passed: ${passed[0].name}` : t`${count(passed.length, 'check')} passed`,
				passed.length === 1 && h('span.dim', {}, ` ${took(passed[0])}`)),
			passed.map(check => h('div', { key: check.name },
				passed.length > 1 && h('p', {}, check.name, h('span.dim', {}, ` ${took(check)}`)),
				!check.known && output(check)))));
}

/** What only a person can say. */
function toLookAt({ look_at = [] }) {
	return look_at.length > 0 && [
		h('h4', {}, t`No check can judge this, only you`),
		h('ul.look-at', {}, look_at.map((text, i) => h('li', { key: i }, text))),
	];
}

