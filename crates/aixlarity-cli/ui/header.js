// The top of the screen: what this goal is, how it goes, and how to steer it.
// Whatever waits for the user is not here but in the column on the right.

import { call, isAtGitHub, isAway, isGuest } from './api.js';
import { icon } from './appearance.js';
import { choose } from './choice.js';
import { activityButton } from './coordination.js';
import { h } from './dom.js';
import { help } from './help.js';
import { fromProgram, t } from './i18n.js';
import { enoughAgents } from './layout.js';
import { serverNow } from './news.js';
import { goalBilling, refresh } from './offer.js';
import { otherGoals } from './overview.js';
import { searchRequests } from './requests.js';
import { zoom } from './score.js';
import { share } from './share.js';
import { BRAKES, clientSource, count, digits, duration, money, STATES, workEstimate, workload } from './words.js';

export function header(app) {
	const { goal } = app;
	const mine = !isGuest();
	return h('header.head', {},
		mine && h('div.goal-nav', {},
			h('button.back', { type: 'button', onclick: app.close }, icon('back'), t`All goals`),
			otherGoals(app)),
		h('div.name', {},
			h('h1', { title: goal.title }, goal.title),
			h('p', { role: 'status' }, sentence(goal))),
		h('div.dials', {},
			mine && goal.counts.integrated < goal.counts.total && agents(app),
			mine && goal.findings > 0 && findings(app),
			mine && goal.budget_usd !== null && spending(app),
			timeLeft(app),
			mine && steer(app),
			mine && dial(app, 'share', t`Share`, '', () => share(app), t`On another device`),
			dial(app, 'help', '?', '', () => help(app), t`Keys and settings`)),
		h('div.tools', {}, legend(app), views(app)),
		strip(app));
}

function sentence(goal) {
	const more = {
		running: fromProgram(goal.bottleneck),
		finishing: fromProgram(goal.bottleneck),
		paused: fromProgram(goal.mode_reason),
		interrupted: goal.counts.waiting === goal.counts.total
			? t`It did not get to start. Resume tries again`
			: t`Aixlarity ended in the middle. Resume goes on from here`,
		planning: t`An agent reads the project and writes tickets`,
	}[goal.state];
	const state = isGuest() && goal.state === 'needs_you' ? t`Waits for an answer` : STATES[goal.state];
	return [state, more].filter(Boolean).join(t`. `);
}

/** While a plan is made, the program runs, but nobody works on tickets. */
const isGoing = ({ running, mode }) => running && mode !== 'draft';

// ---- dials ----

function dial(app, name, value, label, content, title) {
	const open = app.popover === name;
	const toggle = () => {
		app.popover = open ? undefined : name;
		app.schedule();
	};
	return h(`div.dial.${name}`, { key: name },
		// A sign without words, like the one for help, needs a name that can be heard.
		h('button.opens', { type: 'button', title, 'aria-label': /\p{L}|\d/u.test(value) ? undefined : title, onclick: toggle, 'aria-expanded': String(open) },
			h('strong', {}, value), h('span', {}, label)),
		open && h('div.popover', {}, content()));
}

function agents(app) {
	const { goal } = app;
	const going = isGoing(goal);
	const busy = going ? t`${goal.counts.working} of ${goal.room.agents}` : goal.workers;
	const label = going ? t`agents at work` : goal.workers === 1 ? t`agent` : t`agents`;
	return dial(app, 'agents', busy, label, () => [
		h('h2', {}, t`How many agents at most`),
		going && goal.room.brake
			&& h('p', {}, t`Now ${goal.room.agents} of ${goal.workers}. ${BRAKES[goal.room.brake]}`),
		moreAgents(app),
	]);
}

// Two copies of a project can have identical goal IDs, times and finding
// numbers. Only the request started in this view may populate its panel.
export async function readPanel(app, key, at, request = call) {
	if (app.guest) return;
	const { project, id } = app;
	const estimates = key === 'times';
	const pending = app[key] = { at, list: app[key]?.list };
	const current = () => !app.guest && app.project === project && app.id === id && app[key] === pending;
	try {
		const data = await request(estimates ? 'goals/agents' : 'goals/findings', { goal: id }, project);
		if (current()) pending.list = estimates ? data.times : data;
	} catch {
		if (current()) pending.failed = true;
	}
	if (current()) app.schedule();
}

function tryPanel(app, key, at) {
	return h('button.link', { type: 'button', onclick: () => {
		readPanel(app, key, at);
		app.schedule();
	} }, t`Could not load this information. Try again.`);
}

/** What agents told each other. Whatever is wrong here leads all of them astray. */
function findings(app) {
	const { goal } = app;
	const at = goal.sequence;
	const read = () => {
		if (!app.found || app.found.at !== at) readPanel(app, 'found', at);
		const { found } = app;
		if (found.failed) return tryPanel(app, 'found', at);
		const list = found.list?.filter(finding => finding.holds);
		return [
			h('h2', {}, t`What agents found out`),
			h('p', {}, t`Agents whose files are near read this before they begin.`),
			!list ? h('p.dim', {}, t`Reading…`) : h('ul.findings', {}, list.toReversed().map(finding => h('li', { key: finding.id },
				h('p', {}, finding.failed && h('b', {}, t`Did not work: `), finding.text),
				h('p.dim', {}, [app.rows[app.indexOf(finding.ticket)]?.title, ...finding.files].filter(Boolean).join(' · ')),
				h('button.link', {
					type: 'button', title: t`Nobody is told any more`,
					onclick: () => {
						if (!app.guest && found === app.found && app.goal.sequence === at) {
							app.act('goals/command', { command: { do: 'forget', finding: finding.id } });
						}
					},
				}, t`This is wrong`)))),
		];
	};
	return dial(app, 'findings', goal.findings, goal.findings === 1 ? t`finding` : t`findings`, read);
}

/** The number is chosen by what each number would give. */
export function moreAgents(app) {
	const { goal } = app;
	if (goal.quotas?.length) {
		// The legacy time comparison assumes interchangeable providers and
		// would overpromise when some of the selected programs are capped.
		const requested = goal.requested_workers ?? goal.workers;
		const capacity = goal.quotas.reduce((sum, q) => sum + q.capacity, 0);
		return h('form.team-limit', { onsubmit: event => {
			event.preventDefault();
			const count = event.currentTarget.elements.workers.valueAsNumber;
			// Editing the ceiling is independent of an owner's decision
			// to use a fixed or an adaptive limit.
			app.tell({ do: 'workers', count, exactly: Boolean(goal.exactly) });
		} },
			h('div.limit', {},
				h('label', {}, t`Up to `, h('input', {
					name: 'workers', type: 'number', min: 1, max: 100, required: true,
					value: String(requested),
				})),
				h('button', { type: 'submit' }, t`Set`)),
			capacity < requested && h('p.dim', {}, t`The current service limits add up to ${count(capacity, 'agent')}.`),
			goal.exactly && h('p.dim', {}, t`Automatic slowdowns are off. Service and spending limits still apply.`));
	}
	if (!app.times || app.times.at !== app.forecast.at) readPanel(app, 'times', app.forecast.at);
	if (app.times.failed) return tryPanel(app, 'times', app.forecast.at);
	const all = app.times.list;
	if (!all?.length) {
		return h('p', {}, t`Counting…`);
	}
	const known = app.forecast.pace.basis > 0;
	const longest = Math.max(1, ...all.map(([, time]) => time));
	const now = (all.findLast(([agents]) => agents <= goal.workers) ?? all[0])[1];
	const enough = enoughAgents(all);
	// A few more than enough show that they are of no use; 100 of them show no more.
	const times = all.filter(([agents], i) => agents <= Math.max(enough, goal.workers) || all[i - 3]?.[0] <= enough);
	const says = time => known
		? t`about ${duration(time)}`
		: time === now ? t`as long as now` : t`${Math.round(100 * time / Math.max(1, now))} % of the time`;
	const choose = (count, exactly = goal.exactly) => app.tell({ do: 'workers', count, exactly });
	return [
		h('div.choices', { role: 'group', 'aria-label': t`Agents at the same time` },
			times.map(([number, time]) => h('button', {
				key: number, type: 'button',
				class: [number === goal.workers && 'chosen', number > enough && 'more'].filter(Boolean).join(' '),
				'aria-label': `${count(number, 'agent')}, ${says(time)}`,
				title: `${count(number, 'agent')}: ${says(time)}`,
				onclick: () => choose(number),
			},
				h('i', { style: { height: `${Math.max(2, 72 * time / longest).toFixed(1)}px` } }),
				h('span', {}, number)))),
		h('p', {}, enough < all.at(-1)[0]
			? t`More than ${count(enough, 'agent')} would not finish sooner: tickets wait for each other${goal.budget_usd === null ? '' : t` or for the budget`}.`
			: t`The bars show the time that is left.`),
		goal.running && h('label.exactly', {},
			h('input', { type: 'checkbox', checked: goal.exactly, onchange: event => choose(goal.workers, event.target.checked) }),
			h('span', {}, t`Always this many, even while results fail or wait`)),
		!known && h('p.dim', {}, t`Compared by the plan alone. Real times come with the first finished ticket.`),
	];
}

function spending(app) {
	const { goal } = app;
	const spent = `${goal.estimated ? '≈ ' : ''}${money(goal.spent_usd)}`;
	const source = clientSource(goal);
	return dial(app, 'money', source ?? spent, source ? t`Workload limit` : t`of ${money(goal.budget_usd)}`, () => [
		h('h2', {}, source ? t`Workload limit` : t`Spending limit`),
		source && h('p', {}, t`Workload used · ${workload(goal.spent_usd, goal.budget_usd)}`),
		source && h('p', {}, workEstimate(goal)),
		h('p', {}, t`No new ticket starts when it could exceed this.`),
		limit(app),
		goal.estimated && h('p.dim', {}, t`An agent was cut off before it reported its cost, so the sum is an estimate.`),
	]);
}

/** Also used by the decision about a reached limit. */
export function limit(app) {
	const save = event => {
		event.preventDefault();
		const usd = Number(new FormData(event.target).get('usd'));
		if (usd > 0) {
			app.tell({ do: 'budget', usd });
		}
	};
	return h('form.limit', { onsubmit: save },
		h('label', {}, t`US$ `, h('input', {
			name: 'usd', type: 'number', min: '0', step: 'any', required: true,
			value: String(app.goal.budget_usd ?? ''),
		})),
		h('button', { type: 'submit' }, t`Set`));
}

export function timeLeft(app) {
	const { goal, forecast } = app;
	if (!isGoing(goal) || !forecast || goal.counts.integrated === goal.counts.total) {
		return null;
	}
	// The timeline can still show eligible tickets when others have no
	// start. A duration for that subset is not a finish time for the goal.
	if (forecast.unaffordable > 0 || goal.counts.held || goal.mode === 'draining' || goal.request?.stage === 'busy') {
		const why = t`Some work is on hold or cannot be scheduled yet. A finish time is unavailable.`;
		return h('div.dial.still', { title: why, 'aria-label': why },
			h('strong', {}, t`Unknown`), h('span', {}, t`time left`));
	}
	if (forecast.pace.basis === 0) {
		return h('div.dial.still', { title: t`Comes with the first finished ticket` },
			h('strong', {}, '…'), h('span', {}, t`time left`));
	}
	const left = forecast.at + forecast.finish - serverNow(app);
	const waits = goal.counts.blocked > 0 ? t`left, if you answer now` : t`left`;
	return h('div.dial.still', { title: t`Based on ${count(forecast.pace.basis, 'finished ticket')}` },
		h('strong', {}, left > 0 ? `≈ ${duration(left)}` : t`Updating`),
		h('span', {}, left > 0 ? waits : t`time left`));
}

// ---- pause, resume, stop ----

function steer(app) {
	const { goal } = app;
	const mode = mode => () => app.tell({ do: 'mode', mode });
	switch (goal.state) {
		case 'running':
		case 'finishing':
			return h('div.steer', {},
				h('button', { type: 'button', onclick: mode('paused') }, t`Pause`),
				dial(app, 'stop', '▾', '', () => [
					goal.state === 'running'
						? choice(t`Finish what is started`, t`No new tickets. Agents at work go on until they are done.`, mode('draining'))
						: choice(t`Go on with all tickets`, t`New tickets start again.`, mode('running')),
					choice(t`Pause`, t`Agents stop now and keep their work for later.`, mode('paused')),
					choice(t`Stop now`, t`Ends everything at once. Unfinished tickets start again when you resume.`, mode('stopped')),
				], t`Other ways to stop`));
		case 'stopping':
			return h('button', { type: 'button', disabled: true }, t`Stopping…`);
		case 'interrupted':
		case 'paused':
		case 'stopped':
			if (goal.funding === 'api') return dial(app, 'resume', t`Resume`, '', () => [
				goalBilling(app),
				h('button.primary', { type: 'button', disabled: !app.executors || !!app.checking || !!app.keying,
					onclick: mode('running') }, t`Resume`),
			]);
			return h('button.primary', { type: 'button', onclick: mode('running') }, t`Resume`);
		default:
			return null;
	}
}

function choice(title, text, onclick) {
	return h('button.choice', { type: 'button', onclick }, h('strong', {}, title), h('span', {}, text));
}

// ---- legend and views ----

const LEGEND = [
	['working', t`working`, ['working']],
	['claimed', t`being checked`, ['claimed']],
	['verified', t`being integrated`, ['verified']],
	['blocked', t`tickets need attention`, ['asking', 'parked'], t`ticket needs attention`],
	['waiting', t`waiting`, ['waiting']],
	['held', t`on hold`, ['held']],
	['suggested', t`suggested`, ['suggested']],
	['integrated', t`integrated`, ['integrated']],
];
/** Shown only if there are any. */
const RARE = new Set(['blocked', 'held', 'suggested']);

/** What the fills mean, how many there are, and a way to see only those. */
function legend(app) {
	const suggested = app.goal.request?.add.length ?? 0;
	return h('ul.legend', {}, LEGEND.map(([name, many, stages, one = many]) => {
		const number = name === 'suggested' ? suggested : app.goal.counts[name];
		const on = app.only === stages;
		if (RARE.has(name) && number === 0 && !on) {
			return null;
		}
		const toggle = () => {
			app.only = on ? undefined : stages;
			app.schedule();
		};
		return h('li', { key: name },
			h('button', { type: 'button', class: on && 'on', 'aria-pressed': String(on), onclick: toggle },
				h(`i.swatch.${stages[0]}`, {}), h('b', {}, digits(number)), ` ${name === 'blocked' && isGuest() ? t`wait for an answer` : number === 1 ? one : many}`));
	}), activityButton(app));
}

function views(app) {
	const show = view => () => app.see(view);
	const search = event => {
		app.filter = event.target.value;
		app.schedule();
	};
	const found = (app.filter.trim() || app.only || app.dispatchFilter)
		&& app.rows.flatMap((row, index) => app.matches(row) ? [index] : []);
	return h('div.views', {},
		h('input.filter', {
			type: 'search', placeholder: t`Find a ticket  /`, 'aria-label': t`Find a ticket`,
			value: app.filter, oninput: search,
		}),
		found && (found.length > 0
			? h('button.link', { key: 'found', type: 'button', onclick: () => choose(app, found) }, t`Select ${count(found.length, 'ticket')}`)
			: h('span.dim', { key: 'found' }, t`None found`)),
		!isGuest() && app.goal.mode !== 'draft' && found && searchRequests(app, found),
		app.view === 'timeline' && h('span.group', { role: 'group', 'aria-label': t`Zoom` },
			h('button', { type: 'button', onclick: () => zoom(app, 0.5), disabled: app.zoom <= 1, title: t`See more`, 'aria-label': t`See more` }, '−'),
			h('button', { type: 'button', onclick: () => zoom(app, 0), disabled: app.zoom <= 1, title: t`See everything` }, t`Fit`),
			h('button', { type: 'button', onclick: () => zoom(app, 2), title: t`See less, but larger`, 'aria-label': t`See less, but larger` }, '+')),
		h('span.group', { role: 'group', 'aria-label': t`View` },
			h('button', { type: 'button', 'data-view': 'timeline', class: app.view === 'timeline' && 'on', onclick: show('timeline') }, t`Timeline`),
			h('button', { type: 'button', 'data-view': 'list', class: app.view === 'list' && 'on', onclick: show('list') }, t`List`),
			h('button', { type: 'button', 'data-view': 'team', class: app.view === 'team' && 'on', onclick: show('team') }, t`Team`)));
}

// ---- messages ----

/** One line about what just happened or went wrong; it stays until it is read. */
export function strip(app) {
	const dismiss = () => {
		app.problem = app.message = undefined;
		app.unheard = false;
		app.schedule();
	};
	if (app.lost || app.unheard) {
		// GitHub forgets after some hours who may open a codespace. A page that is
		// open already still hears from there, but cannot say anything.
		return h('div.strip.bad', { key: 'lost', role: 'alert' },
			h('p', {},
				app.unheard && t`No confirmation received. `,
				app.lost && isAway() && !isAtGitHub() ? t`Aixlarity does not answer. The computer it runs on may sleep, or the way there is closed. Trying again…` : isAtGitHub()
					? t`GitHub may want you to sign in again: reload this page. If the codespace has stopped, open it again on GitHub.`
					: app.lost ? t`Aixlarity does not answer any more. Is it still running? Trying again…` : t`Check the current state before trying again.`),
			isAway() && h('button', { type: 'button', onclick: () => location.reload() }, t`Reload`),
			!app.lost && h('button', { type: 'button', onclick: dismiss }, t`Close`));
	}
	if (app.problem) {
		const watched = () => app.tell({ do: 'mode', mode: 'running' }, { accept_failed_probe: true });
		return h('div.strip.bad', { role: 'alert' },
			h('pre', {}, fromProgram(app.problem)),
			!app.guest && app.problem.includes('API key changed') &&
				h('button', { type: 'button', disabled: !!app.checking, onclick: () => refresh(app) }, t`Check again`),
			app.problem.includes('--accept-failed-probe')
				&& h('button', { type: 'button', onclick: watched }, t`Start anyway and watch`),
			h('button', { type: 'button', onclick: dismiss }, t`Close`));
	}
	return app.message && h('p.strip', { role: 'status' }, fromProgram(app.message));
}
