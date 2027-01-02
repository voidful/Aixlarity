// What the program tells this page several times a second, and what becomes of it.
//
// One rule: what agents do never moves what the user looks at. News change numbers,
// colors and places in the picture, but not the zoom, how far something is scrolled,
// what is open, or where the keyboard is. What is worth a look says so, and the user
// decides when (tests/news.test.js).

import { t } from './i18n.js';
import { isWanted } from './layout.js';
import { forgetGone } from './remarks.js';

// Ticket clocks belong to the computer doing the work. A phone can be
// several minutes ahead. Advance from receipt using the monotonic clock,
// then freeze at the last connection loss until a fresh snapshot arrives.
export function hostNow(clock) {
	if (!Number.isFinite(clock?.at)) return Date.now();
	if (!Number.isFinite(clock.received)) return clock.at;
	return clock.at + Math.max(0, Math.floor(performance.now() - clock.received));
}

export function serverNow({ scene, lost }) {
	return lost ?? hostNow(scene);
}

/** See `Update` in the program: only what is different, with its position. */
export function take(app, news) {
	const before = app.goal;
	app.goal = news.goal;
	takeRows(app, news);
	if (news.waits) app.waitSummary = news.waits;
	app.scene = { frame: news.frame ?? app.scene.frame, at: news.at, received: performance.now(), now: news.now, runs: news.runs };
	if (news.forecast) {
		app.forecast = { ...news.forecast, without: news.finish_without };
	}
	app.lately = news.news ?? app.lately;
	notice(app, before);
	keepChoice(app, news.rows);
}

// Slow dossier reads may span many live progress ticks. Only a change
// to this ticket's identity or evidence invalidates an in-flight read.
export function sameEvidence(a, b) {
	return !!a && !!b && a.id === b.id && a.version === b.version && a.stage === b.stage &&
		a.suggested === b.suggested && a.held === b.held;
}

function takeRows(app, { rows, clips, length }) {
	if (rows.length || length !== app.rows.length) {
		app.handoffs = undefined;
		if (app.waits) {
			app.waits.trace = app.waits.affected = undefined;
		}
	}
	for (const [index, row] of rows) {
		// Keep the drawer open, but never put evidence from an earlier
		// stage under a newer heading. Progress ticks keep their snapshot.
		if (app.dossier?.index === index && !sameEvidence(app.rows[index], row)) {
			app.dossier = undefined;
		}
		app.rows[index] = row;
		app.places.set(row.id, index);
		if (app.clips[index]) {
			app.clips[index].row = row;
		}
	}
	for (const [index, clip] of clips) {
		// The same object for as long as the ticket is there, see `place`.
		app.clips[index] = clip ? Object.assign(app.clips[index] ?? {},
			{ index, row: app.rows[index], beyond: false, stuck: false, cuts: [] }, clip) : undefined;
	}
	app.rows.length = app.clips.length = length;
	if (app.remarks.length > 0) {
		forgetGone(app);
	}
}

/** What is worth more than a new number somewhere. */
function notice(app, before) {
	const { request, refused, counts } = app.goal;
	const was = before?.request?.stage;
	if (request?.stage === 'failed' && was !== 'failed') {
		app.words.plan ||= request.text;
	}
	if (request?.stage === 'ready' && was === 'busy') {
		app.report(t`The suggested tickets are ready.`, t`Show`, () => app.show('suggestion'));
	}
	if (before && refused && refused[0] !== before.refused?.[0]) {
		app.problem = refused[1];
	}
	if (counts.working > 0 || request?.stage === 'busy') {
		app.message = undefined;
	}
}

/** Tickets can go while they are selected, and new ones come. */
function keepChoice(app, news) {
	const gone = [...app.chosen].filter(index => !app.rows[index] || !isWanted(app.rows[index]));
	gone.forEach(index => app.chosen.delete(index));
	if (gone.includes(app.selected)) {
		app.closeTicket();
	} else if (news.some(([index]) => index === app.selected)) {
		app.read();
	}
	// The user has just written this one and waits for it.
	const expected = app.expect === undefined ? -1 : app.indexOf(app.expect);
	if (expected >= 0) {
		app.expect = undefined;
		app.select(expected);
	}
}
