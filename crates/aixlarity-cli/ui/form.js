// A ticket as a form: one that is on the list, or a new one. What the user types
// stays in `app.form`, so that updates of the page several times a second do not
// touch it.

import { h } from './dom.js';
import { fromProgram, t } from './i18n.js';
import { hasBegun, isOpen, isWanted } from './layout.js';
import { key, obstacle } from './offer.js';
import { applyChoices, compare, comparison, fields } from './revision.js';
import { agents } from './words.js';

/** `index`: which ticket; none for a new one. */
export async function edit(app, index, followUp) {
	if (app.guest || app.form) return;
	let base, versions;
	if (index !== undefined) {
		const { id, project } = app;
		const answer = await app.act('goals/specs', { tickets: [app.rows[index].id] });
		if (!answer || app.form || app.guest || id !== app.id || project !== app.project) {
			return;
		}
		base = answer.specs[0];
		versions = answer.versions;
	}
	// Whoever selects tickets and writes a new one most likely means: after these.
	// For a correction, only the change the owner just inspected belongs here.
	const after = followUp ? [followUp.from.ticket] :
		[...app.chosen].filter(i => isWanted(app.rows[i])).map(i => app.rows[i].id);
	app.form = {
		...fields(base, after), index, base, versions, followUp,
		original: followUp?.from.ticket ?? app.rows[app.rows[index]?.follow_up_of]?.id,
		title: followUp ? t`Follow up on ${followUp.from.ticket}` : base?.title ?? '',
	};
	app.popover = undefined;
	app.schedule();
	app.afterDraw = () => document.querySelector('.form [name=title]')?.focus();
}

/** Nothing else opens while something is typed here that is not saved. */
export function isUnsaved(app) {
	if (app.form) {
		app.form.invalid = undefined;
		app.form.problem = t`Save or cancel this first.`;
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
	const { base, title, instructions, depends_on, relies_on, promise, write, network, checks, look_at, executor, model, usd, minutes } = app.form;
	return {
		...base,
		id: base?.id ?? app.form.followUp?.id ?? nameFor(title, app.rows),
		title: title.trim(),
		instructions: instructions.trim(),
		depends_on,
		relies_on,
		promise: promise.trim() || undefined,
		executor: executor || undefined,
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

// Only name a field when the server points at this draft. A demo path can
// itself contain a word like "network" or a ticket ID, so match whole values.
function problemField(spec, raw) {
	if (!raw) return;
	const reason = raw.replace(/^ticket '[a-z0-9._-]+': /, '');
	if (reason === 'needs a title and instructions') return spec.title ? 'instructions' : 'title';
	if (reason.startsWith('mandate.write ')) return 'write';
	if (spec.mandate.network.some(host => reason.startsWith(`'${host}' in mandate.network `))) return 'network';
	if (spec.mandate.write.some(path => reason.startsWith(`'${path}' `) || reason.startsWith(`it may change '${path}',`))) return 'write';
}

async function save(app, startOver) {
	const { form } = app;
	if (app.guest || form.saving || form.diff) return;
	if (form.stale) {
		form.saving = true;
		app.schedule();
		const current = await app.act('goals/specs', { tickets: [form.base.id] });
		if (app.form !== form || app.guest) return;
		form.saving = false;
		form.diff = current && compare(form, current);
		if (form.diff) app.afterDraw = () => document.querySelector('.revision h3')?.focus();
		else form.problem = t`Could not load this ticket. Your draft is still here.`;
		app.schedule();
		return;
	}
	const spec = specOf(app);
	// Keep the submitted edit stable until the server accepts or rejects it.
	form.saving = true;
	form.problem = form.invalid = undefined;
	app.schedule();
	let answer = form.receipt ? { receipt: form.receipt } : await app.tell(form.followUp
		? { do: 'follow_up', from: form.followUp.from, ticket: spec }
		: form.base ? { do: 'revise', versions: form.versions, changes: [spec], restart: startOver }
			: { do: 'edit', edit: { add: [spec] } });
	if (form !== app.form) return;
	// A busy goal can refuse this exact edit after a different window saves.
	// Check our receipt, never infer success from a title or a new attempt.
	if (answer?.receipt) {
		form.receipt = answer.receipt;
		for (const delay of [0, 200, 450, 950, 1600]) {
			if (delay) await new Promise(done => setTimeout(done, delay));
			if (form !== app.form) return;
			answer = await app.act('goals/change_recorded', { receipt: form.receipt });
			if (form !== app.form) return;
			if (!answer || answer.recorded) break;
		}
		if (answer ? !answer.recorded : !app.problem) {
			form.saving = false;
			form.problem = t`Save requested. Check the status before editing again.`;
			app.schedule();
			return;
		}
		form.receipt = undefined;
	}
	if (!answer) {
		form.saving = false;
		// The reason belongs next to the button, not at the top of the page.
		form.invalid = problemField(spec, app.problem);
		form.stale = form.base && app.problem === 'The ticket changed. Review it before saving.';
		form.problem = app.problem ? fromProgram(app.problem) : t`Check the ticket list before trying again.`;
		app.problem = undefined;
		if (form.invalid) app.afterDraw = () => {
			if (app.form !== form || !form.invalid) return;
			const field = document.querySelector('.form [aria-invalid=true]');
			field?.focus({ preventScroll: true });
			field?.scrollIntoView({ block: 'nearest' });
		};
		app.schedule();
		return;
	}
	app.form = undefined;
	if (form.followUp) {
		app.report(answer.queued ? t`Follow-up requested. Check the ticket list for its status.`
			: t`Follow-up saved on hold. Review it before releasing it.`);
	}
	// An idle goal can deliver its last update before the HTTP response.
	const existing = form.followUp ? app.indexOf(spec.id) : -1;
	if (existing >= 0 && isWanted(app.rows[existing])) app.select(existing);
	else app.expect = spec.id;
	app.read();
	app.schedule();
}

export function form(app) {
	const { form, rows } = app;
	const row = rows[form.index];
	const begun = row && isOpen(row) && hasBegun(row);
	if (form.diff) {
		const back = apply => {
			if (apply && !applyChoices(form, form.diff)) return;
			form.diff = undefined;
			app.afterDraw = () => document.querySelector('.form [name=title]')?.focus();
			app.schedule();
		};
		return h('section.drawer.form', { key: 'compare', 'aria-label': t`Compare with the latest ticket` },
			comparison(app),
			h('footer', {},
				h('button.primary', { disabled: form.diff.rows.some(row => !row.choice), onclick: () => back(true) }, t`Update draft`),
				h('button', { onclick: () => back(false) }, t`Back to draft`)));
	}
	const set = name => event => {
		form[name] = event.target.value;
		app.schedule();
	};
	const errorAt = name => form.invalid === name ?
		{ 'aria-invalid': 'true', 'aria-describedby': 'ticket-problem' } : {};
	const text = (name, label, more) => h('label', { key: name }, h('span', {}, label),
		h('textarea', { name, value: form[name], oninput: set(name), spellcheck: 'false', ...errorAt(name), ...more }));
	const submit = event => {
		event.preventDefault();
		return save(app, event.submitter?.name === 'over');
	};
	return h('form.drawer.form', {
		key: 'form', onsubmit: submit, 'aria-label': row ? t`Change a ticket` : t`New ticket`,
		'aria-busy': form.saving ? 'true' : undefined,
		oninput: () => {
			if (!form.problem || form.stale) return;
			form.problem = form.invalid = undefined;
			app.schedule();
		},
	},
		h('div.fields', { inert: Boolean(form.saving || form.receipt) },
			h('div.part-1', {},
				form.followUp && h('section.follow-up-source', {},
					h('strong', {}, t`Instruction ${form.followUp.from.note} · ${form.followUp.from.ticket}`),
					h('p', { dir: 'auto' }, form.followUp.text),
					h('p.dim', {}, form.followUp.everyone
						? t`This instruction applies to new tickets while it is active.`
						: t`This instruction is here for reference. It will not be sent to the new ticket.`),
					h('p.dim', {}, t`Describe the correction and set the permissions and checks for this ticket.`),
					h('p.dim', {}, t`Saving adds a ticket on hold and keeps your assessment unchanged.`)),
				h('label', {}, h('span', {}, t`Title`),
					h('input', { name: 'title', required: true, value: form.title, oninput: set('title'), ...errorAt('title') })),
				text('instructions', t`What its agent is told`, { required: true, spellcheck: 'true' })),
			h('div.part-2', {},
				text('write', t`May change: files or folders, one per line`, { required: true, rows: 4, placeholder: 'src/search\ntests/search.test.js' }),
				after(app),
				text('promise', t`What others can count on before it is done`, {
					rows: 2, spellcheck: 'true', placeholder: t`load(path) in src/store.js gives a list of recipes`,
				}),
				text('network', t`May reach on the network: one host per line`, { rows: 2, placeholder: t`nothing` })),
			h('div.part-3', {},
				checks(app),
				text('look_at', t`What no command can judge, one per line`, { rows: 2, spellcheck: 'true', placeholder: t`Is the page easy to read on a phone?` }),
				who(app),
				models(app),
				limits(app, set))),
		h('footer', {},
			h('button.primary', { type: 'submit', name: 'save', disabled: form.saving || (form.stale && (!row || !isOpen(row))), formnovalidate: form.stale },
				form.stale ? t`Compare versions` : form.receipt ? t`Check save status` : form.followUp ? t`Save on hold` : row ? t`Save` : t`Add ticket`),
			begun && !form.stale && !form.receipt && h('button', { type: 'submit', name: 'over', disabled: form.saving, title: t`A new agent begins with the newest code` }, t`Save and start over`),
			h('button', { type: 'button', disabled: form.saving, onclick: () => {
				app.form = undefined;
				app.schedule();
			} }, form.receipt ? t`Close` : t`Cancel`),
			form.stale && (!row || !isOpen(row))
				? h('p.bad', { role: 'alert' }, t`This ticket has closed. Copy your draft before leaving.`)
				: form.problem
				? h('p.bad', { role: 'alert', id: 'ticket-problem', tabindex: 0 }, form.problem)
				: begun && app.goal.reviewer && (form.base.model ?? '') !== form.model
					? h('p.dim', {}, t`Changing the model starts the ticket over so it cannot review its own work.`)
					: begun && h('p.dim', {}, t`Its agent reads the change and goes on with what it has. If it has to wait for another ticket now, it starts over.`)));
}

/** A click in the picture while the form is open. */
export function waitFor(app, index) {
	const { form, rows } = app;
	if (form.saving || form.receipt || form.diff) return;
	const { id, suggested } = rows[index];
	if (index === form.index || suggested === 'add' || form.original === id) {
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
		if (form.original === id) return h('li', { key: id }, t`Original ticket · ${id}`);
		const early = list === 'relies_on';
		return h('li', { key: id }, row?.title ?? id,
			// Without a promise there is nothing to begin with.
			(early || row?.promises) && h('button.link', {
				type: 'button', 'aria-pressed': String(early),
				title: early ? t`It begins at once with what the other promises` : t`It begins when the other is integrated`,
				onclick: () => move(id, early ? 'depends_on' : 'relies_on'),
			}, early ? t`does not wait` : t`waits`),
			h('button.close', {
				type: 'button', 'aria-label': t`Not after ${row?.title ?? id}`, onclick: () => move(id),
			}, '×'));
	};
	const chosen = form.depends_on.length + form.relies_on.length;
	return h('fieldset', {},
		h('legend', {}, t`Starts after`),
		h('ul.chips', {}, form.depends_on.map(id => chip(id, 'depends_on')), form.relies_on.map(id => chip(id, 'relies_on'))),
		others.length > 0 && h('select', {
			'aria-label': t`Add a ticket it waits for`, value: '',
			onchange: event => event.target.value && move(event.target.value, 'depends_on'),
		},
			h('option', { value: '' }, chosen > 0 ? t`and…` : t`nothing. Or click tickets above`),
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
		h('legend', {}, t`Done when these commands pass`),
		form.checks.map((check, i) => h('div.check', { key: i },
			h('input.mono', {
				value: check.run, placeholder: 'npm test', 'aria-label': t`Command`, required: i === 0, spellcheck: 'false',
				oninput: event => set(i, { run: event.target.value }),
			}),
			form.checks.length > 1 && h('button.close', {
				type: 'button', 'aria-label': t`Remove this check`,
				onclick: () => {
					form.checks = form.checks.filter((_, other) => other !== i);
					app.schedule();
				},
			}, '×'))),
		h('button.link', { type: 'button', onclick: () => {
			form.checks = [...form.checks, { name: '', run: '' }];
			app.schedule();
		} }, t`Add a command`),
		h('label.agree', { title: t`Your programs that already use a port stay out of reach` },
			h('input', {
				type: 'checkbox', name: 'ports', checked: form.checks.some(check => check.localhost),
				onchange: event => {
					const localhost = event.target.checked || undefined;
					form.checks = form.checks.map(check => ({ ...check, localhost }));
					app.schedule();
				},
			}),
			t`They start a server and may open ports on this computer`));
}

/** Kinds of agents that can take a ticket of this goal. Pretended ones do no real work. */
export function others(app) {
	const isReal = app.goal.executor !== 'fake';
	return (app.executors ?? []).filter(a => a.compatible !== false).map(({ id }) => id).filter(id => id !== app.goal.executor && isReal && id !== 'fake');
}

/** What the user has to know about agents of another maker before they get a ticket. */
export function aboutThem(app, name) {
	const offer = name && app.offer(name);
	return offer && [
		offer.problem && obstacle(app, offer, h('p.dim', {}, t`Until then the goal does not go on.`)),
		offer.key_from && (offer.problem || offer.has_key) && key(app, offer),
		offer.destination && h('p.dim', { key: 'goes-to' }, fromProgram(offer.destination))];
}

function who(app) {
	const { form, goal } = app;
	const choice = others(app);
	return choice.length > 0 && h('div', { key: 'who' },
		h('label', {}, h('span', {}, t`Who does it`),
			h('select', { value: form.executor, onchange: event => {
				// A name that only the other ones know.
				Object.assign(form, { executor: event.target.value, model: '' });
				app.schedule();
			} },
				h('option', { value: '' }, t`as the goal${` (${agents(goal.executor)})`}`),
				choice.map(name => h('option', { key: name, value: name }, agents(name))))),
		aboutThem(app, form.executor));
}

function models(app) {
	const { form, info } = app;
	const known = app.offer(form.executor)?.models ?? [];
	const peer = app.goal.reviewer;
	const usual = form.executor && form.executor === peer?.executor && peer.model ? peer.model
		: form.executor ? t`its default` : t`as the goal${info?.model ? ` (${info.model})` : ''}`;
	const set = event => {
		form.model = event.target.value;
		app.schedule();
	};
	if (known.length === 0) {
		return app.goal.executor !== 'fake' && h('label', { key: 'model-name' }, h('span', {}, t`Model`),
			h('input', { value: form.model, placeholder: usual, spellcheck: 'false', autocomplete: 'off', oninput: set }));
	}
	return h('label', { key: 'model' }, h('span', {}, t`Model`),
		h('select', { value: form.model, onchange: set },
			h('option', { value: '' }, usual),
			[...new Set([...known, form.model])].filter(Boolean).map(model => h('option', { key: model, value: model }, model))));
}

function limits(app, set) {
	const number = (name, label) => h('label', { key: name }, h('span', {}, label), h('input', {
		name, type: 'number', min: '0', step: 'any', placeholder: t`as the goal`, value: String(app.form[name]), oninput: set(name),
	}));
	return h('div.limits', { key: 'limits' },
		app.goal.budget_usd !== null && number('usd', t`At most US$`),
		number('minutes', t`At most minutes`));
}
