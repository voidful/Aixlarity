// Before a goal runs: saying what should be done, looking at the plan, and what to
// know before many agents see the project.

import { allocation, dashboard, goalMode } from './allocation.js';
import { icon } from './appearance.js';
import { isPlanning, plannerDoes, stopPlanning } from './desk.js';
import { h } from './dom.js';
import { limit, moreAgents, strip } from './header.js';
import { masthead } from './help.js';
import { fromProgram, jsonLocation, language, place, t } from './i18n.js';
import { decision, deletion } from './needs.js';
import { serverNow } from './news.js';
import { key, obstacle } from './offer.js';
import { checkAttention, overview } from './overview.js';
import { launchOversight } from './oversight.js';
import { forServer, pictures, readable, takes, waiting } from './pictures.js';
import { assignments, teamPicker } from './team.js';
import { prose } from './prose.js';
import { agents, bytes, count, digits, duration, money, othersHere, reviewerName, STATES } from './words.js';

export function locked() {
	const open = event => {
		event.preventDefault();
		const text = new FormData(event.target).get('link').trim();
		event.target.reset();
		// The page looks at its address again. This part never goes to a server.
		location.hash = text.match(/enter=.*/)?.[0] ?? `enter=${text}`;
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
	const name = workspace.workspace.split(/[\\/]/).filter(Boolean).at(-1);
	return h('main.start.setup', {},
		masthead(launchOversight(app), app), strip(app),
		h('div.where', {},
			h('button.link', { type: 'button', onclick: () => app.go(), title: t`All projects` }, icon('back'), t`Projects`),
			name && h('b.project-name', { title: workspace.workspace }, name),
			h('span.mono', { title: workspace.workspace }, workspace.workspace)),
		overview(app),
		h('h1', {}, t`What should be done?`),
		!workspace.trusted && trust(app),
		wish(app),
		goals.length > 0 && [
			h('h2', {}, t`Goals`),
			h('ul.goals', {}, goals.map(goal => entry(app, goal))),
			onDisk(app)],
		h('h2', {}, t`Other ways to begin`),
		h('p', {}, t`The demo shows 30 tickets and 10 pretend agents that follow a script. No AI, no login, no cost. `,
			h('button.link', { type: 'button', onclick: () => create(app, 'goals/demo', { language }) }, t`Open the demo`)),
		goalFiles(app, files),
		pasteTickets(app));
}

// A textarea normalises line endings to LF. Select the reported line, not
// a byte offset that could cut a Chinese character or surrogate pair in two.
export function lineRange(value, line) {
	if (!Number.isSafeInteger(line) || line < 1) return;
	let start = 0;
	for (let i = 1; i < line; i++) {
		start = value.indexOf('\n', start) + 1;
		if (!start) return;
	}
	const stop = value.indexOf('\n', start);
	return [start, stop < 0 ? value.length : stop];
}

function selectLine(field, line) {
	const range = lineRange(field.value, line);
	if (!range) return;
	field.focus({ preventScroll: true });
	field.setSelectionRange(...range);
	field.scrollTop = (line - 0.5) * parseFloat(getComputedStyle(field).lineHeight) - field.clientHeight / 2;
	field.scrollLeft = 0;
	field.scrollIntoView({ block: 'nearest' });
}

// A large project can take several seconds to snapshot. Keep a request
// marker for this form even if another command changes app.busyWith.
async function importPlan(app, input, onProblem) {
	if (app.importRequest) return;
	const request = app.importRequest = { path: input.path };
	app.schedule();
	try {
		const answer = await app.act('goals/create', input, app.project, onProblem);
		if (answer && app.importRequest === request) app.open(answer.goal.id);
	} finally {
		if (app.importRequest === request) {
			app.importRequest = undefined;
			app.schedule();
		}
	}
}

const preparing = () => t`Checking tickets and preparing the plan. Its agents have not started.`;

function pasteTickets(app) {
	const problem = app.importProblem;
	const line = jsonLocation(problem)?.line;
	const busy = Boolean(app.importRequest);
	async function submit(event) {
		event.preventDefault();
		if (app.importRequest) return;
		const field = event.currentTarget.elements.namedItem('json');
		const json = field.value;
		app.importProblem = undefined;
		await importPlan(app, { json }, error => {
			// A delayed response cannot identify a line in a newer draft.
			if (field.isConnected && field.value === json) app.importProblem = error;
		});
	}
	return h('details.paste', { key: 'paste-tickets' },
		h('summary', {}, t`Paste tickets as JSON`),
		h('form', { onsubmit: submit },
			h('textarea', {
				name: 'json', rows: 10, required: true, wrap: 'off', spellcheck: 'false',
				readonly: busy, 'aria-label': t`Goal as JSON`,
				'aria-invalid': problem ? 'true' : undefined,
				'aria-describedby': problem ? 'import-problem' : undefined,
				oninput: () => {
					if (!app.importProblem) return;
					app.importProblem = undefined;
					app.schedule();
				},
			}),
			problem && h('div.import-problem', { key: 'issue' },
				h('p.bad', { role: 'alert', id: 'import-problem' }, fromProgram(problem)),
				line > 0 && h('button', { type: 'button', onclick: event =>
					selectLine(event.currentTarget.form.elements.namedItem('json'), line),
				}, t`Select line ${digits(line)}`)),
			h('button', { type: 'submit', key: 'submit', disabled: busy }, t`Show the plan`),
			busy && !app.importRequest.path && h('p.dim', { role: 'status', key: 'preparing' }, preparing())));
}

// ---- in the user's own words ----

function choices(app) {
	const { wish } = app;
	// Asking every program whether it is ready takes a moment.
	const offers = app.executors ?? [{ id: wish.executor, models: [] }];
	const offer = offers.find(({ id }) => id === wish.executor) ?? {
		id: wish.executor, models: [], problem: { says: t`${agents(wish.executor)} is unavailable. Choose another agent.` },
	};
	const peer = offers.find(({ id }) => id === wish.reviewer);
	const missingPeer = Boolean(wish.reviewer && !peer);
	const team = wish.team ?? [];
	const partners = team.map(id => offers.find(agent => agent.id === id));
	const unavailable = partners.some(one => !one || one.problem);
	const same = peer && peer.id === wish.executor;
	const authorModel = wish.model.trim().toLowerCase();
	const peerModel = wish.reviewer_model.trim().toLowerCase();
	const invalidPair = peer && ((same && (!authorModel || !peerModel)) || (authorModel && authorModel === peerModel));
	const service = id => id === 'antigravity' ? 'gemini' : id;
	const shared = Boolean(wish.supervise && peer && service(peer.id) === service(wish.executor));
	const costs = wish.executor !== 'fake';
	const disabled = Boolean(!app.executors || offer.problem || !app.workspace.trusted ||
		unavailable || invalidPair || shared || peer?.problem || missingPeer || wish.submitting);
	return { offers, offer, peer, missingPeer, team, partners, same, shared, invalidPair, costs, disabled };
}

function wish(app) {
	const { wish } = app;
	const { offers, offer, peer, missingPeer, team, partners, same, shared, invalidPair, costs, disabled } = choices(app);
	const set = name => event => {
		wish[name] = event.target.value;
		app.schedule();
	};
	const submit = async event => {
		event.preventDefault();
		// A keypress may submit before the next animation frame. Read the
		// current selection again, including any newly unavailable partners.
		const { disabled, peer, team, costs } = choices(app);
		if (disabled) {
			return;
		}
		const { text, executor, model, planning_model, usd } = wish;
		wish.submitting = true;
		app.schedule();
		let answer;
		try {
			answer = await create(app, 'goals/plan', {
				text, executor, team, ...allocation(app),
				model: model.trim() || null,
				planning_model: planning_model.trim() || null,
				supervise: Boolean(peer && wish.supervise),
				reviewer: peer ? { executor: peer.id, model: wish.reviewer_model.trim() || null } : null,
				budget_usd: costs ? Number(usd) : null,
				folders: wish.folders,
				pictures: forServer(waiting(app, 'wish')),
			});
		} finally {
			wish.submitting = false;
			app.schedule();
		}
		if (answer) {
			wish.text = '';
			wish.folders = [];
			wish.goalMode = false;
			wish.limits = undefined;
			wish.team = [];
			wish.supervise = false;
			wish.reviewer = '';
			wish.reviewer_model = '';
			app.parts = undefined;
			app.pictures.wish = [];
		}
	};
	const choose = event => {
		// Reset the author's model names without silently dropping supervision.
		const previous = wish.executor;
		Object.assign(wish, { executor: event.target.value, model: '', planning_model: '' });
		// Promoting a member of the selected team should keep all its members.
		wish.team = team.map(id => id === wish.executor ? previous : id);
		if (wish.executor === 'fake') {
			wish.team = [];
			Object.assign(wish, { reviewer: '', reviewer_model: '', supervise: false });
		}
		app.keying = undefined;
		app.schedule();
	};
	const choosePeer = event => {
		Object.assign(wish, { reviewer: event.target.value, reviewer_model: '' });
		if (!wish.reviewer) wish.supervise = false;
		app.schedule();
	};
	const pick = (name, label, none, { id, models } = offer) => h('label', { key: `${name}-${id}` }, h('span', {}, label),
		models.length > 0 || !app.executors
			? h('select', { value: wish[name], onchange: set(name) },
				h('option', { value: '' }, none), models.map(model => h('option', { key: model, value: model }, model)))
			: h('input', { value: wish[name], placeholder: none, spellcheck: 'false', autocomplete: 'off', oninput: set(name) }));
	const { problem } = offer;
	const untrusted = !app.workspace.trusted && t`Say first whether you trust this project.`;
	return h('form.wish', { onsubmit: submit },
		h('textarea', {
			name: 'text', rows: 3, required: true, value: wish.text, oninput: set('text'),
			placeholder: t`Add a search to the recipe pages. It should find ingredients too, and work without JavaScript.`,
			'aria-label': t`What should be done?`, ...takes(app, 'wish'),
		}),
		h('div.extras', {}, pictures(app, 'wish'), costs && examples(app)),
		ADDRESS.test(wish.text.trim()) ? fromAddress(app) : app.workspace.github && issues(app),
		teamPicker(app),
		costs && goalMode(app),
		h('div.fields', {},
			h('label', {}, h('span', {}, t`Who does it`),
				h('select', { value: wish.executor, onchange: choose },
					!offers.includes(offer) && h('option', { value: offer.id, disabled: true }, agents(offer.id)),
					offers.map(({ id }) => h('option', { key: id, value: id }, agents(id))))),
			costs && pick('model', t`Model`, t`its default`),
			costs && pick('planning_model', t`Model for the plan`, t`the same`),
			costs && h('label', { key: 'reviewer' }, h('span', {}, t`Peer review`),
				h('select', { value: wish.reviewer, 'data-reviewer': true, onchange: choosePeer },
					h('option', { value: '' }, t`Off`),
					missingPeer && h('option', { value: wish.reviewer, disabled: true }, agents(wish.reviewer)),
					offers.filter(({ id }) => id !== 'fake').map(({ id }) => h('option', { key: id, value: id }, agents(id))))),
			peer && pick('reviewer_model', t`Review model`, t`its default`, peer),
			costs && h('label', { key: 'usd' }, h('span', {}, t`At most US$`), h('input', {
				type: 'number', min: '0.01', step: 'any', required: true, value: wish.usd, oninput: set('usd'),
				title: t`For the whole goal, plan included. Counted at API prices, also with a subscription.`,
			})),
			h('button.primary', { type: 'submit', disabled }, wish.submitting ? t`Reading…` : t`Plan it`, icon('arrow'))),
		partners.map((one, index) => !one
			? h('p.warn', { key: team[index], role: 'alert' }, t`${agents(team[index])} is unavailable. Remove it or try again.`)
			: one.id !== peer?.id && h('div.partner', { key: one.id },
				one.problem && obstacle(app, one),
				one.destination && h('p.dim', {}, fromProgram(one.destination)),
				one.key_from && (one.problem || one.has_key) && key(app, one))),
		missingPeer && h('p.warn', { role: 'alert' }, t`The selected reviewer is unavailable. Choose another agent.`),
		peer && h('div.peer', { key: 'peer' },
			h('label.supervise', {},
				h('input', { type: 'checkbox', name: 'supervise', checked: Boolean(wish.supervise),
					onchange: event => { wish.supervise = event.target.checked; app.schedule(); } }),
				h('strong', {}, t`Mutual supervision across providers`)),
			h('p', {}, t`Check for missing data, weakened tests and rule changes locally. A high risk waits for your decision even if the reviewer agrees.`),
			shared && h('p.warn', { role: 'alert' }, t`Choose a different provider. Gemini and Antigravity share a provider.`),
			!shared && invalidPair && h('p.warn', { role: 'alert' }, t`Choose two different models or a different agent for peer review.`),
			wish.supervise ? h('p', {}, t`The reviewer receives the request, changes and check results in a separate session. Both agents use the ticket budget.`)
				: h('p', {}, t`${agents(peer.id)} reviews each ticket after checks pass. The main agent reviews its tickets. Both see the project and share the spending limit.`),
			!same && peer.destination && h('p.dim', {}, fromProgram(peer.destination)),
			!same && peer.problem && obstacle(app, peer),
			!same && peer.key_from && key(app, peer)),
		parts(app),
		problem ? obstacle(app, offer, h('p.dim', {}, t`To look around without it: `,
			h('button.link', { type: 'button', onclick: () => create(app, 'goals/demo', { language }) }, t`Open the demo`))) : untrusted
			? h('p.warn', { key: 'problem' }, untrusted)
			: h('p.dim', { key: 'hint' }, costs
				? t`An agent reads your project, also what you have not committed, and cuts this into tickets. You see them before the work starts.`
				: t`Pretend agents need no AI and cost nothing: every line becomes a ticket, and each agent writes one note.`),
		!problem && costs && !peer && !team.length && h('p.dim', { key: 'price' }, whatTicketsCost(app.workspace.prices?.[wish.executor], Number(wish.usd)),
			t`Near the limit no new ticket starts, and you decide. It counts API prices, also with a subscription.`),
		!problem && offer.destination && h('p.dim', { key: 'destination' }, fromProgram(offer.destination)),
		offer.key_from && key(app, offer));
}

/** A limit is hard to name without a number to go by. */
function whatTicketsCost(price, limit) {
	if (!price) {
		return '';
	}
	const { tickets, own, low_usd: low, high_usd: high } = price;
	const known = own
		? t`Of your last ${count(tickets, 'ticket')} here, most cost ${money(low)} to ${money(high)} each. `
		: t`In our own trials with Claude, small tickets cost ${money(low)} to ${money(high)} each; larger ones cost more. `;
	const enough = Math.floor(limit / high);
	return [known, enough > 0 && t`${money(limit)} is enough for about ${count(enough, 'ticket')}. `];
}

/** The same once there is a plan. */
function likely(app) {
	const { goal, info: { price } } = app;
	if (!price) {
		return false;
	}
	const at = usd => goal.spent_usd + goal.counts.total * usd;
	const from = price.own ? t`going by your last ${count(price.tickets, 'ticket')} here` : t`going by our own trials with small tickets`;
	return [
		h('p', { key: 'likely' }, t`Likely ${money(at(price.low_usd))} to ${money(at(price.high_usd))}, ${from}.`),
		at(price.high_usd) > goal.budget_usd && h('p.warn', { key: 'short' }, t`The limit might be reached before all tickets are done. You can raise it then, too.`)];
}

/** Wishes that fall into many parts, which is where many agents help. */
const EXAMPLES = [
	[t`Add tests`, t`Write tests for every module that has none, one ticket for each module.`],
	[t`Resolve TODOs`, t`Do what the TODO comments in the code ask for, one ticket for each.`],
	[t`Write docs`, t`Write a page of documentation for every command, with examples that work.`],
];

function examples(app) {
	// Keep the row in place when typing, and never replace a draft with a template.
	return h('ul.examples', { key: 'examples', 'aria-label': t`Suits many agents` },
		h('li.dim', { key: 'title' }, t`Suits many agents:`),
		EXAMPLES.map(([label, text]) => h('li', { key: text },
			h('button', { type: 'button', title: text, onclick: () => {
				const draft = app.wish.text;
				fill(app, draft ? draft + '\n' + text : text);
			} }, label))));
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

/** Of an issue on GitHub, or on any GitLab. */
const ADDRESS = /^https?:\/\/[^\s/]+\/\S+\/(issues|work_items)\/\d+\S*$/;

/** The same for an issue whose address somebody has at hand, wherever it is kept. */
function fromAddress(app) {
	const take = async () => {
		const answer = await app.act('goals/issue_at', { address: app.wish.text.trim() });
		if (answer) {
			fill(app, answer.text);
			app.report(t`Somebody else may have written this. Read it before you let an agent work on it.`);
		}
	};
	return h('p', { key: 'issues' }, h('button', { type: 'button', onclick: take },
		app.busyWith === 'goals/issue_at' ? t`Reading…` : t`Get the text of this issue`));
}

/**
 * In a very large project most files have nothing to do with the wish. An agent with
 * only the part that matters starts sooner and does not get lost.
 */
function parts(app) {
	const { parts: found, wish } = app;
	const show = async () => {
		app.parts = [];
		app.parts = (await app.act('goals/folders'))?.folders;
		app.schedule();
	};
	if (!found) {
		return h('p.dim', { key: 'parts' }, h('button.link', { type: 'button', onclick: show }, t`Give agents only some folders`),
			t` of a large project`);
	}
	const turn = (path, on) => {
		wish.folders = found.map(folder => folder.path).filter(other => other === path ? on : wish.folders.includes(other));
		app.schedule();
	};
	const all = () => {
		wish.folders = [];
		app.parts = undefined;
		app.schedule();
	};
	return h('fieldset.parts', { key: 'parts' },
		h('legend', {}, wish.folders.length > 0
			? t`Agents get ${count(wish.folders.length, 'folder')} and the files at the top`
			: t`Agents get the whole project. Choose the folders that matter:`),
		found.length === 0 && h('p.dim', { key: 'none' }, app.busyWith === 'goals/folders' ? t`Reading…` : t`This project has no folders.`),
		h('ul', {}, found.map(({ path, files }) => h('li', { key: path }, h('label', {},
			h('input', { type: 'checkbox', checked: wish.folders.includes(path), onchange: event => turn(path, event.target.checked) }),
			h('span.mono', {}, path), ' ', h('span.dim', {}, count(files, 'file')))))),
		h('button.link', { type: 'button', onclick: all }, t`Give them all of it`));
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
	const decisions = goal.needs.length || Number(checkAttention(goal));
	const done = counts.total > 0 ? t`${digits(counts.integrated)} of ${digits(counts.total)} integrated` : t`no tickets yet`;
	return h('li', { key: goal.id },
		h('button', { type: 'button', onclick: () => app.open(goal.id) },
			h('b', {}, goal.title),
			h('span.dim', {}, `${STATES[goal.state]} · ${done} · ${day(goal.updated_at, app.workspace.at)}${app.sizes[goal.id] ? ` · ${bytes(app.sizes[goal.id])}` : ''}`),
			h('i.share', {}, h('i', { style: { width: share } }))),
		decisions > 0 && !goal.accepted && h('b.number', { title: t`Needs you` }, decisions));
}

/** Agents leave more behind than one would think. */
function onDisk({ sizes }) {
	const all = Object.values(sizes).reduce((sum, size) => sum + size, 0);
	return all > 0 && h('p.dim', { key: 'disk' },
		t`Together they take ${bytes(all)} of your disk. To delete one, open it: the button is at the bottom right.`);
}

function day(at, now = Date.now()) {
	const date = new Date(at);
	const today = date.toDateString() === new Date(now).toDateString();
	return today
		? date.toLocaleTimeString(place, { hour: '2-digit', minute: '2-digit' })
		: date.toLocaleDateString(place, { month: 'short', day: 'numeric' });
}

function goalFiles(app, files) {
	return files?.length > 0 && h('ul.goals', { key: 'files' }, files.map(file => h('li', { key: file.path },
		h('button', { type: 'button', disabled: Boolean(file.error || app.importRequest), onclick: () => importPlan(app, { path: file.path }) },
			h('b', {}, file.title ?? file.path),
			h('span.dim', {}, fromProgram(file.error) ?? `${count(file.tickets, 'ticket')} · ${file.path}`)),
		app.importRequest?.path === file.path && h('span.dim', { role: 'status' }, preparing()))));
}

// ---- the plan ----

/** In place of the picture, as long as there is nothing to draw. */
export function blank(app) {
	const { goal } = app;
	const { request } = goal;
	return h('div.blank', { key: 'blank' },
		request && h('blockquote', {}, readable(request.text)),
		isPlanning(goal)
			? h('div', { key: 'busy', role: 'status' },
				h('p', {}, t`An agent reads the project and cuts this into tickets.`),
				h('p.doing', {}, plannerDoes(request)),
				h('p.dim', {}, duration(serverNow(app) - (request.since ?? request.at)),
					request.deadline && t` of at most ${duration(request.deadline - request.since)}`))
			: h('p.dim', { key: 'none' }, t`No tickets yet. Say below what should be done, or write one yourself.`));
}

/** Many agents fill a small disk, and then nothing on this computer can save any more. */
function copies({ goal, info: { room } }) {
	if (!room) {
		return false;
	}
	const { copy_bytes: copy, free_bytes: free } = room;
	const all = copy * Math.min(goal.workers, goal.counts.total);
	return h('p', { key: 'copies', class: all > free / 2 ? 'warn' : 'dim' },
		t`Every agent gets a copy of the project, about ${bytes(copy)}. ${bytes(free)} are free on this disk.`);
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
			dashboard(app),
			seen(info),
			h('div.buttons', {},
				planning && h('button', { key: 'stop', type: 'button', onclick: () => stopPlanning(app) }, t`Stop`), away));
	}
	// Theirs alone would hide that somebody else gets to see the project, too.
	const own = [agents(goal.executor), info.model].filter(Boolean).join(', ');
	const who = [own, ...othersHere(app).map(agents)].join(' + ');
	const firstBatch = goal.quotas?.reduce((sum, q) => sum + (q.next ?? 0), 0);
	const note = goal.request?.stage === 'adopted' && goal.request.note;
	return h('aside.side', { key: 'before', 'aria-label': t`Before it starts` },
		h('h2', {}, t`Before it starts`),
		!info.trusted && trust(app),
		decisions,
		note && h('div.says', {}, prose(note)),
		dashboard(app),
		assignments(app),
		h('h3', {}, t`Agents at the same time`),
		h('div.at-once', {}, moreAgents(app)),
		copies(app),
		goal.budget_usd !== null && [
			h('h3', {}, t`Spending limit`),
			likely(app),
			h('p', {}, t`No new ticket starts when it could exceed this.`),
			limit(app)],
		goal.bottleneck && h('p.warn', { key: 'narrow' }, t`${fromProgram(goal.bottleneck)}.`),
		app.remarks.length > 0
			&& h('p.warn', { key: 'remarks' }, t`The plan does not have your ${count(app.remarks.length, 'remark')} yet.`),
		goal.reviewer && [
			h('h3', {}, goal.supervise ? t`Mutual supervision across providers` : t`Peer review`),
			goal.supervise && h('p', {}, t`Check for missing data, weakened tests and rule changes locally. A high risk waits for your decision even if the reviewer agrees.`),
			h('p', {}, t`${reviewerName(goal.reviewer)} reviews the changes before integration. If it does the work, ${own} reviews it. Both use the ticket budget.`)],
		h('h3', {}, t`What they see`),
		seen(info),
		h('p', {}, t`Your project changes only when you put the result in.`),
		h('div.buttons.last', {},
			h('button.primary', { type: 'button', disabled: planning || !info.trusted, onclick: () => app.tell({ do: 'mode', mode: 'running' }) },
				firstBatch === 0 ? t`Start when ready`
					: t`Start ${count(firstBatch ?? Math.min(goal.workers, goal.counts.total), 'agent')}`),
			away,
			h('p.dim', {}, t`${count(goal.counts.total, 'ticket')} for ${who}`,
				goal.budget_usd !== null ? t`, at most ${money(goal.budget_usd)}.` : t`. It costs nothing.`)));
}

function seen(info) {
	const paths = (what, title, list) => list.length > 0 && h('details', {},
		h('summary', {}, title(count(list.length, what))),
		h('ul.paths', {}, list.slice(0, 200).map(path => h('li', { key: path }, h('code', {}, fromProgram(path))))));
	return [
		h('p', {}, info.folders.length > 0
			? t`Agents get only the folders ${info.folders.join(', ')} and the files at the top, as they are now, including changes you have not committed.`
			: t`Agents get your project as it is now, including changes you have not committed.`),
		info.rules.length > 0 && h('p', { key: 'rules' }, t`Every agent is told to keep to ${info.rules.slice(0, 3).join(', ')}.`),
		info.services.length > 0 && h('p', { key: 'services' }, t`Every check starts for itself: ${info.services.join(', ')}.`),
		paths('submodule', number => t`And the files of ${number}, to read and to build`, info.submodules),
		paths('file', number => t`Also ${number} that git does not track`, info.untracked),
		paths('folder', number => t`And copies of ${number} that git ignores`, info.brought),
		paths('file', number => t`They do not get ${number}`, info.left_out),
		info.destinations.map(text => h('p', { key: text }, fromProgram(text))),
	];
}
