// Where the user speaks. There are two verbs: an agent plans tickets from the
// words, or the agents are told them. Who is meant is what is selected in the
// picture, and everyone if nothing is. The line above the words is for what needs
// no words.

import { change, choose, give, remove, restart, versionsOf } from './choice.js';
import { openDeliveries } from './deliveries.js';
import { h } from './dom.js';
import { aboutThem, edit, others } from './form.js';
import { t } from './i18n.js';
import { hasBegun, isOpen, withDependents } from './layout.js';
import { serverNow } from './news.js';
import { forServer, pictures, readable, takes, waiting } from './pictures.js';
import { listRemarks, sendRemarks } from './remarks.js';
import { ACTS, agents, count, digits, duration } from './words.js';

const ids = (app, indexes) => indexes.map(index => app.rows[index].id);

export function desk(app) {
	if (app.goal.accepted) {
		return h('div.desk', { key: 'desk' },
			h('p.dim', {}, t`The result is in your project. To go on with this goal, take it out again first.`));
	}
	return h('div.desk', { key: 'desk' }, selection(app), speak(app));
}

// ---- without words ----

function selection(app) {
	const { rows } = app;
	const all = [...app.chosen];
	if (all.length === 0) {
		if (app.goal.needs.some(need => need.kind === 'accept')) {
			return h('p.acts.dim', { key: 'hint' }, t`The result is ready to review. Your project is unchanged.`);
		}
		return h('p.acts.dim', { key: 'hint' }, !rows.some(isOpen)
			? rows.length > 0 && t`Nothing is left to do. New tickets start from what is integrated.`
			: app.goal.mode === 'draft'
				? t`Click a ticket to read it and to say what should be different about it. Drag or Shift-click for several.`
				: t`Drag over tickets or Shift-click them to hold them, do them first, or talk to their agents only.`);
	}
	const open = all.filter(index => isOpen(rows[index]));
	const later = open.filter(index => !rows[index].first);
	const going = open.filter(index => !rows[index].held);
	const held = open.filter(index => rows[index].held);
	const begun = open.filter(index => hasBegun(rows[index]));
	/** A number only where it is not the one the user sees already. */
	const of = list => list.length === all.length ? '' : ` ${digits(list.length)}`;
	const button = (name, list, onclick, title) => list.length > 0
		&& h('button', { key: name, type: 'button', title, onclick }, name, of(list));
	// Their models only if they are all of one kind.
	const kinds = new Set(open.map(index => rows[index].executor ?? ''));
	const models = kinds.size === 1 ? app.offer([...kinds][0])?.models ?? [] : [];
	const makers = others(app);
	return h('div.acts', { key: 'acts', role: 'toolbar', 'aria-label': t`Selected tickets` },
		h('span.who', {},
			h('b', {}, all.length === 1 ? rows[all[0]].title : count(all.length, 'ticket')),
			h('button.close', { type: 'button', title: t`Select nothing (Esc)`, 'aria-label': t`Select nothing`, onclick: () => choose(app, []) }, '×')),
		button(t`Do first`, later, () => give(app, 'first', later, { on: true }), t`Before all others, together with what they wait for`),
		later.length === 0 && button(t`Not first`, open, () => give(app, 'first', open, { on: false }), t`They wait their turn again`),
		button(t`Hold`, going, () => give(app, 'hold', going, { on: true }), t`Leave them alone for now. An agent at work saves what it has.`),
		button(t`Let go on`, held, () => give(app, 'hold', held, { on: false })),
		begun.length > 0 && above(app, 'over', [t`Start over`, of(begun)], () => startOver(app, begun), begun),
		open.length > 0 && models.length > 0 && above(app, 'model', [t`Model`, of(open)], () => chooseModel(app, open, models), open),
		open.length > 0 && makers.length > 0 && above(app, 'who', [t`Agent`, of(open)], () => chooseAgent(app, open, makers), open),
		open.length > 0 && takeAway(app, open, of(open)),
		all.length === 1 && open.length === 1 && h('button', { key: 'edit', type: 'button', onclick: () => edit(app, open[0]) }, t`Edit`));
}

/** A button that shows something above itself first. */
export function above(app, name, label, content, indexes) {
	const open = app.popover === name;
	// A live update can change the selection while the confirmation stays
	// open. Do not retarget a restart, removal or reassignment in place.
	const snapshot = () => JSON.stringify([app.project, app.id, versionsOf(app, indexes)]);
	const toggle = () => {
		if (indexes && !open) app.selectionBase = snapshot();
		app.popover = open ? undefined : name;
		app.schedule();
	};
	return h('span.above', { key: name },
		h('button.opens', { type: 'button', onclick: toggle, 'aria-expanded': String(open) }, label),
		open && h('div.popover', {}, indexes && app.selectionBase !== snapshot()
			? h('p', { role: 'alert' }, t`The selection changed. Reopen this menu to check the tickets.`) : content()));
}

function startOver(app, begun) {
	return [
		h('p', {}, begun.length === 1
			? t`A new agent begins with the newest code. What the last one changed is dropped.`
			: t`New agents begin ${count(begun.length, 'ticket')} with the newest code. What the last ones changed is dropped.`,
			t` What you told them stays.`),
		h('button.primary', { type: 'button', onclick: () => restart(app, begun) }, t`Start over`),
	];
}

function chooseModel(app, open, models) {
	const now = new Set(open.map(index => app.rows[index].model ?? ''));
	const pick = model => () => {
		app.popover = undefined;
		change(app, open, spec => ({ ...spec, model: model || undefined }));
	};
	return [
		h('div.models', {}, ['', ...models].map(model => h('button', {
			key: model, type: 'button', class: now.size === 1 && now.has(model) && 'on', onclick: pick(model),
		}, model || t`As the goal${app.info?.model ? ` (${app.info.model})` : ''}`))),
		h('p.dim', {}, app.goal.reviewer ? t`Changing the model starts the ticket over so it cannot review its own work.` : t`An agent at work keeps the model it has until it stops.`),
	];
}

/** Several makers can work on one goal, for example so that both plans of the user are of use. */
function chooseAgent(app, open, makers) {
	const now = new Set(open.map(index => app.rows[index].executor ?? ''));
	const { giving = [...now].at(-1) } = app;
	const pick = name => () => {
		app.giving = name;
		app.schedule();
	};
	const give = () => {
		app.popover = undefined;
		app.giving = undefined;
		change(app, open, spec => ({ ...spec, executor: giving || undefined, model: undefined }));
	};
	return [
		h('div.models', {}, ['', ...makers].map(name => h('button', {
			key: name, type: 'button', class: giving === name && 'on', 'aria-pressed': String(giving === name), onclick: pick(name),
		}, name ? agents(name) : t`As the goal${` (${agents(app.goal.executor)})`}`))),
		aboutThem(app, giving),
		open.some(index => hasBegun(app.rows[index])) && h('p.dim', { key: 'over' }, t`The new agent begins with the newest code. What the last one changed is dropped.`),
		h('button.primary', { type: 'button', disabled: now.size === 1 && now.has(giving), onclick: give }, t`Give ${count(open.length, 'ticket')} to ${agents(giving || app.goal.executor)}`),
	];
}

/** Asks only if more would be lost than the user can see. */
function takeAway(app, open, number) {
	const all = [...withDependents(app.rows, open)];
	const others = all.length - open.length;
	const begun = all.filter(index => hasBegun(app.rows[index])).length;
	if (others === 0 && begun === 0) {
		return h('button', { key: 'remove', type: 'button', onclick: () => remove(app, all) }, t`Remove`, number);
	}
	return above(app, 'remove', [t`Remove`, number, '…'], () => [
		others > 0 && h('p', {}, t`${count(others, 'other ticket')} ${others === 1 ? 'waits' : 'wait'} for ${open.length === 1 ? 'it' : 'them'} and will be removed as well.`),
		begun > 0 && h('p', {}, t`The work on ${count(begun, 'ticket')} is dropped. What is integrated stays.`),
		h('button.primary', { type: 'button', onclick: () => remove(app, all) }, t`Remove ${count(all.length, 'ticket')}`),
	], all);
}

// ---- with words ----

/** Words about tickets are for their agents, unless they have none: not yet, or no more. */
export function verbOf({ verb, chosen, goal, rows }) {
	const haveAgents = goal.mode !== 'draft' && [...chosen].some(index => isOpen(rows[index]));
	return verb ?? (haveAgents ? 'tell' : 'plan');
}

function speak(app) {
	const verb = verbOf(app);
	const tab = (name, text) => h('button', {
		type: 'button', class: verb === name && 'on', 'aria-pressed': String(verb === name),
		onclick: () => {
			app.verb = name;
			app.focusDesk();
		},
	}, text);
	return h('div.speak', {},
		h('span.group', { role: 'group', 'aria-label': t`What your words are for` }, tab('plan', t`Plan work`), tab('tell', t`Tell agents`)),
		verb === 'plan' ? plan(app) : say(app));
}

/**
 * `acts`: what can be done with the words, as `{ name, does, alone }`. `alone` makes
 * sense without any. Enter does the first that is possible, but not while an input
 * method still composes a word.
 */
function box(app, verb, placeholder, ...acts) {
	const text = app.words[verb];
	const isReady = act => act.alone || Boolean(app.words[verb].trim());
	const submit = async event => {
		event.preventDefault();
		// Not what was drawn: Enter can come before the last letter is.
		const act = event.submitter ? acts[event.submitter.value] : acts.find(isReady);
		if (act && isReady(act) && await act.does(app.words[verb].trim(), waiting(app, verb))) {
			app.words[verb] = '';
			app.pictures[verb] = [];
			app.schedule();
		}
	};
	const first = acts.find(isReady) ?? acts[0];
	return h('form.box', { key: verb, onsubmit: submit },
		h('textarea', {
			rows: Math.min(8, text.split('\n').length), placeholder, 'aria-label': placeholder, value: text, ...takes(app, verb),
			oninput: event => {
				app.words[verb] = event.target.value;
				app.schedule();
			},
			onkeydown: event => {
				if (event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
					event.preventDefault();
					event.target.form.requestSubmit();
				}
			},
		}),
		acts.map((act, i) => h('button', {
			key: i, type: 'submit', value: i, class: act === first && 'primary', disabled: !isReady(act),
		}, act.name)),
		(text.trim() || waiting(app, verb).length > 0) && pictures(app, verb));
}

function plan(app) {
	const { goal, chosen, remarks } = app;
	const { request } = goal;
	if (isPlanning(goal)) {
		return planning(app, request);
	}
	const names = ids(app, [...chosen]);
	const write = h('button.link', { key: 'write', type: 'button', onclick: () => edit(app) }, t`Write a ticket yourself`);
	const isRead = request?.stage === 'ready' || goal.mode === 'draft' && goal.counts.total > 0;
	if (isRead || remarks.length > 0) {
		return [review(app, names),
			remarks.length > 0 && above(app, 'remarks', count(remarks.length, 'remark'), () => [
				h('p.dim', {}, t`Your remarks go to the planner together:`), listRemarks(app)]),
			write];
	}
	const does = (text, shown) => app.tell({ do: 'request', text, about: names }, { pictures: forServer(shown) });
	const what = names.length === 1 ? t`What should change about this ticket, or come after it?`
		: names.length > 1 ? t`What should change about these tickets, or come after them?`
			: goal.mode === 'draft' ? t`What should be done?` : t`What else should be done?`;
	return [box(app, 'plan', what, { name: t`Plan it`, does }), write];
}

/** While the user reads a plan. */
function review(app, names) {
	const { remarks } = app;
	const again = {
		name: remarks.length > 0 ? t`Plan again with ${count(remarks.length, 'remark')}` : t`Plan again`,
		does: (text, shown) => sendRemarks(app, names, text, shown),
		alone: remarks.length > 0,
	};
	if (names.length === 0) {
		return box(app, 'plan', t`What should be different about this plan, or what is missing?`, again);
	}
	const add = (text, shown) => {
		app.remarks = [...remarks, { tickets: names, text, pictures: shown }];
		return true;
	};
	return box(app, 'plan', t`What should be different about ${names.length === 1 ? t`this ticket` : t`these tickets`}?`,
		{ name: t`Add remark`, does: add }, again);
}

export function isPlanning({ request, running }) {
	return request?.stage === 'busy' || request?.stage === 'waiting' && running;
}

/** The same words once more, instead of what came of them. */
export async function planAgain(app) {
	const { about, stage, text } = app.goal.request;
	if (stage === 'ready' && !await app.tell({ do: 'dismiss' })) {
		return undefined;
	}
	const asked = await app.tell({ do: 'request', text, about });
	return asked && clear(app, text);
}

/** Words that came back into the box because they failed are not needed twice. */
function clear(app, text) {
	if (app.words.plan === text) {
		app.words.plan = '';
		app.schedule();
	}
	return true;
}

export async function forgetPlan(app) {
	const { text } = app.goal.request;
	if (await app.tell({ do: 'dismiss' })) {
		clear(app, text);
	}
}

/** Stop the planner. The words come back, because they are most likely needed. */
export function stopPlanning(app) {
	app.words.plan ||= app.goal.request.text;
	app.tell({ do: 'dismiss' }).then(app.focusDesk);
}

export function plannerDoes({ doing }) {
	return doing ? `${ACTS[doing.act]} ${doing.text}`.trim() : t`getting ready`;
}

function planning(app, request) {
	return h('div.busy', { key: 'busy', role: 'status' },
		h('span.text', { title: readable(request.text) },
			request.revises ? t`An agent changes its suggestion: ` : t`An agent writes tickets for: `, request.text.split('\n')[0]),
		h('span.doing', {}, plannerDoes(request)),
		h('time', {}, duration(serverNow(app) - (request.since ?? request.at))),
		h('button', { type: 'button', onclick: () => stopPlanning(app) }, t`Stop`));
}

function say(app) {
	const { rows, chosen, goal } = app;
	const open = [...chosen].filter(index => isOpen(rows[index]));
	if (chosen.size > 0 && open.length === 0 && [...chosen].some(index => rows[index].suggested)) {
		return h('p.dim', { key: 'none' }, t`Suggested tickets have no agents yet. What should be different about them belongs under “Plan work”.`);
	}
	if (chosen.size > 0 && open.length === 0) {
		return h('p.dim', { key: 'none' }, chosen.size === 1
			? t`It is integrated, so no agent works on it any more. Plan work that comes after it instead.`
			: t`They are integrated, so no agent works on them any more. Plan work that comes after them instead.`);
	}
	const send = async (text, shown) => {
		const meant = open.length > 0 ? open : rows.map((_, index) => index).filter(index => isOpen(rows[index]));
		const told = await app.tell({ do: 'say', tickets: ids(app, open), text }, { pictures: forServer(shown) });
		if (told) {
			app.report(whenHeard(meant.map(index => rows[index])), t`Track instructions`, () => openDeliveries(app));
		}
		return told;
	};
	if (open.length > 0) {
		return box(app, 'tell', open.length === 1
			? t`What should its agent know, or do differently?`
			: t`What should the agents of these ${count(open.length, 'ticket')} know, or do differently?`,
			{ name: open.length === 1 ? t`Tell it` : t`Tell ${digits(open.length)}`, does: send });
	}
	const { guidance } = goal;
	return [
		box(app, 'tell', t`What should all agents keep to, now and later?`, { name: t`Tell everyone`, does: send }),
		guidance.length > 0 && above(app, 'guidance', t`Said so far: ${guidance.length}`, () => [
			h('p.dim', {}, t`Every agent of this goal is told:`),
			h('ul.words', {}, guidance.map(note => h('li', { key: note.id },
				h('p', {}, readable(note.text)), h('span.dim', {}, whoHasRead(goal, note)), unsay(app, note)))),
		]),
	];
}

function whoHasRead({ counts }, { unread }) {
	return unread > 0 ? t`${count(unread, 'agent')} ${unread === 1 ? 'has' : 'have'} not read it yet`
		: counts.working > 0 ? t`All agents at work have read it` : t`Agents read it when they start`;
}

/** What was said wrong would otherwise be done wrong, now and by everyone who starts later. */
export function unsay(app, { id }) {
	const send = async () => {
		if (await app.tell({ do: 'unsay', note: id })) {
			app.report(t`Taken back. Agents that have read it are told that it does not count any more.`);
		}
	};
	return h('button.link', { type: 'button', onclick: send }, t`Take back`);
}

function whenHeard(rows) {
	const now = rows.filter(row => row.stage === 'working' && !row.held).length;
	const agents = now === 1 ? t`The agent at work reads` : t`The ${now} agents at work read`;
	if (now === 0) {
		return rows.length === 1 ? t`Its agent gets it when it goes on.` : t`Agents get it when they start or go on.`;
	}
	return t`${agents} it before the next step.${now < rows.length ? t` The others get it when they start or go on.` : ''}`;
}
