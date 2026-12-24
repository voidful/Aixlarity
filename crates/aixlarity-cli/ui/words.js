// How numbers and states are said.

export const STAGES = {
	waiting: 'Waiting',
	working: 'Working',
	claimed: 'Being checked',
	verified: 'Being integrated',
	integrated: 'Integrated',
	asking: 'Needs your answer',
	parked: 'Needs a look',
	held: 'On hold',
	suggested: 'Suggested',
	dropped: 'Removed',
};

/** Where a ticket stands. On hold is more important than what it was doing. */
export function standing(row) {
	return row.suggested === 'add' ? 'suggested' : row.held ? 'held' : row.stage;
}

/** Rows only say on whose promise they began if there is any. */
export const reliesOn = row => row.relies_on ?? [];

/** What a ticket needs to begin and does not have, and what it needs to be judged. */
export function missing(rows, row) {
	const open = i => rows[i].stage !== 'integrated';
	return { before: row.depends_on.filter(open), promised: reliesOn(row).filter(open) };
}

/** What an agent does, so that the object can follow. */
export const ACTS = { read: 'reads', edit: 'edits', run: 'runs', say: 'says:', hear: 'hears you:', other: 'uses' };

/** So long can a step take before it is said how long. */
const LONG = 60_000;
/** And so long before the picture shows it, too. */
const QUIET = 180_000;

/** How long nothing was heard of the agent that has a ticket. */
export function silence(row, now) {
	return standing(row) === 'working' ? Math.max(0, now - Math.max(row.since, row.doing?.at ?? 0)) : 0;
}

/**
 * The same, but only if it is unusually long. That is no question to the user: a
 * build can take ten minutes. A tool that guessed "needs you" from silence would be
 * wrong most of the time, and nobody would look any more when it is right.
 */
export function quiet(row, now) {
	const time = silence(row, now);
	return time > QUIET ? time : 0;
}

/** One line on what is happening to a ticket, if its state does not say it. */
export function doing(app, row) {
	const stands = standing(row);
	switch (stands) {
		case 'working': {
			const what = row.doing ? `${ACTS[row.doing.act]} ${row.doing.text}`.trim() : 'getting ready';
			const time = silence(row, app.now());
			return time < LONG ? what : `${row.doing?.act === 'run' ? '' : 'silent for '}${duration(time)} · ${what}`;
		}
		case 'asking':
			return `may it run: ${app.asks.get(row.id)?.item.detail.split('\n')[0] ?? '…'}`;
		case 'parked':
			return CAUSES[row.cause] ?? STAGES.parked;
		case 'claimed': {
			// Its checks would only fail for what is not there yet.
			const [first, ...others] = missing(app.rows, row).promised;
			return first === undefined ? STAGES.claimed.toLowerCase()
				: `done, checked after ${app.rows[first].title}${others.length > 0 ? ` and ${count(others.length, 'other')}` : ''}`;
		}
		case 'waiting':
			return row.failures > 0 && row.cause ? `tries again: ${CAUSES[row.cause]}` : undefined;
		case 'integrated':
			return undefined;
		default:
			return STAGES[stands].toLowerCase();
	}
}

export const CAUSES = {
	crashed: 'agent stopped without a result',
	timed_out: 'ran out of time',
	over_budget: 'reached its cost limit',
	no_changes: 'changed nothing',
	out_of_scope: 'changed files outside its part',
	checks_failed: 'checks failed',
	conflict: 'conflict with newer work',
	broken_together: 'fails together with newer work',
	no_program: 'its checks need a program that is not here',
};

/** Why fewer agents work than the user allowed. */
export const BRAKES = {
	starting: 'It begins with a few. More follow when their results pass the checks.',
	failures: 'Half of the latest results did not pass, so fewer agents work until it goes better.',
	service: 'The service of the agents asked to slow down.',
	queue: 'Finished work waits to be checked. More of it would only get out of date there.',
	you: 'Several tickets wait for you, and more would be too many at once.',
};

export const STATES = {
	draft: 'Not started',
	planning: 'Making the plan',
	running: 'Running',
	finishing: 'Finishing what is started',
	stopping: 'Stopping',
	needs_you: 'Waiting for you',
	interrupted: 'Not running',
	paused: 'Paused',
	stopped: 'Stopped',
	finished: 'All integrated',
	accepted: 'In your project',
};

/** `45 s`, `3 min`, `1 h 20 min` */
export function duration(ms) {
	const seconds = Math.max(0, Math.round(ms / 1000));
	if (seconds < 60) {
		return `${seconds} s`;
	}
	const minutes = Math.round(seconds / 60);
	if (minutes < 60) {
		return `${minutes} min`;
	}
	const rest = minutes % 60;
	return `${Math.floor(minutes / 60)} h${rest ? ` ${rest} min` : ''}`;
}

/** The same for a mark on a time axis, where neighbours must differ: `1:10` */
export function mark(ms, step) {
	const seconds = Math.round(ms / 1000);
	if (step >= 60_000 || seconds < 60) {
		return duration(ms);
	}
	return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

export function money(usd) {
	return `$${usd.toFixed(2)}`;
}

/** `1,000` */
export function digits(number) {
	return number.toLocaleString('en');
}

export function count(number, one, many = `${one}s`) {
	return `${digits(number)} ${number === 1 ? one : many}`;
}

export function clock(ms) {
	return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

/** The name of a part of the project. */
export function area(path) {
	return { '': 'top level', '**': 'anywhere' }[path] ?? path;
}

export function agents(executor) {
	return { claude: 'Claude', fake: 'pretend agents' }[executor] ?? executor;
}
