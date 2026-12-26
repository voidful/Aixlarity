// A promise allows work to start early. Counting all the downstream tickets
// as blocked would confuse a possible effect with an actual wait.
import { toggle } from './choice.js';
import { dispatchFilters, dispatchReason } from './dispatch.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { isOpen, isWanted } from './layout.js';
import { waitButton, waitOverviewButton } from './waits.js';
import { agents, count, digits, doing, duration, reliesOn, reviewerName, standing, stageLabel } from './words.js';

const PAGE = 24;

/** A diamond can reach the same ticket twice. Work backwards from the leaves,
 * unioning sets of reachable tickets. At the limit of 5,000 tickets the bits
 * take about 3 MB even if each ticket depends on the previous one. */
export function handoffs(rows) {
	const links = rows.map(() => ({ before: [], promises: [], next: [], impact: 0 }));
	let waiting = 0, checks = 0, reviews = 0;
	rows.forEach((row, i) => {
		if (!isOpen(row)) return;
		const open = j => rows[j] && isOpen(rows[j]);
		const link = links[i];
		link.before = row.depends_on.filter(open);
		link.promises = reliesOn(row).filter(open);
		for (const j of [...link.before, ...link.promises]) links[j].next.push(i);
		// The scheduler knows when even a verified ticket or a pending
		// review needs another result. Older snapshots only have stages.
		if (row.dispatch) {
			if (row.dispatch.reason === 'prerequisite') waiting++;
			if (row.dispatch.reason === 'check_dependency') checks++;
		} else {
			if (standing(row) === 'waiting' && link.before.length) waiting++;
			if (standing(row) === 'claimed' && link.promises.length) checks++;
		}
		if (standing(row) === 'working' && row.review_by) reviews++;
	});
	const left = links.map(link => link.next.length);
	const ready = left.flatMap((n, i) => n ? [] : [i]);
	const width = Math.ceil(rows.length / 32);
	const bits = [];
	while (ready.length) {
		const i = ready.pop();
		const link = links[i];
		const reach = bits[i];
		if (reach) {
			for (let word of reach) {
				while (word) {
					link.impact++;
					word &= word - 1;
				}
			}
		}
		for (const j of [...link.before, ...link.promises]) {
			const parent = bits[j] ??= new Uint32Array(width);
			parent[i >>> 5] |= 1 << (i % 32);
			if (reach) {
				for (let k = 0; k < width; k++) parent[k] |= reach[k];
			}
			if (--left[j] === 0) ready.push(j);
		}
	}
	const order = rows.flatMap((row, i) => isWanted(row) ? [i] : []);
	const rank = i => {
		const stage = standing(rows[i]);
		if (stage === 'asking' || stage === 'parked') return 0;
		if (!isOpen(rows[i])) return 4;
		if (links[i].impact) return 1;
		return stage === 'waiting' || stage === 'held' ? 3 : 2;
	};
	order.sort((a, b) => rank(a) - rank(b) || links[b].impact - links[a].impact || a - b);
	return { links, order, waiting, checks, reviews };
}

// No traversal when only the clock moves. Rows are replaced in news.js.
export const graph = app => app.handoffs ??= handoffs(app.rows);

/** Direct handoffs first, with a single route to each later ticket. */
export function downstream(links, start) {
	const seen = new Set([start]);
	const result = [];
	for (const from of seen) {
		for (const index of links[from].next) {
			if (seen.has(index)) continue;
			seen.add(index);
			result.push({ index, from });
		}
	}
	return result;
}

export function spotlight(app) {
	if (app.view === 'team' || app.goal.counts.total < 2 || app.goal.counts.integrated === app.goal.counts.total) return;
	const { links, order } = graph(app);
	const index = order.find(i => links[i].impact);
	if (index === undefined) return;
	const focus = () => {
		app.only = undefined;
		app.filter = '';
		app.recentFirst = false;
		app.expandedTeam = index;
		app.teamLimit = app.teamChildren = PAGE;
		app.reveal = app.cursor = index;
		app.see('team');
		app.afterDraw = () => document.querySelector(`.handoff[data-index="${index}"] .inspect`)?.focus({ preventScroll: true });
	};
	return h('button.focus-team', { key: 'focus-team', type: 'button', onclick: focus },
		h('strong', {}, t`See ${count(links[index].impact, 'ticket')} downstream`, h('span', { 'aria-hidden': 'true' }, ' ↗')),
		h('span', {}, app.rows[index].title));
}

const inspect = (app, index) => event => event.shiftKey || event.ctrlKey || event.metaKey
	? toggle(app, index) : app.select(index);

const updated = row => Math.max(row.since, row.doing?.at ?? 0);

export function coordination(app) {
	const { rows } = app;
	const { links, order, waiting, checks, reviews } = graph(app);
	// Keep the card under the pointer while live updates arrive. A change
	// of search or order still takes effect immediately.
	const last = app.teamOrder;
	const filtered = order.filter(i => app.matches(rows[i]));
	if (last && performance.now() < app.teamInUse && last.sort === app.recentFirst
		&& last.filter === app.filter && last.only === app.only && last.dispatch === app.dispatchFilter) {
		filtered.sort((a, b) => (last.places.get(a) ?? Infinity) - (last.places.get(b) ?? Infinity));
	} else if (app.recentFirst) {
		filtered.sort((a, b) => updated(rows[b]) - updated(rows[a]));
	}
	app.teamOrder = { sort: app.recentFirst, filter: app.filter, only: app.only, dispatch: app.dispatchFilter,
		places: new Map(filtered.map((index, position) => [index, position])) };
	const limit = app.teamLimit ?? PAGE;
	const position = filtered.indexOf(app.reveal);
	if (position >= limit) app.teamLimit = position + 1;
	const visible = filtered.slice(0, app.teamLimit ?? PAGE);
	const more = filtered.length - visible.length;
	const sort = (label, recent) => h('button', {
		type: 'button', 'aria-pressed': String(Boolean(app.recentFirst) === recent),
		class: Boolean(app.recentFirst) === recent && 'on', onclick: () => {
			app.recentFirst = recent;
			app.teamLimit = PAGE;
			app.schedule();
		},
	}, label);
	const use = () => { app.teamInUse = performance.now() + 4000; };
	return h('section.coordination', { key: 'team', 'aria-label': t`Team`,
		onpointermove: use, onwheel: use, onkeydown: use },
		h('div.team-heading', {},
			h('h2', {}, t`Team activity`),
			h('span.group', { role: 'group', 'aria-label': t`Sort tickets` },
				sort(t`Impact`, false), sort(t`Latest activity`, true))),
		h('div.team-summary-counts', {},
			h('span', {}, h('b', {}, digits(waiting)), t`Waiting for a prerequisite`),
			h('span', {}, h('b', {}, digits(checks)), t`Waiting to run checks`),
			h('span', {}, h('b', {}, digits(reviews)), t`In peer review`)),
		waitOverviewButton(app),
		dispatchFilters(app, order),
		h('p.dim', {}, app.recentFirst
			? t`Latest updates first. Totals cover the whole goal.`
			: t`Decisions first, then downstream impact. Totals cover the whole goal.`),
		!visible.length && h('p', {}, t`None found`),
		visible.map(i => handoff(app, i, links)),
		more > 0 && h('button.team-more', { type: 'button', onclick: () => {
			app.teamLimit = limit + PAGE;
			app.schedule();
		} }, t`Show ${digits(Math.min(more, PAGE))} more`));
}

function handoff(app, i, links) {
	const row = app.rows[i];
	const { impact, before, promises } = links[i];
	const status = standing(row);
	const open = app.expandedTeam === i && impact > 0;
	const owner = [agents(row.executor || app.goal.executor), row.model].filter(Boolean).join(' · ');
	const time = app.now() - updated(row);
	const note = before.length && status === 'waiting' ? undefined : doing(app, row);
	const incoming = (label, indexes) => indexes.length > 0 && h('div.incoming', {},
		h('span.dim', {}, label), indexes.map(index => h('button.link', {
			key: index, type: 'button', onclick: inspect(app, index),
		}, app.rows[index].title)));
	return h('article.handoff', { key: row.id, 'data-index': i,
		class: [app.chosen.has(i) && 'selected', open && 'expanded'].filter(Boolean).join(' ') },
		h('div.handoff-head', {},
			h('span', {}, h(`i.swatch.${status}`, {}), stageLabel(app, status)),
			h('span.owner', {}, owner, row.review_by && ` → ${reviewerName(row.review_by)}`),
			app.goal.running && time > 0 && h('time.dim', {}, t`${duration(time)} ago`)),
		h('div.handoff-body', {},
			h('button.inspect', { type: 'button', onclick: inspect(app, i) }, row.title),
			impact > 0 && h('button.downstream', {
				type: 'button', 'aria-expanded': String(open), onclick: () => {
					app.expandedTeam = open ? undefined : i;
					app.teamChildren = PAGE;
					app.schedule();
				},
			}, t`${digits(impact)} downstream`, h('span', { 'aria-hidden': 'true' }, open ? ' −' : ' +'))),
		note && note !== stageLabel(app, status).toLowerCase() && h('p.dim', {}, note),
		dispatchReason(app, row),
		waitButton(app, i),
		incoming(t`Starts after`, before),
		incoming(t`Checks depend on`, promises),
		open && dependents(app, i, links));
}

function dependents(app, i, links) {
	const all = downstream(links, i);
	const shown = app.teamChildren ?? PAGE;
	return h('div.dependents', {}, all.slice(0, shown).map(({ index, from }) => {
		const row = app.rows[index];
		const label = links[index].before.includes(from) ? t`Starts after` : t`Checks depend on`;
		return h('button', { key: index, type: 'button', onclick: inspect(app, index) },
			h('span', {}, h(`i.swatch.${standing(row)}`, {}), row.title),
			h('small.dim', {}, agents(row.executor || app.goal.executor), ' · ', stageLabel(app, standing(row)), ' · ', label, ' ', app.rows[from].title));
	}), all.length > shown && h('button.link', { type: 'button', onclick: () => {
		app.teamChildren = shown + PAGE;
		app.schedule();
	} }, t`Show ${digits(Math.min(all.length - shown, PAGE))} more`));
}
