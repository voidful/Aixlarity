// A running goal can already be waiting for permission. Rank by what the
// owner can do now, and keep the live progress visible on the same row.
import { call } from './api.js';
import { icon } from './appearance.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { serverNow } from './news.js';
import { count, digits, duration, fold, interval, QUIET, RECAP_FILTERS, STATES } from './words.js';

const PAGE = 4;
const INTERVAL = 5000;
const labels = {
	approve: t`Permission needed`, look: t`Check a failure`, quotas: t`Adjust allocation`,
	budget: t`Check the budget`, held: t`Work on hold`, paused: t`Check the pause`,
	no_plan: t`Planning stopped`, suggestion: t`Review the plan`, accept: t`Review the result`,
	handoff: t`Handoff blocked`, review: t`Review needs your attention`, interrupted: t`Run interrupted`,
	corrections: t`Changes requested`, checks_unavailable: t`Instruction checks unavailable`,
};

const reasonOf = need => need.context_blocked ? 'handoff' : need.review_pending ? 'review' : need.kind;
const start = group => group.oldest_since || Number.MAX_SAFE_INTEGER;
const byImpact = (a, b) => (b.most_held_up || 0) - (a.most_held_up || 0) || start(a) - start(b);
const byAge = (a, b) => start(a) - start(b) || byImpact(a, b);

// Use the request's own clock, not the last event from another agent in
// the same goal. A plan, a stopped runner or a budget has no such clock.
function priority(goal, filter, oldest) {
	let impact = 0, oldest_since, first;
	const compare = oldest ? byAge : byImpact;
	for (const need of goal.needs) {
		if (filter && reasonOf(need) !== filter) continue;
		impact = Math.max(impact, need.most_held_up || 0);
		if (!need.oldest_since) continue;
		if (!oldest_since || need.oldest_since < oldest_since) oldest_since = need.oldest_since;
		if (!first || compare(need, first) < 0) first = need;
	}
	return { impact, oldest_since, first };
}

function rank(rows, oldest) {
	rows.sort((a, b) => {
		const time = start(a) - start(b);
		const impact = b.impact - a.impact;
		return (oldest ? time || impact : impact || time) || a.goal.updated_at - b.goal.updated_at;
	});
	return rows;
}

// Only resolve a destination after the owner has opened the real goal.
// Never put commands, approval tokens, question text or ticket IDs in a
// project summary. If the group has changed, do not guess a replacement.
export function destination(needs, target) {
	const found = needs.filter(need => {
		const items = need.items ?? [];
		if (need.kind !== target.kind || !items.length || items.length !== target.tickets) return false;
		const since = items.map(item => item.since).filter(value => value > 0);
		return Math.min(...since) === target.oldest_since &&
			Math.max(...items.map(item => item.holds_up)) === target.most_held_up &&
			items.some(item => item.context_blocked) === Boolean(target.context_blocked) &&
			items.some(item => item.review != null) === Boolean(target.review_pending);
	});
	return found.length === 1 ? found[0] : undefined;
}

export function checkAttention(goal) {
	// Keep the same boundary as Summary::needs_attention. An agent still
	// working on a fix needs no answer until it stops or integrates.
	const changes = goal.corrections;
	return Boolean(goal.checks_unavailable || changes?.ready || changes?.no_ticket || changes?.held);
}

export function goalGroup(goal) {
	if (goal.accepted || goal.error) return;
	if (checkAttention(goal)) return 'attention';
	if (goal.needs.some(n => n.kind !== 'accept' && n.kind !== 'suggestion')
		|| goal.state === 'needs_you' || goal.state === 'interrupted') return 'attention';
	if (goal.needs.length) return 'review';
	if (goal.running) return 'running';
}

export function activity(projects) {
	const groups = { attention: [], running: [], review: [] };
	const names = new Map();
	for (const { name } of projects) names.set(name, (names.get(name) ?? 0) + 1);
	let unreadable = 0;
	for (const project of projects) {
		// Keep the full path visible for checkouts with the same folder name.
		const label = project.name && names.get(project.name) === 1 ? project.name : project.path;
		const titles = new Map();
		for (const { title } of project.activity || []) titles.set(title, (titles.get(title) ?? 0) + 1);
		unreadable += project.unreadable || 0;
		for (const goal of project.activity || []) {
			const group = goalGroup(goal);
			if (!group) continue;
			const reasons = new Set(goal.needs.map(reasonOf));
			if (goal.corrections) reasons.add('corrections');
			if (goal.checks_unavailable) reasons.add('checks_unavailable');
			if (goal.state === 'interrupted') reasons.add('interrupted');
			groups[group].push({ project, label, goal, group, reasons: [...reasons],
				...priority(goal), duplicate: titles.get(goal.title) > 1 });
		}
	}
	rank(groups.attention);
	return { groups, unreadable };
}

// Guard both the route and the snapshot. A late poll must not bring back
// a forgotten project, replace a newly loaded list or leak into a guest tab.
export async function refreshOverview(app, request = call) {
	const { overview, project, id, workspace, hall } = app;
	if (app.guest || !overview || overview.pending) return;
	const known = hall.known;
	const current = () => !app.guest && overview === app.overview && project === app.project && id === app.id
		&& hall === app.hall && (id || (project ? app.workspace === workspace : hall.known === known));
	if (!id && !(project ? workspace : known)) return;
	overview.pending = true;
	try {
		// The entry link may name a symlink or a subfolder. Summary polls
		// skip Git and look up journals by the exact root from the full list.
		const root = workspace?.workspace ?? app.goal?.workspace ?? project;
		const data = id ? await request('projects/list', { current: root, skip: id })
			: project ? await request('goals/list', { summary: true }, root)
				: await request('projects/list');
		if (!current()) return;
		if (id) {
			// A receipt is shared with the CLI and other owner windows.
			// A slow poll must neither rewind it nor change an open recap.
			if (!app.recap && Number.isSafeInteger(data.seen_through) && data.seen_through >= 0) {
				app.seenThrough = Math.max(app.seenThrough ?? 0, data.seen_through);
			}
			// A goal ID is local to a project. A second copy of the same repo
			// can have exactly the same ID and still need a separate decision.
			overview.snapshot = activity(data.projects.map(p => p.path === (app.goal?.workspace ?? root)
				? { ...p, activity: p.activity.filter(goal => goal.id !== id) } : p));
		} else if (project) {
			app.workspace = { ...workspace, goals: data.goals, at: data.at };
		} else {
			hall.known = data;
		}
		overview.stale = false;
		overview.asOf = data.at ?? serverNow(app);
	} catch {
		// This says nothing about the selected goal's own follow stream.
		if (current()) overview.stale = true;
	} finally {
		overview.pending = false;
		if (!app.guest && overview === app.overview) app.schedule();
	}
}

export function watchOverview(app, signal, readChecks) {
	app.overview = { limit: PAGE };
	let timer;
	const tick = async () => {
		clearTimeout(timer);
		if (signal.aborted || document.hidden) return;
		await refreshOverview(app);
		// The current goal is excluded from the other-projects query.
		// Personal edits in a second window don't advance its event stream.
		// Share one foreground clock, leaving an open comparison undisturbed.
		if (!signal.aborted && !document.hidden && !app.guest && !app.deliveries &&
			!app.goal?.accepted && Date.now() - app.instructionIssues?.checkedAt >= INTERVAL) {
			await readChecks?.();
		}
		if (!signal.aborted && !document.hidden) {
			clearTimeout(timer);
			timer = setTimeout(tick, INTERVAL);
		}
	};
	document.addEventListener('visibilitychange', tick, { signal });
	signal.addEventListener('abort', () => clearTimeout(timer), { once: true });
	tick();
}

export function openSwitcher(app, keyboard = false, origin) {
	const state = app.overview;
	if (!state || !app.id || app.guest) return;
	app.popover = undefined;
	Object.assign(state, { open: true, keyboard, limit: PAGE, filter: origin ? 'unread' : undefined,
		query: '', changed: origin?.changed || 'all', reason: '', oldest: false });
	app.schedule();
	if (state.stale || origin) refreshOverview(app);
}

export function otherGoals(app) {
	const state = app.overview;
	if (!state || app.guest) return;
	const n = state.snapshot?.groups.attention.length;
	const unavailable = state.stale || state.snapshot?.unreadable;
	const hint = unavailable ? t`Some goal statuses are unavailable`
		: n ? t`Other goals needing attention · ${digits(n)}` : t`Across recent projects`;
	return h('button.other-goals', {
		type: 'button', title: hint, 'aria-haspopup': 'dialog', 'aria-keyshortcuts': 'G',
		onclick: () => openSwitcher(app),
	}, t`Other goals`, Boolean(n || unavailable) && h('b.number', { 'aria-label': hint },
		unavailable ? '!' : digits(n)));
}

// Inspecting another project's activity must leave local drafts intact.
// Let the owner return to finish editing before changing routes.
function editing(app) {
	return app.form || app.quotaEdit || app.remarks?.length || app.refusing && app.instead?.trim()
		|| Object.values(app.words || {}).some(text => text.trim())
		|| Object.values(app.pictures || {}).some(images => images?.length);
}

export function switcher(app) {
	const dismiss = () => {
		app.overview.open = false;
		app.afterDraw = () => document.querySelector('button.other-goals')?.focus();
		app.schedule();
	};
	return h('dialog.overview-switcher', {
		'aria-labelledby': 'switch-title', oncancel: dismiss,
		ref: el => queueMicrotask(() => {
			if (!el.isConnected) return;
			el.showModal();
			// Opening with a tap should not cover the results with a keyboard.
			if (app.overview.keyboard) el.querySelector('.goal-search input')?.focus();
		}),
	},
	h('header', {},
		h('h2', { id: 'switch-title' }, icon('team'), t`Across recent projects`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: dismiss }, '×')),
	overview(app));
}

const tabs = { attention: t`Needs you`, running: t`Running`, review: t`Ready to review` };

// Search only the summaries already visible to this owner. Never send a
// project name to a service, put it in the URL or persist it between views.
const wordsIn = state => fold(state.query).match(/\S+/gu) ?? [];

function matches({ label, goal, reasons }, terms, local) {
	const fields = [goal.title, goal.id, local ? '' : label, ...reasons.map(key => labels[key])].map(fold);
	return terms.every(term => fields.some(value => value.includes(term)));
}

function matching(groups, terms, local) {
	if (!terms.length) return groups;
	return Object.fromEntries(Object.entries(groups).map(([key, rows]) => [key,
		rows.filter(row => matches(row, terms, local))]));
}

// A second way into the same three groups. Keep the total and orange
// request badge based on distinct active goals, regardless of unread activity.
function hasUpdates(row, changed = 'all') {
	const unread = row.goal.unread;
	return unread?.[changed === 'all' ? 'updated' : changed] > 0;
}

// This cut across the three groups is informational. No request can be
// inferred from an agent taking a long time between two updates.
const quiet = row => row.goal.running && row.goal.quiet?.longest_ms > QUIET;

function unreadOptions(app) {
	const state = app.overview;
	return h('div.attention-options.unread-options', {},
		h('label', {}, t`Ticket activity`,
			h('select', { 'data-changed': '', value: state.changed || 'all', onchange: e => {
				state.changed = e.target.value;
				state.limit = PAGE;
				app.schedule();
			} }, Object.entries(RECAP_FILTERS).map(([key, label]) =>
				h('option', { key, value: key }, label)))),
		h('p.dim', {}, t`Choose a goal to catch up. Mark it as read when you’re ready.`));
}

function options(app, rows) {
	const state = app.overview;
	const reasons = new Set(rows.flatMap(row => row.reasons));
	reasons.delete('suggestion');
	reasons.delete('accept');
	if (state.reason) reasons.add(state.reason);
	const filterable = reasons.size > 1 || reasons.has('corrections') || state.reason;
	const sortable = rows.filter(row => row.oldest_since).length > 1 || state.oldest;
	if (!filterable && !sortable) return;
	const change = (key, value) => {
		state[key] = value;
		state.limit = PAGE;
		app.schedule();
	};
	return h('div.attention-options', {},
		filterable && h('label', {}, t`Reason`,
			h('select', { 'data-reason': '', value: state.reason || '', onchange: e => change('reason', e.target.value) },
				h('option', { value: '' }, t`All reasons`),
				Object.keys(labels).filter(key => reasons.has(key)).map(key =>
					h('option', { key, value: key }, labels[key])))),
		sortable && h('label', {}, t`Sort by`,
			h('select', { 'data-priority': '', value: state.oldest ? 'oldest' : 'impact',
				onchange: e => change('oldest', e.target.value === 'oldest') },
				h('option', { value: 'impact' }, t`Most tickets held up`),
				h('option', { value: 'oldest' }, t`Longest wait`))));
}

function search(app, state, local, found, total) {
	const hint = local ? t`Find a goal or ID` : t`Find a project, goal or ID`;
	const change = value => {
		state.query = value;
		state.limit = PAGE;
		app.schedule();
	};
	return h('div.goal-search', {}, icon('search'),
		h('input', { type: 'text', role: 'searchbox', placeholder: hint, 'aria-label': hint,
			autocomplete: 'off', spellcheck: 'false', autocapitalize: 'none', value: state.query ?? '',
			oninput: event => change(event.target.value),
			onkeydown: event => {
				if (event.isComposing || event.keyCode === 229) return;
				if (event.key === 'Escape' && !app.id) {
					event.stopPropagation();
					change('');
				} else if (event.key === 'ArrowDown' || event.key === 'Enter') {
					// An update can reorder the list. Focus a real row so the
					// owner can check the destination before navigating.
					event.preventDefault();
					event.target.closest('.overview').querySelector('.activity-row:enabled')?.focus();
				}
			},
		}),
		h('span.dim', { role: 'status', 'aria-atomic': 'true' }, `${digits(found)} / ${digits(total)}`),
		state.query && h('button', { type: 'button', 'aria-label': t`Clear search`, onclick: event => {
			event.currentTarget.parentElement.querySelector('input').focus();
			change('');
		} }, '×'));
}

export function overview(app) {
	const state = app.overview;
	if (!state || app.guest) return;
	const local = app.project && !app.id;
	const { groups: source, unreadable } = app.id ? state.snapshot ?? activity([]) : activity(local
		? [{ path: app.project, activity: app.workspace.goals, unreadable: app.workspace.goals.filter(g => g.error).length }]
		: app.hall.known.projects);
	const filter = state.filter;
	const terms = wordsIn(state);
	const groups = matching(source, terms, local);
	const total = Object.values(source).reduce((n, group) => n + group.length, 0);
	const all = Object.values(groups).flat();
	if (!app.id && !total && !state.stale && !unreadable && !filter && !state.query) return;
	const attention = filter === 'attention';
	const unread = filter === 'unread';
	const gaps = filter === 'quiet';
	const slow = all.filter(quiet);
	const showGaps = gaps || slow.length > 0 || (terms.length > 0 && Object.values(source).some(group => group.some(quiet)));
	const updated = all.filter(row => hasUpdates(row));
	const unavailable = all.filter(row => row.goal.recap_unavailable).length;
	const reason = attention && state.reason;
	const rows = gaps ? slow.sort((a, b) => b.goal.quiet.longest_ms - a.goal.quiet.longest_ms)
		: unread ? updated.filter(row => hasUpdates(row, state.changed))
		: attention && (reason || state.oldest)
		? rank(groups.attention.filter(row => !reason || row.reasons.includes(reason))
			.map(row => ({ ...row, ...priority(row.goal, reason, state.oldest) })), state.oldest)
		: filter ? groups[filter] : all;
	const limit = state.limit;
	const choose = key => {
		state.filter = key === filter ? undefined : key;
		state.reason = '';
		state.changed = 'all';
		state.oldest = false;
		state.limit = PAGE;
		app.schedule();
	};
	const title = local ? t`Goal activity` : t`Across recent projects`;
	const unsaved = app.id && Boolean(editing(app));
	return h('section.overview', { key: 'activity', 'aria-label': title },
		h('div.overview-top', {},
			!app.id && h('h2', {}, icon('team'), title),
			h('div.overview-filters', { role: 'group', 'aria-label': t`Filter goals` },
				Object.entries(tabs).map(([key, label]) => h('button', {
					key, type: 'button', 'data-group': key, 'aria-pressed': String(filter === key),
					disabled: !groups[key].length && key !== filter, onclick: () => choose(key),
				}, label, h('b', {}, digits(groups[key].length)))),
				h('button', { key: 'unread', type: 'button', 'data-group': 'unread',
					'aria-pressed': String(unread), onclick: () => choose('unread') },
					t`Unread progress`, h('b', {}, digits(updated.length))),
				showGaps && h('button', { key: 'quiet', type: 'button', 'data-group': 'quiet',
					'aria-pressed': String(gaps), onclick: () => choose('quiet') },
					t`No update for over 3 min`, h('b', {}, digits(slow.length))))),
		(app.id || attention || unread || gaps || total > PAGE || state.query !== undefined) && search(app, state, local, rows.length, total),
		attention && options(app, source.attention),
		unread && unreadOptions(app),
		gaps && rows.length > 0 && h('p.dim', {}, t`Longest gaps first. Open a goal to see current tickets in Team. A build or review may still be running.`),
		unavailable > 0 && h('p.bad', { role: 'status' },
			t`Could not check unread progress for ${count(unavailable, 'goal')}.`),
		state.stale && h('p.bad', { role: 'status' }, app.id && !state.snapshot
			? t`Some goal statuses are unavailable` : t`Updates interrupted. Showing the last known status.`),
		unreadable > 0 && h('p.bad', {}, t`Could not read ${count(unreadable, 'goal')}.`),
		unsaved && h('p.dim', {}, t`To switch goals, finish or discard your edits in the current goal first.`),
		!rows.length && !state.stale && !unreadable && h('p.dim', { role: 'status' },
			gaps && !terms.length ? t`No active tickets have gone over 3 minutes without an update.`
				: unread && all.length && !updated.length && unavailable ? t`No other unread ticket activity found.`
				: unread && !terms.length && !updated.length && (!app.id || state.snapshot) ?
					(app.id ? t`No unread ticket activity in other active goals.` : t`No unread ticket activity in active goals.`)
				: unread && updated.length ? t`No matching activity. Select Updated tickets to see all unread progress.`
				: reason ? t`No requests match. Select all reasons to see the other requests.`
				: filter && terms.length && all.length ? t`No matches in this group. Select the group again to see all matches.`
				: filter || terms.length ? t`None found` : state.snapshot ? t`No other goals are active.` : t`Reading…`),
		h('ul', {}, rows.slice(0, limit).map(row => entry(app, row, local, unsaved, terms.length > 0))),
		rows.length > limit && h('button.link', { type: 'button', onclick: () => {
			state.limit += PAGE;
			app.afterDraw = () => document.querySelectorAll('.overview .activity-row')[limit]?.focus();
			app.schedule();
		} }, t`Show ${digits(Math.min(PAGE, rows.length - limit))} more`));
}

function entry(app, row, local, unsaved, searching) {
	const { project, label, goal, group, impact, duplicate, reasons, oldest_since } = row;
	const state = app.overview;
	const { counts, unread } = goal;
	const inRecaps = state.filter === 'unread';
	const inGaps = state.filter === 'quiet';
	const changed = state.changed || 'all';
	const selected = state.filter === 'attention' && state.reason;
	const labelsHere = selected ? [labels[selected]] : reasons.map(key => labels[key]).filter(Boolean);
	const status = labelsHere.length ? labelsHere.join(' · ') : STATES[goal.state];
	// These counts, gaps and waits all describe the same snapshot. The
	// current goal can keep streaming while the other projects are offline.
	const now = (app.id ? state.asOf : local ? app.workspace.at : app.hall.known.at) ?? state.asOf ?? serverNow(app);
	const open = () => {
		if (app.guest || app.overview !== state || (app.id && editing(app))) return;
		// WebKit can deliver Enter between a native select changing and the
		// next frame. Don't follow a row or a reason that just disappeared.
		if (!matches(row, wordsIn(state), local)) return;
		if (inGaps || state.filter === 'quiet') {
			if (!inGaps || state.filter !== 'quiet' || !quiet(row)) return;
			return app.go(project.path, goal.id, { kind: 'quiet' });
		}
		if (inRecaps || state.filter === 'unread') {
			if (!inRecaps || state.filter !== 'unread' || changed !== (state.changed || 'all') || !hasUpdates(row, changed)) return;
			// A navigation hint only. Fetch a fresh, project-scoped snapshot
			// after opening the goal. Never carry a sequence to acknowledge.
			return app.go(project.path, goal.id, { kind: 'recap', changed });
		}
		if (state.filter && state.filter !== group) return;
		const reason = state.filter === 'attention' && state.reason;
		if (reason && !reasons.includes(reason)) return;
		const { first } = priority(goal, reason, state.oldest);
		if (first) app.go(project.path, goal.id,
			state.oldest && first.tickets > 1 ? { ...first, oldestFirst: true } : first);
		else if (reason === 'corrections' || reason === 'checks_unavailable' ||
			(!reason && (goal.corrections || goal.checks_unavailable) &&
				goal.needs.every(n => ['accept', 'suggestion'].includes(n.kind)))) {
			// Fetch the owner's current list after navigation. Never store
			// instruction numbers, text or patch identifiers in this route.
			app.go(project.path, goal.id, { kind: 'corrections' });
		} else app.go(project.path, goal.id);
	};
	const fixes = goal.corrections;
	const progress = [
		quiet(row) && h('span.gap-age', {}, t`Longest gap · ${interval(goal.quiet.longest_ms)}`),
		inGaps && goal.quiet.working > 0 && h('span', {}, t`Working without updates · ${digits(goal.quiet.working)}`),
		inGaps && goal.quiet.reviewing > 0 && h('span', {}, t`Reviews without updates · ${digits(goal.quiet.reviewing)}`),
		goal.recap_unavailable && h('span.bad', {}, t`Could not load the recap.`),
		unread?.updated > 0 && h('span.unread-progress', {}, quiet(row)
			? t`Unread changes · ${count(unread.updated, 'ticket')}` : t`Updated · ${count(unread.updated, 'ticket')}`),
		inRecaps && unread.integrated > 0 && h('span', {}, t`Integrated · ${digits(unread.integrated)}`),
		inRecaps && unread.reviews > 0 && h('span', {}, t`Peer reviews · ${digits(unread.reviews)}`),
		inRecaps && unread.problems > 0 && h('span', {}, t`Had setbacks · ${digits(unread.problems)}`),
		inRecaps && unread.recovered > 0 && h('span', {}, t`Later integrated · ${digits(unread.recovered)}`),
		inRecaps && unread.withheld > 0 && h('span', {}, t`Tickets with blocked handoffs · ${digits(unread.withheld)}`),
		!inRecaps && !inGaps && counts.total > 0 && h('span', {}, t`${digits(counts.integrated)} of ${digits(counts.total)} integrated`),
		!inGaps && goal.running && counts.working > 0 && h('span', {}, t`${digits(counts.working)} working`),
		fixes?.ready > 0 && h('span', {}, t`Ready to verify · ${digits(fixes.ready)}`),
		fixes?.no_ticket > 0 && h('span', {}, t`No follow-up yet · ${digits(fixes.no_ticket)}`),
		fixes?.held > 0 && h('span', {}, t`Follow-ups on hold · ${digits(fixes.held)}`),
		fixes?.pending > 0 && h('span', {}, t`Pending integration · ${digits(fixes.pending)}`),
		impact > 0 && h('span', { title: t`One ticket holds up ${count(impact, 'ticket')}` },
			t`${count(impact, 'ticket')} held up`),
		oldest_since && now >= oldest_since && h('span', {}, t`Longest wait ${duration(now - oldest_since)}`),
	].filter(Boolean);
	return h('li', { key: JSON.stringify([project.path, goal.id]) },
		h('button.activity-row', { type: 'button', 'data-group': group, disabled: unsaved, onclick: open },
			h('span.activity-state', {}, status),
			h('span.activity-goal', {},
				h('strong', {}, goal.title),
				!local && h('span.dim', { title: project.path }, label),
				(duplicate || searching) && h('span.dim.goal-id', { dir: 'ltr' }, goal.id),
				progress.length > 0 && h('span.dim.activity-progress', {}, progress)),
			icon('arrow')));
}
