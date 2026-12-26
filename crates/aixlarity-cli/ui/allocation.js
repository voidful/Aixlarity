// The user's spending ceilings and a program's usage window are independent.
// Default limits track the whole goal until a provider gets its own value.
import { h } from './dom.js';
import { t } from './i18n.js';
import { agents, money } from './words.js';

function selected(wish) {
	return [...new Set([wish.executor, ...(wish.team ?? []), wish.reviewer].filter(Boolean))];
}

const most = (app, id) => Math.min(100, app.executors?.find(a => a.id === id)?.most_workers ?? 100);
const total = wish => Number(wish.parallel ?? 12);

export function allocation(app) {
	const { wish } = app;
	if (!wish.goalMode || wish.executor === 'fake') {
		return {};
	}
	const quotas = Object.fromEntries(selected(wish).map(id => {
		const values = wish.limits?.[id];
		return [id, {
			usd: Number(values?.usd || wish.usd),
			workers: Number(values?.workers || Math.min(most(app, id), total(wish))),
		}];
	}));
	return { workers: total(wish), quotas };
}

function number(label, name, value, props) {
	return h('label', {}, h('span', {}, label), h('input', {
		name, type: 'number', min: 1, max: 100, step: 1, value: String(value ?? ''), ...props,
	}));
}

function inputs(id, values, usdProps, workerProps) {
	return h('div.quota-fields', { key: id },
		h('b', {}, agents(id)),
		number(t`Limit · US$`, `usd-${id}`, values?.usd, {
			min: 0, max: undefined, step: 'any', 'aria-label': t`${agents(id)} spending limit in US dollars`, ...usdProps,
		}),
		number(t`Agents`, `agents-${id}`, values?.workers, {
			'aria-label': t`Concurrent agents for ${agents(id)}`, ...workerProps,
		}));
}

export function goalMode(app) {
	const { wish } = app;
	const on = Boolean(wish.goalMode);
	const update = (id, key) => event => {
		wish.limits ??= {};
		wish.limits[id] ??= {};
		wish.limits[id][key] = event.target.value;
		app.schedule();
	};
	return h('section.goal-mode', { key: 'allocation', class: on && 'enabled' },
		h('div.mode-heading', {},
			h('label.mode-toggle', {},
				h('input', { type: 'checkbox', name: 'goal-mode', checked: on, onchange: event => {
					wish.goalMode = event.target.checked;
					app.schedule();
				} }),
				h('b', {}, t`Goal mode`)),
			on && number(t`Total concurrent agents`, 'parallel', wish.parallel ?? 12, { required: true, oninput: event => {
				wish.parallel = event.target.value;
				app.schedule();
			} })),
		h('p.dim', {}, t`Review the plan, then run independent tickets in parallel. New work goes to the selected programs with more capacity left.`),
		on && [
			h('div.quota-grid', {}, selected(wish).map(id => inputs(id, wish.limits?.[id],
				{ min: id === wish.executor ? '0.01' : 0, placeholder: wish.usd || t`Total`, oninput: update(id, 'usd') },
				{ max: most(app, id), placeholder: Math.min(most(app, id), total(wish)), oninput: update(id, 'workers') }))),
			h('p.dim', {}, t`Blank fields follow the overall limits. Estimates use API prices, including planning and review. Your subscription balance is separate.`),
		]);
}

function editor(app) {
	const id = app.goal.id;
	const saving = app.savingAllocation === id;
	const submit = async event => {
		event.preventDefault();
		if (app.savingAllocation === id) {
			return;
		}
		const values = new FormData(event.target);
		const quotas = Object.fromEntries(app.goal.quotas.map(({ executor: id }) => [id, {
			usd: Number(values.get(`usd-${id}`)), workers: Number(values.get(`agents-${id}`)),
		}]));
		// Keep the response from an earlier save from replacing the user's
		// next edit. A draft's provider limits update asynchronously.
		app.savingAllocation = id;
		app.schedule();
		try {
			await app.tell({ do: 'quotas', quotas });
		} finally {
			if (app.savingAllocation === id) {
				app.savingAllocation = undefined;
				app.schedule();
			}
		}
	};
	return h('details.quota-editor', {}, h('summary', {}, t`Adjust allocation`),
		h('form', { onsubmit: submit },
			app.goal.quotas.map(q => inputs(q.executor, q, { required: true, disabled: saving }, { required: true, disabled: saving })),
			h('p.dim', {}, t`Set a limit to zero to pause new work. Running tickets keep their reservations. Your total budget still applies.`),
			h('button.primary', { type: 'submit', disabled: saving }, saving ? t`Applying limits…` : t`Apply limits`)));
}

export function dashboard(app) {
	const { goal, rows } = app;
	if (!goal.quotas?.length) {
		return;
	}
	return h('section.allocation', { key: `allocation-${goal.id}` },
		h('h3', {}, t`Goal mode`),
		h('p.dim', {}, t`Only unstarted, unpinned tickets can switch programs. Planning and review count toward these limits.`),
		goal.quotas.map(q => {
			const queued = rows.filter(row => row.stage === 'waiting' && (row.review_by?.executor || row.executor || goal.executor) === q.executor).length;
			const waiting = q.resting_until && new Date(q.resting_until).toLocaleString();
			const left = q.window ? t`Usage window · ${Math.round(q.window.percent_left)}% left` : t`Plan usage unavailable`;
			const state = waiting ? t`Rate limited until ${waiting}` : q.remaining_usd <= 0 && q.active === 0 ? t`Limit reached` : left;
			const used = q.usd ? Math.min(100, 100 * q.spent_usd / q.usd) : 0;
			const held = q.usd ? Math.min(100, 100 * (q.spent_usd + q.reserved_usd) / q.usd) : 0;
			return h('div.quota-card', { key: q.executor },
				h('i.quota-dial', { 'aria-hidden': 'true', style: { '--used': `${used}%`, '--held': `${held}%` } }),
				h('div.quota-name', {}, h('b', {}, agents(q.executor)), h('strong', {}, q.next !== undefined
					? t`${q.next}/${q.capacity} in first batch` : t`${q.active}/${q.capacity} active`)),
				h('small', {}, t`${money(q.remaining_usd)} of ${money(q.usd)} left · ${queued} waiting`),
				h('small.dim', {}, t`Used ${money(q.spent_usd)} · reserved ${money(q.reserved_usd)}`),
				h('small', { class: q.remaining_usd <= 0 && !q.active ? 'warn' : 'dim' }, state));
		}),
		!goal.accepted && editor(app));
}
