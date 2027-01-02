// How numbers and states are said.

import { place, t, unit } from './i18n.js';
import { service } from './planning.js';

// The scheduler uses the same units for every source. Keep the estimate
// available with the limits, without presenting client work as a charge.
export function clientSource(goal) {
	if (goal.funding !== 'client') return;
	const ids = [goal.executor, ...(goal.team ?? []), goal.reviewer?.executor,
		...(goal.quotas ?? []).map(q => q.executor)].filter(Boolean);
	const local = ids.map(id => service(id) === 'local');
	if (!local.includes(true)) return t`Client quota`;
	return local.includes(false) ? t`Client or local` : t`Local model`;
}

// Counts are estimates, rounded down so a partly available quota
// never appears exhausted. Keep small, nonzero shares visible.
export function workload(amount, total) {
	if (!total || !amount) return '0%';
	const pct = Math.floor(100 * amount / total);
	return pct ? pct + '%' : '<1%';
}

export function workEstimate(goal) {
	return t`Work limit ${'US' + money(goal.budget_usd)} at API rates. This estimate controls workload and does not trigger API billing.`;
}

export const STAGES = {
	waiting: t`Waiting`,
	working: t`Working`,
	claimed: t`Being checked`,
	verified: t`Being integrated`,
	integrated: t`Integrated`,
	asking: t`Needs your answer`,
	parked: t`Needs a look`,
	held: t`On hold`,
	suggested: t`Suggested`,
	dropped: t`Removed`,
};

/** Where a ticket stands. On hold is more important than what it was doing. */
export function standing(row) {
	return row.suggested === 'add' ? 'suggested' : row.held ? 'held' : row.stage;
}

// The owner and a read-only viewer see the same task but have different
// next steps. Keep the label consistent across the timeline, team and drawer.
export function stageLabel(app, stage) {
	return app.guest && stage === 'asking' ? t`Waiting for the owner's approval` : STAGES[stage];
}

/** Rows only say on whose promise they began if there is any. */
export const reliesOn = row => row.relies_on ?? [];

/** What a ticket needs to begin and does not have, and what it needs to be judged. */
export function missing(rows, row) {
	const open = i => rows[i].stage !== 'integrated';
	return { before: row.depends_on.filter(open), promised: reliesOn(row).filter(open) };
}

/** What an agent does, so that the object can follow. */
export const ACTS = { read: t`reads`, edit: t`edits`, run: t`runs`, say: t`says:`, hear: t`hears you:`, other: t`uses` };

/** So long can a step take before it is said how long. */
const LONG = 60_000;
/** And so long before the picture shows it, too. */
export const QUIET = 180_000;

/** A review replaces the author in a slot. The author's last tool call
 * cannot tell us anything about whether the reviewer is still working. */
export const updated = row => Math.max(row.since ?? 0, (row.review_by ? row.review_at : row.doing?.at) ?? 0);

export function liveWork(app) {
	return !app.lost && app.goal?.running && ['running', 'draining'].includes(app.goal.mode);
}

/** How long nothing was heard of the agent that has a ticket. */
export function silence(row, now) {
	const at = updated(row);
	return standing(row) === 'working' && at > 0 ? Math.max(0, now - at) : 0;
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
export function doing(app, row, showAge = true) {
	const stands = standing(row);
	if (row.review_by && (stands === 'waiting' || stands === 'working')) {
		const peer = reviewerName(row.review_by);
		if (stands === 'waiting') return t`waiting for review by ${peer}`;
		const time = showAge && liveWork(app) ? silence(row, app.now()) : 0;
		return time < LONG ? t`${peer} is reviewing` : t`${peer} is reviewing · No update for ${duration(time)}`;
	}
	switch (stands) {
		case 'working': {
			const what = row.doing ? `${ACTS[row.doing.act]} ${row.doing.text}`.trim() : t`getting ready`;
			const time = showAge && liveWork(app) ? silence(row, app.now()) : 0;
			return time < LONG ? what : `${row.doing?.act === 'run' ? '' : t`silent for `}${duration(time)} · ${what}`;
		}
		case 'asking':
			if (app.guest) return stageLabel(app, stands);
			return t`may it run: ${app.asks.get(row.id)?.item.detail.split('\n')[0] ?? '…'}`;
		case 'parked':
			return CAUSES[row.cause] ?? STAGES.parked;
		case 'claimed': {
			// Its checks would only fail for what is not there yet.
			const [first, ...others] = missing(app.rows, row).promised;
			return first === undefined ? STAGES.claimed.toLowerCase()
				: t`done, checked after ${app.rows[first].title}${others.length > 0 ? t` and ${count(others.length, 'other')}` : ''}`;
		}
		case 'waiting':
			return row.failures > 0 && row.cause ? t`tries again: ${CAUSES[row.cause]}` : undefined;
		case 'integrated':
			return undefined;
		default:
			return STAGES[stands].toLowerCase();
	}
}

export const CAUSES = {
	crashed: t`agent stopped without a result`,
	timed_out: t`ran out of time`,
	over_budget: t`reached its cost limit`,
	no_changes: t`changed nothing`,
	out_of_scope: t`changed files outside its part`,
	checks_failed: t`checks failed`,
	review_rejected: t`reviewer requested changes`,
	review_incomplete: t`peer review needs your attention`,
	context_blocked: t`handoff blocked`,
	model_mismatch: t`agent reported an unexpected model`,
	integrity: t`integrity check needs your confirmation`,
	conflict: t`conflict with newer work`,
	broken_together: t`fails together with newer work`,
	no_program: t`its checks need a program that is not here`,
};

/** Why fewer agents work than the user allowed. */
export const BRAKES = {
	starting: t`It begins with a few. More follow when their results pass the checks.`,
	failures: t`Half of the latest results did not pass, so fewer agents work until it goes better.`,
	service: t`The service of the agents asked to slow down.`,
	queue: t`Finished work waits to be checked. More of it would only get out of date there.`,
	you: t`Several tickets wait for you, and more would be too many at once.`,
};

// In both the cross-project list and the selected goal, one ticket can match several filters.
export const RECAP_FILTERS = {
	all: t`Updated tickets`, problems: t`Had setbacks`, reviews: t`Peer reviews`, integrated: t`Integrated`,
	recovered: t`Integrated after a setback`, withheld: t`Had blocked handoffs`,
};

export const STATES = {
	draft: t`Not started`,
	planning: t`Making the plan`,
	running: t`Running`,
	finishing: t`Finishing what is started`,
	stopping: t`Stopping`,
	needs_you: t`Waiting for you`,
	interrupted: t`Not running`,
	paused: t`Paused`,
	stopped: t`Stopped`,
	finished: t`All integrated`,
	accepted: t`In your project`,
};

/** `45 s`, `3 min`, `1 h 20 min` */
export function duration(ms) {
	const seconds = Math.max(0, Math.round(ms / 1000));
	if (seconds < 60) {
		return t`${seconds} s`;
	}
	const minutes = Math.round(seconds / 60);
	if (minutes < 60) {
		return t`${minutes} min`;
	}
	const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
	return rest ? t`${hours} h ${rest} min` : t`${hours} h`;
}

/** On a progress card rounding can make 2:31 indistinguishable from
 * 3:29, on opposite sides of the activity threshold. */
export function interval(ms) {
	const seconds = Math.max(0, Math.floor(ms / 1000));
	if (seconds < 60 || seconds >= 3600) return duration(seconds * 1000);
	return t`${Math.floor(seconds / 60)} min ${seconds % 60} s`;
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

// Normalise for local searches only. In particular, typing a full-width
// digit should find its ASCII counterpart without changing the stored ID.
export const fold = text => String(text ?? '').normalize('NFKC').toLowerCase();

/** `1.2 GB`, in powers of ten like the system says it. */
export function bytes(number) {
	return number >= 1e9 ? `${(number / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(number / 1e6))} MB`;
}

/** `1,000` */
export function digits(number) {
	return number.toLocaleString('en');
}

export function count(number, one, many = `${one}s`) {
	return `${digits(number)} ${unit(one) ?? (number === 1 ? one : many)}`;
}

export function clock(ms) {
	return new Date(ms).toLocaleTimeString(place, { hour: '2-digit', minute: '2-digit' });
}

/** Kinds of agents that have tickets of this goal, apart from the goal's own. */
export function othersHere(app) {
	// The lead is already named. Show all selected partners even when the
	// first batch has no tickets for them, since later work can move.
	const others = new Set(app.goal.team ?? []);
	for (const row of app.rows) {
		if (row.stage !== 'dropped' && row.executor && row.executor !== app.goal.executor) {
			others.add(row.executor);
		}
	}
	return [...others];
}

/** The name of a part of the project. */
export function area(path) {
	return { '': t`top level`, '**': t`anywhere` }[path] ?? path;
}

export function reviewerName({ executor, model }) {
	return [agents(executor), model].filter(Boolean).join(' · ');
}

export function agents(executor) {
	return {
		claude: 'Claude', codex: 'Codex', gemini: 'Gemini CLI', antigravity: 'Antigravity', copilot: 'Copilot CLI',
		ollama: 'Ollama', lmstudio: 'LM Studio', vllm: 'vLLM', llamacpp: 'llama.cpp',
		openai: 'OpenAI API', grok: 'Grok API', deepseek: 'DeepSeek', mistral: 'Mistral AI', groq: 'Groq', openrouter: 'OpenRouter',
		fake: t`pretend agents`,
	}[executor] ?? executor;
}
