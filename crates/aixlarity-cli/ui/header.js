// The top of the screen: what this goal is, how it goes, and how to steer it.
// Whatever waits for the user is not here but in the column on the right.

import { call, isAway } from './api.js';
import { choose } from './choice.js';
import { h } from './dom.js';
import { enoughAgents } from './layout.js';
import { zoom } from './score.js';
import { BRAKES, count, digits, duration, money, STATES } from './words.js';

export function header(app) {
	const { goal } = app;
	return h('header.head', {},
		h('button.back', { type: 'button', onclick: app.close, title: 'All goals' }, 'Goals'),
		h('div.name', {},
			h('h1', { title: goal.title }, goal.title),
			h('p', { role: 'status' }, sentence(goal))),
		h('div.dials', {},
			goal.counts.integrated < goal.counts.total && agents(app),
			goal.findings > 0 && findings(app),
			goal.budget_usd !== null && spending(app),
			timeLeft(app),
			steer(app)),
		h('div.tools', {}, legend(app), views(app)),
		strip(app));
}

function sentence(goal) {
	const more = {
		running: goal.bottleneck,
		finishing: goal.bottleneck,
		paused: goal.mode_reason,
		interrupted: goal.counts.waiting === goal.counts.total
			? 'It did not get to start. Resume tries again'
			: 'Aixlarity ended in the middle. Resume goes on from here',
		planning: 'An agent reads the project and writes tickets',
	}[goal.state];
	return [STATES[goal.state], more].filter(Boolean).join('. ');
}

/** While a plan is made, the program runs, but nobody works on tickets. */
const isGoing = ({ running, mode }) => running && mode !== 'draft';

// ---- dials ----

function dial(app, name, value, label, content) {
	const open = app.popover === name;
	const toggle = () => {
		app.popover = open ? undefined : name;
		app.schedule();
	};
	return h('div.dial', { key: name },
		h('button.opens', { type: 'button', onclick: toggle, 'aria-expanded': String(open) },
			h('strong', {}, value), h('span', {}, label)),
		open && h('div.popover', {}, content()));
}

function agents(app) {
	const { goal } = app;
	const going = isGoing(goal);
	const busy = going ? `${goal.counts.working} of ${goal.room.agents}` : goal.workers;
	const label = going ? 'agents at work' : goal.workers === 1 ? 'agent' : 'agents';
	return dial(app, 'agents', busy, label, () => [
		h('h2', {}, 'How many agents at most'),
		going && goal.room.brake
			&& h('p', {}, `Now ${goal.room.agents} of ${goal.workers}. ${BRAKES[goal.room.brake]}`),
		moreAgents(app),
	]);
}

/** What agents told each other. Whatever is wrong here leads all of them astray. */
function findings(app) {
	const { goal, found } = app;
	const at = `${goal.findings} ${goal.updated_at}`;
	const read = () => {
		if (found?.at !== at) {
			app.found = { ...found, at };
			call('goals/findings', { goal: app.id }).then(list => {
				app.found = { ...app.found, list };
				app.schedule();
			}, () => { });
		}
		const list = found?.list?.filter(finding => finding.holds);
		return [
			h('h2', {}, 'What agents found out'),
			h('p', {}, 'Agents whose files are near read this before they begin.'),
			!list ? h('p.dim', {}, 'Reading…') : h('ul.findings', {}, list.toReversed().map(finding => h('li', { key: finding.id },
				h('p', {}, finding.failed && h('b', {}, 'Did not work: '), finding.text),
				h('p.dim', {}, [app.rows[app.indexOf(finding.ticket)]?.title, ...finding.files].filter(Boolean).join(' · ')),
				h('button.link', {
					type: 'button', title: 'Nobody is told any more',
					onclick: () => app.act('goals/command', { command: { do: 'forget', finding: finding.id } }),
				}, 'This is wrong')))),
		];
	};
	return dial(app, 'findings', goal.findings, goal.findings === 1 ? 'finding' : 'findings', read);
}

/** The number is chosen by what each number would give. */
export function moreAgents(app) {
	const { goal } = app;
	if (app.times?.at !== app.forecast.at) {
		// The old numbers stay until the new ones are here.
		app.times = { ...app.times, at: app.forecast.at };
		call('goals/agents', { goal: app.id }).then(({ times }) => {
			app.times = { ...app.times, list: times };
			app.schedule();
		}, () => { });
	}
	const all = app.times.list;
	if (!all?.length) {
		return h('p', {}, 'Counting…');
	}
	const known = app.forecast.pace.basis > 0;
	const longest = Math.max(1, ...all.map(([, time]) => time));
	const now = (all.findLast(([agents]) => agents <= goal.workers) ?? all[0])[1];
	const enough = enoughAgents(all);
	// A few more than enough show that they are of no use; 100 of them show no more.
	const times = all.filter(([agents], i) => agents <= Math.max(enough, goal.workers) || all[i - 3]?.[0] <= enough);
	const says = time => known
		? `about ${duration(time)}`
		: time === now ? 'as long as now' : `${Math.round(100 * time / Math.max(1, now))} % of the time`;
	const choose = (count, exactly = goal.exactly) => app.tell({ do: 'workers', count, exactly });
	return [
		h('div.choices', { role: 'group', 'aria-label': 'Agents at the same time' },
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
			? `More than ${count(enough, 'agent')} would not finish sooner: tickets wait for each other${goal.budget_usd === null ? '' : ' or for the budget'}.`
			: 'The bars show the time that is left.'),
		goal.running && h('label.exactly', {},
			h('input', { type: 'checkbox', checked: goal.exactly, onchange: event => choose(goal.workers, event.target.checked) }),
			h('span', {}, 'Always this many, even while results fail or wait')),
		!known && h('p.dim', {}, 'Compared by the plan alone. Real times come with the first finished ticket.'),
	];
}

function spending(app) {
	const { goal } = app;
	const spent = `${goal.estimated ? '≈ ' : ''}${money(goal.spent_usd)}`;
	return dial(app, 'money', spent, `of ${money(goal.budget_usd)}`, () => [
		h('h2', {}, 'Spending limit'),
		h('p', {}, 'No new ticket starts when it could exceed this.'),
		limit(app),
		goal.estimated && h('p.dim', {}, 'An agent was cut off before it reported its cost, so the sum is an estimate.'),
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
		h('label', {}, 'US$ ', h('input', {
			name: 'usd', type: 'number', min: '0', step: 'any', required: true,
			value: String(app.goal.budget_usd ?? ''),
		})),
		h('button', { type: 'submit' }, 'Set'));
}

function timeLeft(app) {
	const { goal, forecast } = app;
	if (!isGoing(goal) || !forecast || goal.counts.integrated === goal.counts.total) {
		return null;
	}
	if (forecast.pace.basis === 0) {
		return h('div.dial.still', { title: 'Comes with the first finished ticket' },
			h('strong', {}, '…'), h('span', {}, 'time left'));
	}
	const left = forecast.at + forecast.finish - Date.now();
	const waits = goal.counts.blocked > 0 ? 'left, if you answer now' : 'left';
	return h('div.dial.still', { title: `Based on ${count(forecast.pace.basis, 'finished ticket')}` },
		h('strong', {}, left > 0 ? `≈ ${duration(left)}` : 'soon'),
		h('span', {}, left > 0 ? waits : 'done'));
}

// ---- pause, resume, stop ----

function steer(app) {
	const { goal } = app;
	const mode = mode => () => app.tell({ do: 'mode', mode });
	switch (goal.state) {
		case 'running':
		case 'finishing':
			return h('div.steer', {},
				h('button', { type: 'button', onclick: mode('paused') }, 'Pause'),
				dial(app, 'stop', '▾', '', () => [
					goal.state === 'running'
						? choice('Finish what is started', 'No new tickets. Agents at work go on until they are done.', mode('draining'))
						: choice('Go on with all tickets', 'New tickets start again.', mode('running')),
					choice('Pause', 'Agents stop now and keep their work for later.', mode('paused')),
					choice('Stop now', 'Ends everything at once. Unfinished tickets start again when you resume.', mode('stopped')),
				]));
		case 'stopping':
			return h('button', { type: 'button', disabled: true }, 'Stopping…');
		case 'interrupted':
		case 'paused':
		case 'stopped':
			return h('button.primary', { type: 'button', onclick: mode('running') }, 'Resume');
		default:
			return null;
	}
}

function choice(title, text, onclick) {
	return h('button.choice', { type: 'button', onclick }, h('strong', {}, title), h('span', {}, text));
}

// ---- legend and views ----

const LEGEND = [
	['working', 'working', ['working']],
	['claimed', 'being checked', ['claimed']],
	['verified', 'being integrated', ['verified']],
	['blocked', 'need you', ['asking', 'parked'], 'needs you'],
	['waiting', 'waiting', ['waiting']],
	['held', 'on hold', ['held']],
	['suggested', 'suggested', ['suggested']],
	['integrated', 'integrated', ['integrated']],
];
/** Shown only if there are any. */
const RARE = new Set(['held', 'suggested']);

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
				h(`i.swatch.${stages[0]}`, {}), h('b', {}, digits(number)), ` ${number === 1 ? one : many}`));
	}));
}

function views(app) {
	const show = view => () => app.see(view);
	const search = event => {
		app.filter = event.target.value;
		app.schedule();
	};
	const found = (app.filter.trim() || app.only)
		&& app.rows.flatMap((row, index) => app.matches(row) ? [index] : []);
	return h('div.views', {},
		h('input.filter', {
			type: 'search', placeholder: 'Find a ticket  /', 'aria-label': 'Find a ticket',
			value: app.filter, oninput: search,
		}),
		found && (found.length > 0
			? h('button.link', { key: 'found', type: 'button', onclick: () => choose(app, found) }, `Select ${count(found.length, 'ticket')}`)
			: h('span.dim', { key: 'found' }, 'None found')),
		app.view === 'timeline' && h('span.group', { role: 'group', 'aria-label': 'Zoom' },
			h('button', { type: 'button', onclick: () => zoom(app, 0.5), disabled: app.zoom <= 1, title: 'See more' }, '−'),
			h('button', { type: 'button', onclick: () => zoom(app, 0), disabled: app.zoom <= 1, title: 'See everything' }, 'Fit'),
			h('button', { type: 'button', onclick: () => zoom(app, 2), title: 'See less, but larger' }, '+')),
		h('span.group', { role: 'group', 'aria-label': 'View' },
			h('button', { type: 'button', class: app.view === 'timeline' && 'on', onclick: show('timeline') }, 'Timeline'),
			h('button', { type: 'button', class: app.view === 'list' && 'on', onclick: show('list') }, 'List')));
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
				app.unheard && 'That did not get through, so nothing was done. ',
				isAway()
					? 'GitHub may want you to sign in again: reload this page. If the codespace has stopped, open it again on GitHub.'
					: app.lost ? 'Aixlarity does not answer any more. Is it still running? Trying again…' : 'Try it once more.'),
			isAway() && h('button', { type: 'button', onclick: () => location.reload() }, 'Reload'),
			!app.lost && h('button', { type: 'button', onclick: dismiss }, 'Close'));
	}
	if (app.problem) {
		const watched = () => app.tell({ do: 'mode', mode: 'running' }, { accept_failed_probe: true });
		return h('div.strip.bad', { role: 'alert' },
			h('pre', {}, app.problem),
			app.problem.includes('--accept-failed-probe')
				&& h('button', { type: 'button', onclick: watched }, 'Start anyway and watch'),
			h('button', { type: 'button', onclick: dismiss }, 'Close'));
	}
	return app.message && h('p.strip', { role: 'status' }, app.message);
}
