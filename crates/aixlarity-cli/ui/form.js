// A ticket as a form: one that is on the list, or a new one. What the user types
// stays in `app.form`, so that updates of the page several times a second do not
// touch it.

import { h } from './dom.js';
import { hasBegun, isOpen, isWanted } from './layout.js';

/** `index`: which ticket; none for a new one. */
export async function edit(app, index) {
	let base;
	if (index !== undefined) {
		const answer = await app.act('goals/specs', { tickets: [app.rows[index].id] });
		if (!answer) {
			return;
		}
		base = answer.specs[0];
	}
	// Whoever selects tickets and writes a new one most likely means: after these.
	const after = [...app.chosen].filter(i => isWanted(app.rows[i])).map(i => app.rows[i].id);
	const { write = [], network = [], budget_usd, timeout_seconds } = base?.mandate ?? {};
	app.form = {
		index, base,
		title: base?.title ?? '',
		instructions: base?.instructions ?? '',
		depends_on: base?.depends_on ?? (base ? [] : after),
		relies_on: base?.relies_on ?? [],
		promise: base?.promise ?? '',
		write: write.join('\n'),
		network: network.join('\n'),
		checks: base?.checks ?? [{ name: '', run: '' }],
		look_at: (base?.look_at ?? []).join('\n'),
		model: base?.model ?? '',
		usd: budget_usd ?? '',
		minutes: timeout_seconds ? timeout_seconds / 60 : '',
		problem: undefined,
	};
	app.popover = undefined;
	app.schedule();
	app.afterDraw = () => document.querySelector('.form [name=title]')?.focus();
}

/** Nothing else opens while something is typed here that is not saved. */
export function isUnsaved(app) {
	if (app.form) {
		app.form.problem = 'Save or cancel this first.';
		app.schedule();
	}
	return Boolean(app.form);
}

const lines = text => text.split('\n').map(line => line.trim()).filter(Boolean);

/** A short name for a new ticket, also used for its folder. */
export function nameFor(title, rows) {
	const words = title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'ticket';
	const taken = new Set(rows.map(row => row.id));
	let name = words;
	for (let n = 2; taken.has(name); n++) {
		name = `${words}-${n}`;
	}
	return name;
}

function specOf(app) {
	const { base, title, instructions, depends_on, relies_on, promise, write, network, checks, look_at, model, usd, minutes } = app.form;
	return {
		...base,
		id: base?.id ?? nameFor(title, app.rows),
		title: title.trim(),
		instructions: instructions.trim(),
		depends_on,
		relies_on,
		promise: promise.trim() || undefined,
		model: model || undefined,
		mandate: {
			...base?.mandate,
			write: lines(write),
			network: lines(network),
			budget_usd: Number(usd) || undefined,
			timeout_seconds: Math.round(Number(minutes) * 60) || undefined,
		},
		checks: checks.filter(check => check.run.trim())
			.map(check => ({ ...check, run: check.run.trim(), name: check.name.trim() || check.run.trim().slice(0, 40) })),
		look_at: lines(look_at),
	};
}

async function save(app, startOver) {
	const { form } = app;
	const spec = specOf(app);
	const answer = await app.tell({ do: 'edit', edit: form.base ? { change: [spec] } : { add: [spec] } });
	if (!answer) {
		// The reason belongs next to the button, not at the top of the page.
		form.problem = app.problem;
		app.problem = undefined;
		return;
	}
	if (startOver) {
		await app.tell({ do: 'retry', tickets: [spec.id], fresh: true });
	}
	app.form = undefined;
	app.expect = spec.id;
	app.read();
	app.schedule();
}

export function form(app) {
	const { form, rows } = app;
	const row = rows[form.index];
	const begun = row && isOpen(row) && hasBegun(row);
	const set = name => event => {
		form[name] = event.target.value;
		app.schedule();
	};
	const text = (name, label, more) => h('label', { key: name }, h('span', {}, label),
		h('textarea', { name, value: form[name], oninput: set(name), spellcheck: 'false', ...more }));
	const submit = event => {
		event.preventDefault();
		save(app, event.submitter?.name === 'over');
	};
	return h('form.drawer.form', { key: 'form', onsubmit: submit, 'aria-label': row ? 'Change a ticket' : 'New ticket' },
		h('div.fields', {},
			h('div.part-1', {},
				h('label', {}, h('span', {}, 'Title'),
					h('input', { name: 'title', required: true, value: form.title, oninput: set('title') })),
				text('instructions', 'What its agent is told', { required: true, spellcheck: 'true' })),
			h('div.part-2', {},
				text('write', 'May change: files or folders, one per line', { required: true, rows: 4, placeholder: 'src/search\ntests/search.test.js' }),
				after(app),
				text('promise', 'What others can count on before it is done', {
					rows: 2, spellcheck: 'true', placeholder: 'load(path) in src/store.js gives a list of recipes',
				}),
				text('network', 'May reach on the network: one host per line', { rows: 2, placeholder: 'nothing' })),
			h('div.part-3', {},
				checks(app),
				text('look_at', 'What no command can judge, one per line', { rows: 2, spellcheck: 'true', placeholder: 'Is the page easy to read on a phone?' }),
				models(app),
				limits(app, set))),
		h('footer', {},
			h('button.primary', { type: 'submit', name: 'save' }, row ? 'Save' : 'Add ticket'),
			begun && h('button', { type: 'submit', name: 'over', title: 'A new agent begins with the newest code' }, 'Save and start over'),
			h('button', { type: 'button', onclick: () => {
				app.form = undefined;
				app.schedule();
			} }, 'Cancel'),
			form.problem
				? h('p.bad', { role: 'alert' }, form.problem)
				: begun && h('p.dim', {}, 'Its agent reads the change and goes on with what it has. If it has to wait for another ticket now, it starts over.')));
}

/** A click in the picture while the form is open. */
export function waitFor(app, index) {
	const { form, rows } = app;
	const { id, suggested } = rows[index];
	if (index === form.index || suggested === 'add') {
		return;
	}
	const isThere = form.depends_on.includes(id) || form.relies_on.includes(id);
	without(form, id);
	if (!isThere) {
		form.depends_on = [...form.depends_on, id];
	}
	app.schedule();
}

function without(form, id) {
	for (const name of ['depends_on', 'relies_on']) {
		form[name] = form[name].filter(other => other !== id);
	}
}

/** The tickets it waits for. */
function after(app) {
	const { form, rows } = app;
	const known = new Map(rows.map(row => [row.id, row]));
	const others = rows.filter((row, index) => index !== form.index && isWanted(row)
		&& row.suggested !== 'add' && !form.depends_on.includes(row.id) && !form.relies_on.includes(row.id));
	/** `list`: where the ticket goes; none to forget it. */
	const move = (id, list) => {
		without(form, id);
		if (list) {
			form[list] = [...form[list], id];
		}
		app.schedule();
	};
	const chip = (id, list) => {
		const row = known.get(id);
		const early = list === 'relies_on';
		return h('li', { key: id }, row?.title ?? id,
			// Without a promise there is nothing to begin with.
			(early || row?.promises) && h('button.link', {
				type: 'button', 'aria-pressed': String(early),
				title: early ? 'It begins at once with what the other promises' : 'It begins when the other is integrated',
				onclick: () => move(id, early ? 'depends_on' : 'relies_on'),
			}, early ? 'does not wait' : 'waits'),
			h('button.close', {
				type: 'button', 'aria-label': `Not after ${row?.title ?? id}`, onclick: () => move(id),
			}, '×'));
	};
	const chosen = form.depends_on.length + form.relies_on.length;
	return h('fieldset', {},
		h('legend', {}, 'Starts after'),
		h('ul.chips', {}, form.depends_on.map(id => chip(id, 'depends_on')), form.relies_on.map(id => chip(id, 'relies_on'))),
		others.length > 0 && h('select', {
			'aria-label': 'Add a ticket it waits for', value: '',
			onchange: event => event.target.value && move(event.target.value, 'depends_on'),
		},
			h('option', { value: '' }, chosen > 0 ? 'and…' : 'nothing. Or click tickets above'),
			others.map(row => h('option', { key: row.id, value: row.id }, row.title))));
}

/** What proves that it is done. Without at least one, nobody could tell. */
function checks(app) {
	const { form } = app;
	const set = (at, change) => {
		form.checks = form.checks.map((check, i) => i === at ? { ...check, ...change } : check);
		app.schedule();
	};
	return h('fieldset', {},
		h('legend', {}, 'Done when these commands pass'),
		form.checks.map((check, i) => h('div.check', { key: i },
			h('input.mono', {
				value: check.run, placeholder: 'npm test', 'aria-label': 'Command', required: i === 0, spellcheck: 'false',
				oninput: event => set(i, { run: event.target.value }),
			}),
			form.checks.length > 1 && h('button.close', {
				type: 'button', 'aria-label': 'Remove this check',
				onclick: () => {
					form.checks = form.checks.filter((_, other) => other !== i);
					app.schedule();
				},
			}, '×'))),
		h('button.link', { type: 'button', onclick: () => {
			form.checks = [...form.checks, { name: '', run: '' }];
			app.schedule();
		} }, 'Add a command'));
}

function models(app) {
	const known = app.models();
	const { form, info } = app;
	return known.length > 0 && h('label', { key: 'model' }, h('span', {}, 'Model'),
		h('select', { value: form.model, onchange: event => {
			form.model = event.target.value;
			app.schedule();
		} },
			h('option', { value: '' }, `as the goal${info?.model ? ` (${info.model})` : ''}`),
			[...new Set([...known, form.model])].filter(Boolean).map(model => h('option', { key: model, value: model }, model))));
}

function limits(app, set) {
	const number = (name, label) => h('label', { key: name }, h('span', {}, label), h('input', {
		name, type: 'number', min: '0', step: 'any', placeholder: 'as the goal', value: String(app.form[name]), oninput: set(name),
	}));
	return h('div.limits', { key: 'limits' },
		app.goal.budget_usd !== null && number('usd', 'At most US$'),
		number('minutes', 'At most minutes'));
}
