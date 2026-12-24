// Before a goal runs: saying what should be done, looking at the plan, and what to
// know before many agents see the project.

import { isPlanning, plannerDoes, stopPlanning } from './desk.js';
import { h } from './dom.js';
import { limit, moreAgents, strip } from './header.js';
import { languages } from './help.js';
import { fromProgram, language, place, t } from './i18n.js';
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
		h('h1', {}, t`This page needs a new link`),
		h('p', {}, t`The link was used already, is older than ten minutes, or Aixlarity was started again. If it runs in a terminal, press Enter there to get a new one. If you started it from its icon, click the icon again.`),
		h('form.key', { onsubmit: open },
			h('label', {}, h('span', {}, t`If the link opens this page again, paste it here`),
				h('input', { name: 'link', required: true, spellcheck: 'false', autocomplete: 'off' })),
			h('button', { type: 'submit' }, t`Open`)),
		h('p.dim', {}, t`A link works once, so that nobody else can use it, agents included.`));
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
		return h('main.start', {}, strip(app), !app.problem && h('p.dim', {}, t`Reading…`));
	}
	const { goals } = workspace;
	return h('main.start', {},
		strip(app),
		h('p.where', {},
			h('button', { type: 'button', onclick: () => app.go(), title: t`All projects` }, t`Projects`),
			h('span.mono', {}, workspace.workspace)),
		h('h1', {}, t`What should be done?`),
		!workspace.trusted && trust(app),
		wish(app),
		goals.length > 0 && [h('h2', {}, t`Goals`), h('ul.goals', {}, goals.map(goal => entry(app, goal)))],
		h('h2', {}, t`Other ways to begin`),
		h('p', {}, t`The demo shows 30 tickets and 10 pretend agents that follow a script. No AI, no login, no cost. `,
			h('button.link', { type: 'button', onclick: () => create(app, 'goals/demo', { language }) }, t`Open the demo`)),
		goalFiles(app, files),
		h('details', {},
			h('summary', {}, t`Paste tickets as JSON`),
			h('form', { onsubmit: event => {
				event.preventDefault();
				create(app, 'goals/create', { json: new FormData(event.target).get('json') });
			} },
				h('textarea', { name: 'json', rows: 10, required: true, spellcheck: 'false', 'aria-label': t`Goal as JSON` }),
				h('button', { type: 'submit' }, t`Show the plan`))),
		languages());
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
	const { problem } = offer;
	const untrusted = !app.workspace.trusted && t`Say first whether you trust this project.`;
	return h('form.wish', { onsubmit: submit },
		h('textarea', {
			name: 'text', rows: 5, required: true, value: wish.text, oninput: set('text'),
			placeholder: t`Add a search to the recipe pages. It should find ingredients too, and work without JavaScript.`,
			'aria-label': t`What should be done?`,
		}),
		app.workspace.github && issues(app),
		!wish.text.trim() && costs && examples(app),
		h('div.fields', {},
			h('label', {}, h('span', {}, t`Who does it`),
				h('select', { value: wish.executor, onchange: set('executor') },
					offers.map(({ id }) => h('option', { key: id, value: id }, agents(id))))),
			hasModels && pick('model', t`Model`, t`its default`),
			hasModels && pick('planning_model', t`Model for the plan`, t`the same`),
			costs && h('label', { key: 'usd' }, h('span', {}, t`At most US$`), h('input', {
				type: 'number', min: '0.01', step: 'any', required: true, value: wish.usd, oninput: set('usd'),
				title: t`For the whole goal, plan included. Counted at API prices, also with a subscription.`,
			})),
			h('button.primary', { type: 'submit', disabled: Boolean(problem || untrusted) || !app.executors }, t`Plan it`)),
		problem ? obstacle(app, problem) : untrusted
			? h('p.warn', { key: 'problem' }, untrusted)
			: h('p.dim', { key: 'hint' }, costs
				? t`An agent reads your project, also what you have not committed, and cuts this into tickets. You see them before the work starts.`
				: t`Pretend agents need no AI and cost nothing: every line becomes a ticket, and each agent writes one note.`),
		!problem && costs && h('p.dim', { key: 'price' }, t`What a goal costs depends on the project. In our own trial with Claude, 8 small tickets cost $0.42 together. Near the limit no new ticket starts, and you decide. It counts API prices, also with a subscription.`),
		!problem && offer.destination && h('p.dim', { key: 'destination' }, fromProgram(offer.destination)),
		offer.key_from && key(app, offer));
}

/** Wishes that fall into many parts, which is where many agents help. */
const EXAMPLES = [
	t`Write tests for every module that has none, one ticket for each module.`,
	t`Do what the TODO comments in the code ask for, one ticket for each.`,
	t`Write a page of documentation for every command, with examples that work.`,
];

function examples(app) {
	return h('ul.examples', { key: 'examples', 'aria-label': t`Suits many agents` },
		h('li.dim', { key: 'title' }, t`Suits many agents:`),
		EXAMPLES.map(text => h('li', { key: text }, h('button.link', { type: 'button', onclick: () => fill(app, text) }, text))));
}

function fill(app, text) {
	app.wish.text = text;
	app.schedule();
	app.afterDraw = () => document.querySelector('.wish textarea')?.focus();
}

/**
 * The work is often written down on GitHub already. Whoever can write there can
 * write anything, also words that are meant for agents. So the text goes into the
 * box, where the user reads it, and not to an agent.
 */
function issues(app) {
	const { issues: found, workspace: { github } } = app;
	const show = async () => {
		app.issues = [];
		app.issues = (await app.act('goals/issues'))?.issues;
		app.schedule();
	};
	const take = async number => {
		const answer = await app.act('goals/issue', { number });
		if (answer) {
			app.issues = undefined;
			fill(app, answer.text);
			app.report(t`Somebody else may have written this. Read it before you let an agent work on it.`);
		}
	};
	if (!found) {
		return h('p.dim', { key: 'issues' }, h('button.link', { type: 'button', onclick: show }, t`Take an issue of ${github}`));
	}
	return h('ul.found', { key: 'issues', 'aria-label': t`Open issues of ${github}` },
		found.length === 0 && h('li.dim', { key: 'none' }, app.busyWith === 'goals/issues' ? t`Asking GitHub` : t`No open issues.`),
		found.map(({ number, title }) => h('li', { key: number },
			h('button.link', { type: 'button', onclick: () => take(number) }, `#${number} ${title}`))));
}

/** What keeps the agents from starting, and the way out of it. */
function obstacle(app, { says, command, page }) {
	const copy = () => navigator.clipboard.writeText(command)
		.then(() => app.report(t`Copied. Paste it into a terminal.`), () => app.report(t`Select the command and copy it yourself.`));
	const again = async () => {
		const answer = await app.act('goals/executors');
		if (answer) {
			app.executors = answer.executors;
			app.schedule();
		}
	};
	return h('div.obstacle', { key: 'problem' },
		h('p.warn', {}, fromProgram(says)),
		command && h('p', {}, h('code', {}, command), ' ', h('button', { type: 'button', onclick: copy }, t`Copy`)),
		h('p', {}, h('button', { type: 'button', onclick: again }, t`Look again`),
			page && [' ', h('a', { href: page, target: '_blank', rel: 'noreferrer' }, t`How to set it up`)]),
		h('p.dim', {}, t`To look around without it: `,
			h('button.link', { type: 'button', onclick: () => create(app, 'goals/demo', { language }) }, t`Open the demo`)));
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
	const forget = has && h('button.link', { type: 'button', onclick: () => send(null) }, t`Forget the key`);
	if (has && !offer.problem) {
		return h('p.dim', { key: 'key' }, t`${agents(id)} works with the API key that you gave. Only this program has it, and only until it ends. `, forget);
	}
	if (app.keying === undefined && !offer.problem) {
		return h('p.dim', { key: 'key' }, h('button.link', { type: 'button', onclick: () => {
			app.keying = '';
			app.schedule();
			app.afterDraw = () => document.querySelector('.key input')?.focus();
		} }, t`Use an API key`), t` instead of the login on this computer`);
	}
	const value = app.keying ?? '';
	const use = () => value.trim() && send(value.trim());
	return h('div.key', { key: 'key' },
		h('label', {}, h('span', {}, t`API key from ${from}`), h('input', {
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
		h('button', { type: 'button', disabled: !value.trim(), onclick: use }, t`Use this key`),
		h('p.dim', {}, t`It is kept in memory until Aixlarity ends, is written nowhere, and goes only to ${from}. You pay ${from}'s API prices for what the agents use. `, forget));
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
		h('h2', {}, t`Do you trust this project?`),
		h('p', {}, t`Agents load its settings, and the checks run its code. Say yes only if you know where it comes from.`),
		h('button', { type: 'button', onclick: agree }, t`I trust this project`));
}

function entry(app, goal) {
	if (goal.error) {
		const remove = async () => {
			await app.act('goals/remove', { goal: goal.id });
			app.load();
		};
		return h('li.broken', { key: goal.id },
			h('div', {}, h('b', {}, goal.id), h('p.bad', {}, fromProgram(goal.error))),
			h('button', { type: 'button', onclick: remove }, t`Delete`));
	}
	const { counts } = goal;
	const share = `${(100 * counts.integrated / Math.max(1, counts.total)).toFixed(1)}%`;
	const done = counts.total > 0 ? t`${digits(counts.integrated)} of ${digits(counts.total)} integrated` : t`no tickets yet`;
	return h('li', { key: goal.id },
		h('button', { type: 'button', onclick: () => app.open(goal.id) },
			h('b', {}, goal.title),
			h('span.dim', {}, `${STATES[goal.state]} · ${done} · ${day(goal.updated_at)}`),
			h('i.share', {}, h('i', { style: { width: share } }))),
		goal.needs.length > 0 && !goal.accepted && h('b.number', { title: t`Needs you` }, goal.needs.length));
}

function day(at) {
	const date = new Date(at);
	const today = date.toDateString() === new Date().toDateString();
	return today
		? date.toLocaleTimeString(place, { hour: '2-digit', minute: '2-digit' })
		: date.toLocaleDateString(place, { month: 'short', day: 'numeric' });
}

function goalFiles(app, files) {
	return files?.length > 0 && h('ul.goals', { key: 'files' }, files.map(file => h('li', { key: file.path },
		h('button', { type: 'button', disabled: Boolean(file.error), onclick: () => create(app, 'goals/create', { path: file.path }) },
			h('b', {}, file.title ?? file.path),
			h('span.dim', {}, fromProgram(file.error) ?? `${count(file.tickets, 'ticket')} · ${file.path}`)))));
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
				h('p', {}, t`An agent reads the project and cuts this into tickets.`),
				h('p.doing', {}, plannerDoes(request)),
				h('p.dim', {}, duration(Date.now() - (request.since ?? request.at)),
					request.deadline && t` of at most ${duration(request.deadline - request.since)}`))
			: h('p.dim', { key: 'none' }, t`No tickets yet. Say below what should be done, or write one yourself.`));
}

export function before(app) {
	const { goal, info } = app;
	const planning = isPlanning(goal);
	const decisions = app.needs.map(need => decision(app, need));
	if (!info) {
		// A start button that moves away while the rest arrives is a trap.
		return h('aside.side', { key: 'before' }, h('p.dim', {}, t`Reading…`));
	}
	const away = !planning && deletion(app, 'plan');
	if (goal.counts.total === 0) {
		return h('aside.side', { key: 'before', 'aria-label': t`The plan` },
			h('h2', {}, planning ? t`Making the plan` : t`No plan yet`),
			decisions,
			planning && h('p', {}, t`The agent can read, but it can change nothing. Its tickets show up here, and nobody starts before you say so.`),
			seen(info),
			h('div.buttons', {},
				planning && h('button', { key: 'stop', type: 'button', onclick: () => stopPlanning(app) }, t`Stop`), away));
	}
	const who = [agents(goal.executor), info.model].filter(Boolean).join(', ');
	const note = goal.request?.stage === 'adopted' && goal.request.note;
	return h('aside.side', { key: 'before', 'aria-label': t`Before it starts` },
		h('h2', {}, t`Before it starts`),
		!info.trusted && trust(app),
		decisions,
		note && h('div.says', {}, prose(note)),
		h('h3', {}, t`Agents at the same time`),
		h('div.at-once', {}, moreAgents(app)),
		goal.budget_usd !== null && [
			h('h3', {}, t`Spending limit`),
			h('p', {}, t`No new ticket starts when it could exceed this.`),
			limit(app)],
		goal.bottleneck && h('p.warn', { key: 'narrow' }, t`${fromProgram(goal.bottleneck)}.`),
		app.remarks.length > 0
			&& h('p.warn', { key: 'remarks' }, t`The plan does not have your ${count(app.remarks.length, 'remark')} yet.`),
		h('h3', {}, t`What they see`),
		seen(info),
		h('p', {}, t`Your project changes only when you put the result in.`),
		h('div.buttons.last', {},
			h('button.primary', { type: 'button', disabled: planning || !info.trusted, onclick: () => app.tell({ do: 'mode', mode: 'running' }) },
				t`Start ${count(Math.min(goal.workers, goal.counts.total), 'agent')}`),
			away,
			h('p.dim', {}, t`${count(goal.counts.total, 'ticket')} for ${who}`,
				goal.budget_usd !== null ? t`, at most ${money(goal.budget_usd)}.` : t`. It costs nothing.`)));
}

function seen(info) {
	const paths = (what, title, list) => list.length > 0 && h('details', {},
		h('summary', {}, title(count(list.length, what))),
		h('ul.paths', {}, list.slice(0, 200).map(path => h('li', { key: path }, h('code', {}, path)))));
	return [
		h('p', {}, t`Agents get your project as it is now, including changes you have not committed.`),
		paths('file', number => t`Also ${number} that git does not track`, info.untracked),
		paths('folder', number => t`And copies of ${number} that git ignores`, info.brought),
		paths('file', number => t`They do not get ${number}`, info.left_out),
		info.destination && h('p', {}, fromProgram(info.destination)),
	];
}
