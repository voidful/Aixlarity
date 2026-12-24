// Before a goal runs: saying what should be done, looking at the plan, and what to
// know before many agents see the project.

import { isPlanning, plannerDoes, stopPlanning } from './desk.js';
import { h } from './dom.js';
import { limit, moreAgents, strip } from './header.js';
import { decision, deletion } from './needs.js';
import { prose } from './prose.js';
import { agents, count, digits, duration, money, STATES } from './words.js';

export function locked() {
	const open = event => {
		event.preventDefault();
		const text = new FormData(event.target).get('link').trim();
		event.target.reset();
		// The page looks at its address again. This part never goes to a server.
		location.hash = text.includes('#') ? text.slice(text.indexOf('#')) : `enter=${text}`;
	};
	return h('main.start', {},
		h('h1', {}, 'This page needs a new link'),
		h('p', {}, 'The link was used already, is older than ten minutes, or Aixlarity was started again. If it runs in a terminal, press Enter there to get a new one. If you started it from its icon, click the icon again.'),
		h('form.key', { onsubmit: open },
			h('label', {}, h('span', {}, 'If the link opens this page again, paste it here'),
				h('input', { name: 'link', required: true, spellcheck: 'false', autocomplete: 'off' })),
			h('button', { type: 'submit' }, 'Open')),
		h('p.dim', {}, 'A link works once, so that nobody else can use it, agents included.'));
}

async function create(app, method, params) {
	const answer = await app.act(method, params);
	if (answer) {
		app.open(answer.goal.id);
	}
	return answer;
}

export function start(app) {
	const { workspace, files } = app;
	if (!workspace || app.id) {
		return h('main.start', {}, strip(app), !app.problem && h('p.dim', {}, 'Reading…'));
	}
	const { goals } = workspace;
	return h('main.start', {},
		strip(app),
		h('p.where', {},
			h('button', { type: 'button', onclick: () => app.go(), title: 'All projects' }, 'Projects'),
			h('span.mono', {}, workspace.workspace)),
		h('h1', {}, 'What should be done?'),
		!workspace.trusted && trust(app),
		wish(app),
		goals.length > 0 && [h('h2', {}, 'Goals'), h('ul.goals', {}, goals.map(goal => entry(app, goal)))],
		h('h2', {}, 'Other ways to begin'),
		h('p', {}, 'The demo shows 30 tickets and 10 pretend agents that follow a script. No AI, no login, no cost. ',
			h('button.link', { type: 'button', onclick: () => create(app, 'goals/demo') }, 'Open the demo')),
		goalFiles(app, files),
		h('details', {},
			h('summary', {}, 'Paste tickets as JSON'),
			h('form', { onsubmit: event => {
				event.preventDefault();
				create(app, 'goals/create', { json: new FormData(event.target).get('json') });
			} },
				h('textarea', { name: 'json', rows: 10, required: true, spellcheck: 'false', 'aria-label': 'Goal as JSON' }),
				h('button', { type: 'submit' }, 'Show the plan'))));
}

// ---- in the user's own words ----

function wish(app) {
	const { wish } = app;
	// Asking every program whether it is ready takes a moment.
	const offers = app.executors ?? [{ id: wish.executor, models: [] }];
	const offer = offers.find(({ id }) => id === wish.executor);
	const { models } = offer;
	const hasModels = models.length > 0 || !app.executors;
	const costs = wish.executor !== 'fake';
	const set = name => event => {
		wish[name] = event.target.value;
		app.schedule();
	};
	const submit = async event => {
		event.preventDefault();
		const { text, executor, model, planning_model, usd } = wish;
		const answer = await create(app, 'goals/plan', {
			text, executor,
			model: models.includes(model) ? model : null,
			planning_model: models.includes(planning_model) ? planning_model : null,
			budget_usd: costs ? Number(usd) : null,
		});
		if (answer) {
			wish.text = '';
		}
	};
	const pick = (name, label, none) => h('label', { key: name }, h('span', {}, label),
		h('select', { value: wish[name], onchange: set(name) },
			h('option', { value: '' }, none), models.map(model => h('option', { key: model, value: model }, model))));
	const problem = offer.problem ?? (app.workspace.trusted ? undefined : 'Say first whether you trust this project.');
	return h('form.wish', { onsubmit: submit },
		h('textarea', {
			name: 'text', rows: 5, required: true, value: wish.text, oninput: set('text'),
			placeholder: 'Add a search to the recipe pages. It should find ingredients too, and work without JavaScript.',
			'aria-label': 'What should be done?',
		}),
		h('div.fields', {},
			h('label', {}, h('span', {}, 'Who does it'),
				h('select', { value: wish.executor, onchange: set('executor') },
					offers.map(({ id }) => h('option', { key: id, value: id }, agents(id))))),
			hasModels && pick('model', 'Model', 'its default'),
			hasModels && pick('planning_model', 'Model for the plan', 'the same'),
			costs && h('label', { key: 'usd' }, h('span', {}, 'At most US$'), h('input', {
				type: 'number', min: '0.01', step: 'any', required: true, value: wish.usd, oninput: set('usd'),
				title: 'For the whole goal, plan included. Counted at API prices, also with a subscription.',
			})),
			h('button.primary', { type: 'submit', disabled: Boolean(problem) || !app.executors }, 'Plan it')),
		problem
			? h('p.warn', { key: 'problem' }, problem)
			: h('p.dim', { key: 'hint' }, costs
				? 'An agent reads your project, also what you have not committed, and cuts this into tickets. You see them before the work starts. The limit counts API prices, also with a subscription.'
				: 'Pretend agents need no AI and cost nothing: every line becomes a ticket, and each agent writes one note.'),
		!problem && offer.destination && h('p.dim', { key: 'destination' }, offer.destination),
		offer.key_from && key(app, offer));
}

/**
 * Who has no login for an agent, or does not want to use it here, can give it a key.
 * No `<form>`: this stands inside of one.
 */
function key(app, offer) {
	const { id, key_from: from, has_key: has } = offer;
	const send = async key => {
		const answer = await app.act('goals/key', { executor: id, key });
		if (answer) {
			app.executors = answer.executors;
			app.keying = undefined;
			app.schedule();
		}
	};
	const forget = has && h('button.link', { type: 'button', onclick: () => send(null) }, 'Forget the key');
	if (has && !offer.problem) {
		return h('p.dim', { key: 'key' }, `${agents(id)} works with the API key that you gave. Only this program has it, and only until it ends. `, forget);
	}
	if (app.keying === undefined && !offer.problem) {
		return h('p.dim', { key: 'key' }, h('button.link', { type: 'button', onclick: () => {
			app.keying = '';
			app.schedule();
			app.afterDraw = () => document.querySelector('.key input')?.focus();
		} }, 'Use an API key'), ' instead of the login on this computer');
	}
	const value = app.keying ?? '';
	const use = () => value.trim() && send(value.trim());
	return h('div.key', { key: 'key' },
		h('label', {}, h('span', {}, `API key from ${from}`), h('input', {
			type: 'password', value, autocomplete: 'off', spellcheck: 'false',
			oninput: event => {
				app.keying = event.target.value;
				app.schedule();
			},
			onkeydown: event => {
				if (event.key === 'Enter') {
					event.preventDefault();
					use();
				}
			},
		})),
		h('button', { type: 'button', disabled: !value.trim(), onclick: use }, 'Use this key'),
		h('p.dim', {}, `It is kept in memory until Aixlarity ends, is written nowhere, and goes only to ${from}. You pay ${from}'s API prices for what the agents use. `, forget));
}

function trust(app) {
	const agree = async () => {
		const answer = await app.act('goals/trust');
		if (app.info) {
			Object.assign(app.info, answer);
		} else {
			app.load();
		}
	};
	return h('div.trust', { key: 'trust' },
		h('h2', {}, 'Do you trust this project?'),
		h('p', {}, 'Agents load its settings, and the checks run its code. Say yes only if you know where it comes from.'),
		h('button', { type: 'button', onclick: agree }, 'I trust this project'));
}

function entry(app, goal) {
	if (goal.error) {
		const remove = async () => {
			await app.act('goals/remove', { goal: goal.id });
			app.load();
		};
		return h('li.broken', { key: goal.id },
			h('div', {}, h('b', {}, goal.id), h('p.bad', {}, goal.error)),
			h('button', { type: 'button', onclick: remove }, 'Delete'));
	}
	const { counts } = goal;
	const share = `${(100 * counts.integrated / Math.max(1, counts.total)).toFixed(1)}%`;
	const done = counts.total > 0 ? `${digits(counts.integrated)} of ${digits(counts.total)} integrated` : 'no tickets yet';
	return h('li', { key: goal.id },
		h('button', { type: 'button', onclick: () => app.open(goal.id) },
			h('b', {}, goal.title),
			h('span.dim', {}, `${STATES[goal.state]} · ${done} · ${day(goal.updated_at)}`),
			h('i.share', {}, h('i', { style: { width: share } }))),
		goal.needs.length > 0 && !goal.accepted && h('b.number', { title: 'Needs you' }, goal.needs.length));
}

function day(at) {
	const date = new Date(at);
	const today = date.toDateString() === new Date().toDateString();
	return today
		? date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
		: date.toLocaleDateString([], { month: 'short', day: 'numeric' });
}

function goalFiles(app, files) {
	return files?.length > 0 && h('ul.goals', { key: 'files' }, files.map(file => h('li', { key: file.path },
		h('button', { type: 'button', disabled: Boolean(file.error), onclick: () => create(app, 'goals/create', { path: file.path }) },
			h('b', {}, file.title ?? file.path),
			h('span.dim', {}, file.error ?? `${count(file.tickets, 'ticket')} · ${file.path}`)))));
}

// ---- the plan ----

/** In place of the picture, as long as there is nothing to draw. */
export function blank(app) {
	const { goal } = app;
	const { request } = goal;
	return h('div.blank', { key: 'blank' },
		request && h('blockquote', {}, request.text),
		isPlanning(goal)
			? h('div', { key: 'busy', role: 'status' },
				h('p', {}, 'An agent reads the project and cuts this into tickets.'),
				h('p.doing', {}, plannerDoes(request)),
				h('p.dim', {}, duration(Date.now() - (request.since ?? request.at)),
					request.deadline && ` of at most ${duration(request.deadline - request.since)}`))
			: h('p.dim', { key: 'none' }, 'No tickets yet. Say below what should be done, or write one yourself.'));
}

export function before(app) {
	const { goal, info } = app;
	const planning = isPlanning(goal);
	const decisions = app.needs.map(need => decision(app, need));
	if (!info) {
		// A start button that moves away while the rest arrives is a trap.
		return h('aside.side', { key: 'before' }, h('p.dim', {}, 'Reading…'));
	}
	const away = !planning && deletion(app, 'plan');
	if (goal.counts.total === 0) {
		return h('aside.side', { key: 'before', 'aria-label': 'The plan' },
			h('h2', {}, planning ? 'Making the plan' : 'No plan yet'),
			decisions,
			planning && h('p', {}, 'The agent can read, but it can change nothing. Its tickets show up here, and nobody starts before you say so.'),
			seen(info),
			h('div.buttons', {},
				planning && h('button', { key: 'stop', type: 'button', onclick: () => stopPlanning(app) }, 'Stop'), away));
	}
	const who = [agents(goal.executor), info.model].filter(Boolean).join(', ');
	const note = goal.request?.stage === 'adopted' && goal.request.note;
	return h('aside.side', { key: 'before', 'aria-label': 'Before it starts' },
		h('h2', {}, 'Before it starts'),
		!info.trusted && trust(app),
		decisions,
		note && h('div.says', {}, prose(note)),
		h('h3', {}, 'Agents at the same time'),
		h('div.at-once', {}, moreAgents(app)),
		goal.budget_usd !== null && [
			h('h3', {}, 'Spending limit'),
			h('p', {}, 'No new ticket starts when it could exceed this.'),
			limit(app)],
		goal.bottleneck && h('p.warn', { key: 'narrow' }, `${goal.bottleneck}.`),
		app.remarks.length > 0
			&& h('p.warn', { key: 'remarks' }, `The plan does not have your ${count(app.remarks.length, 'remark')} yet.`),
		h('h3', {}, 'What they see'),
		seen(info),
		h('p', {}, 'Your project changes only when you put the result in.'),
		h('div.buttons.last', {},
			h('button.primary', { type: 'button', disabled: planning || !info.trusted, onclick: () => app.tell({ do: 'mode', mode: 'running' }) },
				`Start ${count(Math.min(goal.workers, goal.counts.total), 'agent')}`),
			away,
			h('p.dim', {}, `${count(goal.counts.total, 'ticket')} for ${who}`,
				goal.budget_usd !== null ? `, at most ${money(goal.budget_usd)}.` : '. It costs nothing.')));
}

function seen(info) {
	const paths = (what, title, list) => list.length > 0 && h('details', {},
		h('summary', {}, title(count(list.length, what))),
		h('ul.paths', {}, list.slice(0, 200).map(path => h('li', { key: path }, h('code', {}, path)))));
	return [
		h('p', {}, 'Agents get your project as it is now, including changes you have not committed.'),
		paths('file', number => `Also ${number} that git does not track`, info.untracked),
		paths('folder', number => `And copies of ${number} that git ignores`, info.brought),
		paths('file', number => `They do not get ${number}`, info.left_out),
		info.destination && h('p', {}, info.destination),
	];
}
