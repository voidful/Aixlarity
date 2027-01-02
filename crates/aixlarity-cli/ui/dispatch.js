// The scheduler knows which ticket would get the last slot. Even in a
// draft we can show its next batch without starting or approving anything.
import { h } from './dom.js';
import { place, t } from './i18n.js';
import { agents, BRAKES, digits, STAGES } from './words.js';

export const reasons = {
	ready: t`Next batch`,
	prerequisite: t`Prerequisites`,
	check_dependency: t`Checks on hold`,
	overlap: t`Overlapping files`,
	workers: t`No free agents`,
	provider_capacity: t`Service at capacity`,
	cooldown: t`Rate limit`,
	quota: t`Low quota`,
	budget: t`Spending limit`,
	held: STAGES.held,
	planning: t`Replanning`,
	draining: t`Finishing up`,
};

export function dispatchText(app, row) {
	const { reason, executor, until } = row.dispatch;
	const { room, workers } = app.goal;
	const service = agents(executor);
	switch (reason) {
		case 'ready': {
			const batch = row.review_by ? t`Next review` : reasons.ready;
			return [batch, service].filter(Boolean).join(' · ');
		}
		case 'prerequisite': return t`Waiting for a prerequisite`;
		case 'check_dependency': return t`Checks need another ticket’s work.`;
		case 'held': return app.guest ? t`The owner put this ticket on hold.` : t`Release this ticket to put it back in the queue.`;
		case 'draining': return t`Only work already started can continue.`;
		case 'planning': return t`Waiting for the new plan.`;
		case 'workers': return room?.brake && BRAKES[room.brake]
			? t`Now ${room.agents} of ${workers}. ${BRAKES[room.brake]}`
			: t`All agent slots are taken for this batch.`;
		case 'provider_capacity': return service ? t`All slots for ${service} are taken.` : reasons.provider_capacity;
		case 'quota': return service ? t`Not enough ${service} quota for this ticket.` : t`No eligible service has enough quota.`;
		case 'budget': return app.goal.funding === 'client' ? t`Workload limit reached` : t`The remaining budget cannot cover this ticket.`;
		case 'overlap': return t`Another ticket needs the same files.`;
		case 'cooldown': {
			if (!until || !service) return reasons.cooldown;
			const when = new Date(until).toLocaleString(place, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' });
			return t`${service} rate limit until ${when}`;
		}
	}
}

export function dispatchReason(app, row, detail = false) {
	if (!row.dispatch) return;
	const { reason, other } = row.dispatch;
	// On the team page the full list of prerequisites is already linked.
	const link = (detail || reason === 'overlap') && Number.isInteger(other) && app.rows[other];
	return h('div.dispatch-reason', { 'data-reason': reason }, dispatchText(app, row),
		link && h('button.link', { type: 'button', onclick: () => app.select(other) }, link.title));
}

export function dispatchFilters(app, order) {
	const counts = new Map();
	for (const i of order) {
		const reason = app.rows[i].dispatch?.reason;
		if (reason) counts.set(reason, (counts.get(reason) ?? 0) + 1);
	}
	// If the last match starts while the user is reading, keep a way out.
	const keys = Object.keys(reasons).filter(key => counts.has(key) || key === app.dispatchFilter);
	if (!keys.length) return;
	return h('div.dispatch-filters', { role: 'group', 'aria-label': t`Filter by scheduling reason` },
		h('strong', {}, t`Dispatch preview`),
		keys.map(key => {
			const active = key === app.dispatchFilter;
			return h('button', { key, type: 'button', 'aria-pressed': String(active), 'data-dispatch': key,
				onclick: () => {
					app.dispatchFilter = active ? undefined : key;
					app.teamLimit = undefined;
					app.schedule();
				},
			}, key === 'budget' && app.goal.funding === 'client' ? t`Workload limit` : reasons[key], h('b', {}, digits(counts.get(key) ?? 0)), active && h('span', { 'aria-hidden': 'true' }, '×'));
		}));
}
