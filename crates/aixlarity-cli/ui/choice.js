// Who the user means. What can be done to one ticket can be done to many, so there
// is one selection, made in the picture, in the table or by a search. The desk
// below the picture acts on it.

import { isUnsaved } from './form.js';
import { t } from './i18n.js';
import { isOpen, isWanted } from './layout.js';
import { count } from './words.js';

const names = (app, indexes) => indexes.map(index => app.rows[index].id);
export const versionsOf = (app, indexes) => indexes.map(index => ({
	ticket: app.rows[index].id, seq: app.rows[index].version,
}));

async function submit(app, command) {
	const { project, id } = app;
	const answer = await app.tell(command);
	if (!answer || app.guest || app.id !== id || app.project !== project) return;
	if (!answer.receipt) return answer;
	for (const delay of [0, 200, 450, 950, 1600]) {
		if (delay) await new Promise(done => setTimeout(done, delay));
		if (app.guest || app.id !== id || app.project !== project) return;
		const status = await app.act('goals/change_recorded', { receipt: answer.receipt });
		if (!status || app.guest || app.id !== id || app.project !== project) return;
		if (status.recorded) return answer;
	}
	app.report(t`Change requested. Check the ticket list for the result.`);
}

export function restart(app, indexes) {
	return submit(app, { do: 'selected', action: 'restart', versions: versionsOf(app, indexes) });
}

/** Select these. `add`: and keep those that are selected already. */
export function choose(app, indexes, add = false) {
	setChoice(app, new Set(add ? [...app.chosen, ...indexes] : indexes));
}

export function toggle(app, index) {
	const chosen = new Set(app.chosen);
	if (!chosen.delete(index)) {
		chosen.add(index);
	}
	setChoice(app, chosen);
}

function setChoice(app, chosen) {
	if (isUnsaved(app)) {
		return;
	}
	if (chosen.size === 0 || app.chosen.size === 0) {
		// Words for a few tickets are something else than words for everyone.
		app.verb = undefined;
	}
	app.chosen = chosen;
	app.closeTicket();
	app.schedule();
}

/** Everything that is left to do, as far as it matches the search. */
export function chooseOpen(app, isMeant = () => true) {
	choose(app, app.rows.flatMap((row, index) =>
		isWanted(row) && isOpen(row) && app.matches(row) && isMeant(row) ? [index] : []));
}

/** Change what tickets say. The rows only know their titles, so ask for the rest. */
export async function change(app, indexes, how) {
	const { project, id } = app;
	const versions = versionsOf(app, indexes);
	const answer = await app.act('goals/specs', { tickets: names(app, indexes) });
	if (!answer || app.guest || app.project !== project || app.id !== id) return;
	return submit(app, { do: 'revise', versions, changes: answer.specs.map(how), restart: false });
}

export async function remove(app, indexes) {
	const { project, id } = app;
	const versions = versionsOf(app, indexes);
	const tickets = names(app, indexes);
	const answer = await app.act('goals/specs', { tickets });
	if (!answer || app.guest || app.project !== project || app.id !== id) return;
	if (await submit(app, { do: 'selected', action: 'remove', versions })) {
		choose(app, []);
		app.report(t`Removed ${count(tickets.length, 'ticket')}.`,
			t`Undo`, () => !app.guest && app.project === project && app.id === id &&
				app.tell({ do: 'edit', edit: { add: answer.specs } }));
	}
}

export function give(app, order, indexes, more) {
	return app.tell({ do: order, tickets: names(app, indexes), ...more });
}
