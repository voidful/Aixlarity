// The user's spending ceilings and a program's usage window are independent.
// Default limits track the whole goal until a provider gets its own value.
import { h } from './dom.js';
import { amounts, service } from './planning.js';
import { t } from './i18n.js';
import { forgetLimits, limits, previewLimits, previewPanel, previewStatus, same } from './quota-preview.js';
import { agents, money, workEstimate, workload } from './words.js';

function selected(wish) {
	return [...new Set([wish.executor, ...(wish.team ?? []), wish.reviewer].filter(Boolean))];
}

const most = (app, id) => Math.min(100, app.executors?.find(a => a.id === id)?.most_workers ?? 100);


export function allocation(app) {
	const { wish } = app;
	if (!wish.goalMode || wish.executor === 'fake') {
		return {};
	}
	const { total, parallel } = amounts(app);
	const quotas = Object.fromEntries(selected(wish).map(id => {
		const values = wish.limits?.[id];
		return [id, {
			usd: Number(values?.usd || total),
			workers: Number(values?.workers || Math.min(most(app, id), parallel)),
		}];
	}));
	return { workers: parallel, quotas };
}

// A placeholder is not a number. Native spinner buttons would start at
// the minimum (often one cent) rather than the suggested amount. Render
// the suggestion as a value but keep it out of manual overrides until
// the user edits it. An empty field follows the suggestion again on blur.
export function limitInput(name, value, props) {
	const automatic = !value && value !== 0 && Number.isFinite(props.placeholder);
	return h('input', {
		name, type: 'number', min: 1, max: 100, step: 1, ...props,
		value: String(automatic ? props.placeholder : value ?? ''),
		class: automatic && 'auto-limit',
		onfocus: event => { if (automatic) event.target.select(); },
		// WebKit collapses the selection *after* click. A person who
		// types 1.25 over a suggested 4 would otherwise submit 41.25.
		// Leave native steppers, edits and newly focused fields alone.
		onclick: event => {
			const input = event.currentTarget;
			if (!automatic || !input.value) return;
			setTimeout(() => {
				if (document.activeElement === input && input.classList.contains('auto-limit') &&
					input.value === String(props.placeholder)) input.select();
			}, 0);
		},
		oninput: event => {
			// Keep an unfinished decimal or cleared field editable until blur.
			const input = event.target;
			input.editingLimit = !input.value;
			props.oninput(event);
		},
		onblur: event => {
			event.target.editingLimit = false;
			if (automatic && !event.target.value) event.target.value = String(props.placeholder);
		},
	});
}

function number(label, name, value, props) {
	return h('label', {}, h('span', {}, label), limitInput(name, value, props));
}

function inputs(id, values, client, usdProps, workerProps) {
	return h('div.quota-fields', { key: id },
		h('b', {}, agents(id)),
		number(client ? t`Workload · US$ estimate` : t`Limit · US$`, `usd-${id}`, values?.usd, {
			min: 0, max: undefined, step: 'any', ...usdProps,
			'aria-label': client ? t`${agents(id)} workload limit in estimated US dollars` : t`${agents(id)} spending limit in US dollars`,
		}),
		number(t`Agents`, `agents-${id}`, values?.workers, {
			'aria-label': t`Concurrent agents for ${agents(id)}`, ...workerProps,
		}));
}

export function goalMode(app) {
	const { wish } = app;
	const on = Boolean(wish.goalMode);
	const { total, parallel, workers } = amounts(app);
	const update = (id, key) => event => {
		wish.limits ??= {};
		wish.limits[id] ??= {};
		wish.limits[id][key] = event.target.value;
		app.schedule();
	};
	return h('section.goal-mode', { key: 'allocation', class: on && 'enabled' },
		on && h('div.mode-heading', {},
			number(t`Total concurrent agents`, 'parallel', wish.parallel ?? '', { placeholder: wish.funding ? workers : 12, oninput: event => {
				wish.parallel = event.target.value;
				app.schedule();
			} })),
		h('button.link.back-to-request', { type: 'button', onclick: () => {
			const form = document.querySelector('.wish');
			(form?.querySelector('button[type=submit]:enabled') ?? form?.querySelector('[name=text]'))?.focus();
		} }, t`Go to the submit button`),
		h('div.mode-heading', {},
			h('label.mode-toggle', {},
				h('input', { type: 'checkbox', name: 'goal-mode', checked: on, onchange: event => {
					wish.goalMode = event.target.checked;
					app.schedule();
				} }),
				h('b', {}, t`Goal mode`))),
		h('p.dim', {}, t`Independent tickets run together. More work goes to tools with more capacity left.`),
		on && [
			h('div.quota-grid', {}, selected(wish).map(id => inputs(id, wish.limits?.[id], wish.funding === 'client',
				{ min: id === wish.executor ? '0.01' : 0, placeholder: wish.funding ? total : wish.usd || t`Total`, oninput: update(id, 'usd') },
				{ max: most(app, id), placeholder: Math.min(most(app, id), parallel), oninput: update(id, 'workers') }))),
			h('p.dim', {}, t`Blank fields follow the overall limits. Estimates use API prices, including planning and review. Your subscription balance is separate.`),
		]);
}

export function focusLimits() {
	const editor = document.querySelector('.quota-editor');
	if (!editor) return;
	editor.open = true;
	// A repeated Enter on Start should not also confirm or discard a budget.
	const target = editor.querySelector('[role=alert]') ?? editor.querySelector('input:not(:disabled)') ?? editor.querySelector('summary');
	target.focus();
	target.scrollIntoView({ block: 'center' });
}

export function reviewLimits(app, command) {
	if (!app.quotaEdit || command.do !== 'mode' || command.mode !== 'running') return false;
	app.quotaEdit.review = true;
	app.popover = undefined;
	app.afterDraw = focusLimits;
	app.schedule();
	return true;
}

function editor(app) {
	const { id, quotas } = app.goal;
	const saving = app.savingAllocation === id;
	const edit = app.quotaEdit;
	const status = previewStatus(app);
	const previous = edit?.previous ?? limits(quotas);
	const values = edit?.values ?? previous;
	const field = (name, key) => ({
		required: true, disabled: saving,
		oninput(event) {
			if (app.savingAllocation === id) return;
			// Two keystrokes can land between paints. Always copy the latest
			// field text, but keep the baseline visible when editing began.
			const current = app.quotaEdit?.values ?? values;
			previewLimits(app, app.quotaEdit?.previous ?? previous, {
				...current, [name]: { ...current[name], [key]: event.target.value },
			});
		},
	});
	const canApply = () => ['ready', 'older'].includes(previewStatus(app));
	const submit = async event => {
		event.preventDefault();
		if (app.savingAllocation === id || app.quotaEdit !== edit || !canApply()) return;
		app.savingAllocation = id;
		app.schedule();
		try {
			const result = await app.tell({ do: 'adjust_quotas', previous, quotas: edit.quotas });
			if (app.quotaEdit !== edit || !result) return;
			const current = limits(app.goal.quotas);
			// A busy engine may acknowledge the command before applying it.
			// The live cards always show the journal, never optimistic values.
			if (same(edit.quotas, current) || same(previous, current)) {
				forgetLimits(app);
				if (!same(edit.quotas, current)) app.report(t`Sent the limits. Waiting for the goal to update.`);
			}
		} finally {
			if (app.savingAllocation === id && (!app.quotaEdit || app.quotaEdit === edit)) {
				app.savingAllocation = undefined;
				app.schedule();
			}
		}
	};
	return h('details.quota-editor', {}, h('summary', {}, t`Adjust allocation`,
		edit && !saving && h('span.warn', {}, ' · ', t`Not applied`)),
		h('form', { onsubmit: submit },
			app.goal.funding === 'client' && h('p.dim', {}, workEstimate(app.goal)),
			quotas.map(q => inputs(q.executor, values[q.executor] ?? q, app.goal.funding === 'client', field(q.executor, 'usd'), field(q.executor, 'workers'))),
			h('p.dim', {}, t`Set a limit to zero to pause new work. Running tickets keep their reservations. Your total budget still applies.`),
			saving ? null : previewPanel(app, status),
			edit?.review && !saving && h('p.warn', { role: 'alert', tabindex: -1 },
				t`Apply the new limits or load the current ones, then start or resume.`),
			edit && !saving && ['running', 'draining'].includes(app.goal.mode) &&
				h('p.dim', {}, t`Applying limits can start eligible work immediately and use your budget.`),
			h('div.quota-actions', {},
				h('button.primary', { type: 'submit', disabled: saving || !canApply() }, saving ? t`Applying limits…` : t`Apply limits`),
				edit && h('button', { type: 'button', disabled: saving, onclick: () => forgetLimits(app) }, t`Load current limits`))));
}

export function dashboard(app) {
	const { goal, rows } = app;
	const client = goal.funding === 'client';
	if (!goal.quotas?.length) {
		return;
	}
	return h('section.allocation', { key: `allocation-${goal.id}` },
		h('h3', {}, t`Goal mode`),
		h('p.dim', {}, t`Only unstarted, unpinned tickets can switch programs. Planning and review count toward these limits.`),
		goal.quotas.map(q => {
			const queued = rows.filter(row => row.stage === 'waiting' && (row.review_by?.executor || row.executor || goal.executor) === q.executor).length;
			const waiting = q.resting_until && new Date(q.resting_until).toLocaleString();
			const left = client && service(q.executor) === 'local' ? t`Local model` :
				q.window ? t`Usage window · ${Math.round(q.window.percent_left)}% left` : t`Plan usage unavailable`;
			const state = waiting ? t`Rate limited until ${waiting}` : q.remaining_usd <= 0 && q.active === 0 ? t`Limit reached` : left;
			const used = q.usd ? Math.min(100, 100 * q.spent_usd / q.usd) : 0;
			const held = q.usd ? Math.min(100, 100 * (q.spent_usd + q.reserved_usd) / q.usd) : 0;
			return h('div.quota-card', { key: q.executor },
				h('i.quota-dial', { 'aria-hidden': 'true', style: { '--used': `${used}%`, '--held': `${held}%` } }),
				h('div.quota-name', {}, h('b', {}, agents(q.executor)), h('strong', {}, q.next !== undefined
					? t`${q.next}/${q.capacity} in first batch` : t`${q.active}/${q.capacity} active`)),
				client ? h('small', {}, t`${queued} waiting · ${workload(q.spent_usd, q.usd)} used · ${workload(q.reserved_usd, q.usd)} reserved`) : [
					h('small', {}, t`${money(q.remaining_usd)} of ${money(q.usd)} left · ${queued} waiting`),
					h('small.dim', {}, t`Used ${money(q.spent_usd)} · reserved ${money(q.reserved_usd)}`)],
				h('small', { class: q.remaining_usd <= 0 && !q.active ? 'warn' : 'dim' }, state));
		}),
		!goal.accepted && editor(app));
}
