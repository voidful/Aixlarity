// A running goal can already be waiting for permission. Rank by what the
// owner can do now, and keep the live progress visible on the same row.
import { call } from './api.js';
import { icon } from './appearance.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { count, digits, STATES } from './words.js';

const PAGE = 4;
const INTERVAL = 5000;
const labels = {
	approve: t`Permission needed`, look: t`Check a failure`, quotas: t`Adjust allocation`,
	budget: t`Check the budget`, held: t`Work on hold`, paused: t`Check the pause`,
	no_plan: t`Planning stopped`, suggestion: t`Review the plan`, accept: t`Review the result`,
};

function classify(goal) {
	if (goal.accepted || goal.error) return;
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
			const group = classify(goal);
			if (!group) continue;
			const impact = goal.needs.reduce((n, need) => Math.max(n, need.most_held_up || 0), 0);
			groups[group].push({ project, label, goal, impact, group, duplicate: titles.get(goal.title) > 1 });
		}
	}
	groups.attention.sort((a, b) => b.impact - a.impact || a.goal.updated_at - b.goal.updated_at);
	return { groups, unreadable };
}

// Guard both the route and the snapshot. A late poll must not bring back
// a forgotten project, replace a newly loaded list or leak into a guest tab.
export async function refreshOverview(app, request = call) {
	const { overview, project, id, workspace, hall } = app;
	if (!overview || overview.pending) return;
	const known = hall.known;
	if (!id && !(project ? workspace : known)) return;
	overview.pending = true;
	try {
		const data = id ? await request('projects/list', { current: project, skip: id })
			: project ? await request('goals/list', { summary: true }, project)
				: await request('projects/list');
		if (overview !== app.overview) return;
		if (id) {
			// A goal ID is local to a project. A second copy of the same repo
			// can have exactly the same ID and still need a separate decision.
			overview.snapshot = activity(data.projects.map(p => p.path === project
				? { ...p, activity: p.activity.filter(goal => goal.id !== id) } : p));
		} else if (project) {
			if (app.workspace !== workspace) return;
			app.workspace = { ...workspace, goals: data.goals };
		} else {
			if (hall.known !== known) return;
			hall.known = data;
		}
		overview.stale = false;
	} catch {
		// This says nothing about the selected goal's own follow stream.
		overview.stale = true;
	} finally {
		overview.pending = false;
		if (overview === app.overview) app.schedule();
	}
}

export function watchOverview(app, signal) {
	app.overview = { limit: PAGE };
	let timer;
	const tick = async () => {
		clearTimeout(timer);
		if (signal.aborted || document.hidden) return;
		await refreshOverview(app);
		if (!signal.aborted && !document.hidden) {
			clearTimeout(timer);
			timer = setTimeout(tick, INTERVAL);
		}
	};
	document.addEventListener('visibilitychange', tick, { signal });
	signal.addEventListener('abort', () => clearTimeout(timer), { once: true });
	tick();
}

export function openSwitcher(app, keyboard = false) {
	const state = app.overview;
	if (!state || !app.id) return;
	app.popover = undefined;
	Object.assign(state, { open: true, keyboard, limit: PAGE, filter: undefined, query: '' });
	app.schedule();
	if (state.stale) refreshOverview(app);
}

export function otherGoals(app) {
	const state = app.overview;
	if (!state) return;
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
		|| Object.values(app.pictures || {}).some(images => images.length);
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
const fold = text => String(text ?? '').normalize('NFKC').toLowerCase();

function matching(groups, terms, local) {
	if (!terms.length) return groups;
	const matches = ({ label, goal }) => {
		const fields = [goal.title, goal.id, local ? '' : label].map(fold);
		return terms.every(term => fields.some(value => value.includes(term)));
	};
	return Object.fromEntries(Object.entries(groups).map(([key, rows]) => [key, rows.filter(matches)]));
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
	if (!state) return;
	const local = app.project && !app.id;
	const { groups: source, unreadable } = app.id ? state.snapshot ?? activity([]) : activity(local
		? [{ path: app.project, activity: app.workspace.goals, unreadable: app.workspace.goals.filter(g => g.error).length }]
		: app.hall.known.projects);
	const filter = state.filter;
	const terms = fold(state.query).match(/\S+/gu) ?? [];
	const groups = matching(source, terms, local);
	const total = Object.values(source).reduce((n, group) => n + group.length, 0);
	const all = Object.values(groups).flat();
	if (!app.id && !total && !state.stale && !unreadable && !filter && !state.query) return;
	const rows = filter ? groups[filter] : all;
	const limit = state.limit;
	const choose = key => {
		state.filter = key === filter ? undefined : key;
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
				}, label, h('b', {}, digits(groups[key].length)))))),
		(app.id || total > PAGE || state.query !== undefined) && search(app, state, local, rows.length, total),
		state.stale && h('p.bad', { role: 'status' }, app.id && !state.snapshot
			? t`Some goal statuses are unavailable` : t`Updates interrupted. Showing the last known status.`),
		unreadable > 0 && h('p.bad', {}, t`Could not read ${count(unreadable, 'goal')}.`),
		unsaved && h('p.dim', {}, t`To switch goals, finish or discard your edits in the current goal first.`),
		!rows.length && !state.stale && !unreadable && h('p.dim', { role: 'status' },
			filter && terms.length && all.length ? t`No matches in this group. Select the group again to see all matches.`
				: filter || terms.length ? t`None found` : state.snapshot ? t`No other goals are active.` : t`Reading…`),
		h('ul', {}, rows.slice(0, limit).map(row => entry(app, row, local, unsaved, terms.length > 0))),
		rows.length > limit && h('button.link', { type: 'button', onclick: () => {
			state.limit += PAGE;
			app.afterDraw = () => document.querySelectorAll('.overview .activity-row')[limit]?.focus();
			app.schedule();
		} }, t`Show ${digits(Math.min(PAGE, rows.length - limit))} more`));
}

function entry(app, { project, label, goal, group, impact, duplicate }, local, unsaved, searching) {
	const { counts, needs } = goal;
	const reasons = [...new Set(needs.map(need => labels[need.kind]).filter(Boolean))];
	if (goal.state === 'interrupted') reasons.unshift(t`Run interrupted`);
	const status = reasons.length ? reasons.join(' · ') : STATES[goal.state];
	const progress = [
		counts.total > 0 && t`${digits(counts.integrated)} of ${digits(counts.total)} integrated`,
		goal.running && counts.working > 0 && t`${digits(counts.working)} working`,
		impact > 0 && t`One ticket holds up ${count(impact, 'ticket')}`,
	].filter(Boolean).join(' · ');
	return h('li', { key: JSON.stringify([project.path, goal.id]) },
		h('button.activity-row', { type: 'button', 'data-group': group, disabled: unsaved,
			onclick: () => app.go(project.path, goal.id) },
			h('span.activity-state', {}, status),
			h('span.activity-goal', {},
				h('strong', {}, goal.title),
				!local && h('span.dim', { title: project.path }, label),
				(duplicate || searching) && h('span.dim.goal-id', { dir: 'ltr' }, goal.id),
				progress && h('span.dim', {}, progress)),
			icon('arrow')));
}
