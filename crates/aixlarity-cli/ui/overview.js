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
	let unreadable = 0;
	for (const project of projects) {
		unreadable += project.unreadable || 0;
		for (const goal of project.activity || []) {
			const group = classify(goal);
			if (!group) continue;
			const impact = goal.needs.reduce((n, need) => Math.max(n, need.most_held_up || 0), 0);
			groups[group].push({ project, goal, impact, group });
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
		const data = project
			? await request('goals/list', { summary: true, skip: id }, project)
			: await request('projects/list');
		if (overview !== app.overview) return;
		if (id) {
			overview.others = data.goals.filter(goal => goal.id !== id && classify(goal) === 'attention').length;
			overview.unreadable = data.goals.some(goal => goal.error);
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

export function otherGoals({ overview }) {
	if (!overview) return;
	const { stale, others, unreadable } = overview;
	if (stale || unreadable) {
		const label = t`Some goal statuses are unavailable`;
		return h('b.number', { title: label, 'aria-label': label }, '!');
	}
	if (!others) return;
	const label = t`Other goals needing attention · ${digits(others)}`;
	return h('b.number', { title: label, 'aria-label': label }, digits(others));
}

const tabs = { attention: t`Needs you`, running: t`Running`, review: t`Ready to review` };

export function overview(app) {
	const state = app.overview;
	if (!state) return;
	const local = Boolean(app.project);
	const projects = local ? [{ path: app.project, activity: app.workspace.goals,
		unreadable: app.workspace.goals.filter(g => g.error).length }] : app.hall.known.projects;
	const { groups, unreadable } = activity(projects);
	const filter = state.filter;
	const all = Object.values(groups).flat();
	if (!all.length && !state.stale && !unreadable && !filter) return;
	const rows = filter ? groups[filter] : all;
	const limit = state.limit;
	const choose = key => {
		state.filter = key === filter ? undefined : key;
		state.limit = PAGE;
		app.schedule();
	};
	const title = local ? t`Goal activity` : t`Across recent projects`;
	return h('section.overview', { key: 'activity', 'aria-label': title },
		h('div.overview-top', {},
			h('h2', {}, icon('team'), title),
			h('div.overview-filters', { role: 'group', 'aria-label': t`Filter goals` },
				Object.entries(tabs).map(([key, label]) => h('button', {
					key, type: 'button', 'data-group': key, 'aria-pressed': String(filter === key),
					disabled: !groups[key].length && key !== filter, onclick: () => choose(key),
				}, label, h('b', {}, digits(groups[key].length)))))),
		state.stale && h('p.bad', { role: 'status' }, t`Updates interrupted. Showing the last known status.`),
		unreadable > 0 && h('p.bad', {}, t`Could not read ${count(unreadable, 'goal')}.`),
		filter && !rows.length && h('p.dim', {}, t`None found`),
		h('ul', {}, rows.slice(0, limit).map(row => entry(app, row, local))),
		rows.length > limit && h('button.link', { type: 'button', onclick: () => {
			state.limit += PAGE;
			app.schedule();
		} }, t`Show ${digits(Math.min(PAGE, rows.length - limit))} more`));
}

function entry(app, { project, goal, group, impact }, local) {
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
		h('button.activity-row', { type: 'button', 'data-group': group,
			onclick: () => app.go(project.path, goal.id) },
			h('span.activity-state', {}, status),
			h('span.activity-goal', {},
				h('strong', {}, goal.title),
				!local && h('span.dim', {}, project.path),
				progress && h('span.dim', {}, progress)),
			icon('arrow')));
}
