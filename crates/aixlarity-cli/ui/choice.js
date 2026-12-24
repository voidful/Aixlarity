// Who the user means. What can be done to one ticket can be done to many, so there
// is one selection, made in the picture, in the table or by a search. The desk
// below the picture acts on it.

import { isUnsaved } from './form.js';
import { t } from './i18n.js';
import { isOpen, isWanted } from './layout.js';
import { count } from './words.js';

const names = (app, indexes) => indexes.map(index => app.rows[index].id);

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
	const answer = await app.act('goals/specs', { tickets: names(app, indexes) });
	return answer && app.tell({ do: 'edit', edit: { change: answer.specs.map(how) } });
}

export async function remove(app, indexes) {
	const tickets = names(app, indexes);
	const answer = await app.act('goals/specs', { tickets });
	if (answer && await app.tell({ do: 'edit', edit: { remove: tickets } })) {
		choose(app, []);
		app.report(t`Removed ${count(tickets.length, 'ticket')}.`,
			t`Undo`, () => app.tell({ do: 'edit', edit: { add: answer.specs } }));
	}
}

export function give(app, order, indexes, more) {
	return app.tell({ do: order, tickets: names(app, indexes), ...more });
}
