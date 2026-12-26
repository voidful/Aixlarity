// The user chooses which local programs get the project. The planner can
// split work but cannot recruit another provider by writing a name in a ticket.
import { icon } from './appearance.js';
import { choose } from './choice.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { agents, count, digits } from './words.js';

const trio = ['claude', 'codex', 'antigravity'];

export function teamPicker(app) {
	const { wish, executors } = app;
	const lead = wish.executor;
	if (!executors || lead === 'fake') {
		return;
	}
	const chosen = wish.team ?? [];
	const extra = trio.filter(id => id !== lead);
	const all = trio.includes(lead) && extra.every(id => chosen.includes(id));
	const pick = names => {
		wish.team = names;
		app.schedule();
	};
	const group = [...new Set([lead, ...trio, ...executors.map(agent => agent.id), ...chosen])].filter(id => id !== 'fake');
	return h('fieldset.local-team', { key: 'team' },
		h('legend', {}, icon('team'), t`Parallel team`),
		h('div.members', {}, group.map(id => {
			const offer = executors.find(one => one.id === id);
			const ready = offer && !offer.problem;
			const on = lead === id || chosen.includes(id);
			return h('label.member', { key: id, class: on && 'joined', title: offer?.version ?? '' },
				h('input', { type: 'checkbox', value: id, checked: on, disabled: lead === id,
					'aria-label': agents(id), onchange: event => pick(event.target.checked ? [...chosen, id] : chosen.filter(one => one !== id)) }),
				h('b', {}, agents(id)),
				h('small', { class: ready ? 'available' : on ? 'warn' : 'dim' },
					!ready ? t`Setup needed` : lead === id ? t`Plans the work` : t`Ready`));
		})),
		h('div.team-summary', {},
			trio.includes(lead) && h('button.link', { type: 'button', onclick: () => pick(all
				? chosen.filter(id => !extra.includes(id)) : [...new Set([...chosen, ...extra])]) },
				all ? t`Remove the two partners` : t`Use Claude, Codex and Antigravity`),
			h('span.dim', { role: 'status' }, wish.goalMode ? t`All selected programs can see the project. Limits apply to each program and the whole goal.` : chosen.length
				? t`New tickets rotate among ${chosen.length + 1} local programs. Independent tickets can run together. All selected providers see the project and share the budget.`
				: t`Select more agents to share new tickets. You can change assignments before starting.`)));
}

// Count authors separately from reviewers. Selecting a row is a shortcut
// to the existing ticket toolbar, with exactly the same approval rules.
export function assignments(app) {
	const { goal, rows } = app;
	const workers = new Map([goal.executor, ...(goal.team ?? [])].map(id => [id, []]));
	rows.forEach((row, index) => {
		if (row.stage === 'dropped' || row.suggested === 'add') {
			return;
		}
		const id = row.executor || goal.executor;
		if (!workers.has(id)) {
			workers.set(id, []);
		}
		workers.get(id).push(index);
	});
	if (workers.size < 2) {
		return;
	}
	return h('section.assignments', { key: 'assignments' }, h('h3', {}, t`Ticket assignments`),
		[...workers].map(([id, indexes]) => {
			const matching = indexes.map(index => rows[index]);
			const done = matching.filter(row => row.stage === 'integrated').length;
			const busy = matching.filter(row => row.stage === 'working' && !row.review_by).length;
			const review = rows.filter(row => row.stage === 'working' && row.review_by?.executor === id).length;
			const active = [busy && t`${digits(busy)} working`, review && t`${digits(review)} reviewing`].filter(Boolean).join(t`, `);
			const selected = indexes.length > 0 && app.chosen.size === indexes.length && indexes.every(i => app.chosen.has(i));
			return h('button.assignment', { key: id, type: 'button', disabled: !indexes.length,
				'aria-pressed': String(selected), title: t`Select tickets assigned to ${agents(id)}`,
				onclick: () => choose(app, selected ? [] : indexes) },
				h('b', {}, agents(id)), h('span.dim', {}, goal.mode === 'draft'
					? count(indexes.length, 'ticket') : t`${digits(done)} of ${digits(indexes.length)} integrated`),
				active && h('small', {}, active));
		}));
}
