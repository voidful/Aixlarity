// The default is one request and one action. All adjustments are optional,
// including the switch to a source that could bill the user's API account.
import { icon } from './appearance.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { refresh } from './offer.js';
import { projectPairing } from './share.js';
import { choosePlanner, eligible, unavailableReason, usageReading } from './planning.js';
import { agents, bytes, count, digits, money } from './words.js';

function changeSource(app, funding) {
	const { wish } = app;
	if (wish.submitting || wish.funding === funding) return;
	// Keep hand-picked reviewers and caps. If one of the participants
	// cannot use the new source the form must say so, never drop a check.
	wish.funding = funding;
	if (wish.automatic) wish.model = wish.planning_model = '';
	app.routeWarning = undefined;
	app.keying = app.executors = app.machine = app.inventory = undefined;
	refresh(app);
}

export function sourcePicker(app) {
	const { wish } = app;
	return h('div.funding', { role: 'group', 'aria-label': t`Quota source` },
		[['client', t`Client or local`], ['api', t`API billing`]].map(([id, label]) => h('button', {
			key: id, type: 'button', 'aria-pressed': String(wish.funding === id), disabled: wish.submitting,
			onclick: event => {
				changeSource(app, id);
				// A keyboard switch returns to the draft. A tap on a compact
				// device must not summon the keyboard while reading setup help.
				if (event?.detail === 0) document.querySelector('.wish [name=text]')?.focus({ preventScroll: true });
			},
		}, label)));
}

export function adjust(field) {
	const panel = document.querySelector('.wish details.advanced');
	if (!panel) return;
	panel.open = true;
	const target = (field === 'team' ? panel.querySelector('.members input:enabled, .local-team summary')
		: field === 'pair' ? panel.querySelector('.pair-team, [data-reviewer]:enabled') ?? panel.querySelector('[name=executor]')
		: panel.querySelector(`[name="${field}"]:enabled`)) ?? panel.querySelector('summary');
	target.focus({ preventScroll: true });
	target.scrollIntoView({ block: 'center' });
	return target;
}

// A jump only moves focus. In particular, a shortcut must never change
// the billing source, add a provider, start a goal or approve a request.
export function jumps(app, home = false) {
	const mac = /mac|iphone|ipad/i.test(globalThis.navigator?.platform ?? '');
	const { wish } = app;
	const real = !home && wish.executor !== 'fake';
	const entries = [
		['E', t`What should be done?`, '.draft textarea'],
		home && ['O', t`Choose a folder…`, '.draft .primary'],
		home && app.hall.known.projects.length && ['1', t`Recent projects`, '.recent li button'],
		!home && ['Q', t`Quota source`, '.funding [aria-pressed=true]'],
		!home && ['R', t`Check again`, '.inspector .refresh'],
		!home && ['T', t`Who does it`, 'executor'],
		real && ['B', wish.funding === 'client' ? t`Workload limit` : t`Adjust the budget`, 'budget'],
		real && ['N', t`Total concurrent agents`, wish.goalMode ? 'parallel' : 'goal-mode'],
		real && ['C', t`Parallel team`, 'team'],
		real && ['V', t`Peer review`, 'reviewer'],
	].filter(Boolean);
	const jump = (dialog, target) => {
		dialog.close();
		if (target.startsWith('.')) document.querySelector(target)?.focus();
		else adjust(target);
	};
	const keys = event => {
		if (event.isComposing || event.keyCode === 229 || event.metaKey || event.ctrlKey || event.altKey) return;
		const item = entries.find(([key]) => key === event.key.toUpperCase());
		if (item && !event.repeat) {
			event.preventDefault();
			jump(event.currentTarget, item[2]);
		} else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			event.preventDefault();
			const buttons = [...event.currentTarget.querySelectorAll('button[data-jump]')];
			const index = buttons.indexOf(document.activeElement);
			buttons[(Math.max(0, index) + (event.key === 'ArrowUp' ? -1 : 1) + buttons.length) % buttons.length]?.focus();
		}
	};
	return [
		h('button.jumps', { type: 'button', 'aria-keyshortcuts': 'Control+k Meta+k', 'aria-haspopup': 'dialog',
			'aria-label': t`Jump to a control`, title: t`Jump to a control`,
			onclick: event => event.currentTarget.nextElementSibling.showModal() },
			icon('tune'), h('kbd', {}, mac ? '⌘K' : 'Ctrl K')),
		h('dialog.jump-list', { 'aria-labelledby': 'jump-title', onkeydown: keys,
			onclick: event => { if (event.target === event.currentTarget) event.currentTarget.close(); } },
			h('div', {},
				h('header', {}, h('h2', { id: 'jump-title' }, t`Jump to a control`),
					h('button', { type: 'button', 'aria-label': t`Close`, onclick: event => event.currentTarget.closest('dialog').close() }, '×')),
				entries.map(([key, label, target]) => h('button', { type: 'button', key, 'data-jump': key, autofocus: key === 'E',
					onclick: event => jump(event.currentTarget.closest('dialog'), target) },
					label, h('kbd', {}, key))))),
	];
}

function row(app, agent) {
	const active = app.wish.executor === agent.id;
	const ready = eligible(app, agent);
	const { window, expired } = usageReading(app, agent);
	const percent = window && (window.percent_left > 0 && window.percent_left < 1
		? '<' + digits(1) : digits(Math.floor(window.percent_left)));
	const status = agent.compatible === false ? t`Other source` :
		window?.percent_left === 0 ? t`Quota used up` :
		unavailableReason(app, agent) === 'pictures' ? t`Text only` : !ready ? t`Setup needed` :
		agent.local ? t`Local model` : expired ? t`Reading expired` : !window ? t`Quota unknown` :
			window.at ? t`Last seen ${percent}%` : t`${percent}% left`;
	return h('li.tool-state', { key: agent.id, class: active && 'selected' },
		h('i.dot', { class: ready && 'ready', 'aria-hidden': 'true' }),
		h('button.tool-name', { type: 'button', title: t`Choose the planner`, 'aria-pressed': String(active),
			disabled: agent.compatible === false || app.wish.submitting, onclick: () => {
				if (!choosePlanner(app, agent.id)) return;
				if (agent.problem) {
					app.afterDraw = () => {
						const field = document.querySelector(`.inspector .key[data-agent="${agent.id}"] input`);
						const target = field ?? document.querySelector('.inspector > .obstacle');
						if (field) field.focus({ preventScroll: true });
						target?.scrollIntoView({ block: 'nearest' });
					};
					app.schedule();
				}
			} },
			h('span', {}, agents(agent.id))),
		h('small', { class: !ready ? 'dim' : '' }, status));
}

function inventory(app, offers) {
	const other = app.inventory ?? [];
	if (!other.length && !offers.length) return;
	return h('details.available', { key: 'tools' },
		h('summary', {}, t`More platforms`),
		h('ul', {}, offers.map(agent => row(app, agent))),
		other.length > 0 && [
			h('h3', {}, t`Installed tools`),
			h('p.dim', {}, t`Detected only. These tools do not receive work or project data.`),
			h('ul', {}, other.map(name => h('li.tool-state', { key: name }, name))),
		]);
}

// Reveal the calculation on request. The estimate describes one snapshot
// before planning. The scheduler checks actual dependencies again at dispatch.
function reasoning({ wish }, { workers, budget, demand, factors, total, parallel }) {
	const { processors, disk, available, unknown, perTicket, ceiling } = factors;
	const usd = n => 'US' + money(n);
	const limit = n => n > 12 ? '12+' : digits(n);
	return h('details.allocation-reason', { key: 'why' },
		h('summary', {}, t`How was this estimated?`),
		wish.automatic && !wish.team?.length && !wish.reviewer &&
			h('p.dim', {}, t`One planner starts. Local models have priority, then quota, capacity and past runs guide the choice.`),
		wish.goalMode && [
			h('p', {}, t`Up to ${count(workers, 'agent')} suggested. The lowest limit wins.`),
			h('dl', {}, [
				[t`Request and team`, digits(demand)],
				[t`CPU capacity`, limit(processors)],
				[t`Disk space`, disk == null ? t`Unknown` : limit(disk)],
				[t`Selected tools`, limit(available)],
			].map(([label, value]) => h('div', {}, h('dt', {}, label), h('dd', {}, value)))),
			unknown && h('p.dim', {}, t`With no recent reading, each tool counts for up to 3 agents.`),
			wish.parallel && h('p', {}, t`Your limit is ${count(parallel, 'agent')}. Only independent tickets can run together.`),
		],
		h('p.dim', {}, t`Estimate ${usd(budget)}. We reserve US$2 and add ${'US$' + perTicket} × ${digits(demand)}, rounded up to a maximum of ${usd(ceiling)}.`),
		wish.usd && h('p', {}, t`Your limit is ${usd(total)}.`));
}

export function inspector(app, offer, limits, advanced, problems) {
	const { wish, machine, executors } = app;
	const real = executors?.filter(a => a.id !== 'fake') ?? [];
	const seen = real.filter(a => a.id === offer.id || wish.team?.includes(a.id) || wish.reviewer === a.id ||
		(a.compatible !== false && !a.problem));
	const extras = real.filter(a => !seen.includes(a));
	const api = wish.funding === 'api';
	const custom = !wish.automatic || wish.parallel || wish.usd || wish.limits || !wish.goalMode;
	const summary = api ? t`Estimated limit ${'US' + money(limits.total)}` :
		offer.local ? t`Local inference` : t`Client quota`;
	return h('aside.inspector', { 'aria-label': t`Run settings` },
		h('div.inspector-top', {}, h('h2', {}, icon('team'), t`AI tools`),
			h('button.refresh', { type: 'button', 'aria-label': t`Check again`, title: t`Check again`,
				onclick: event => {
					// A rescan disables its own button. Without an explicit
					// destination, keyboard users land back on the window.
					if (event.detail === 0) document.querySelector('.wish [name=text]')?.focus();
					refresh(app);
				}, disabled: app.checking || wish.submitting }, icon('again'))),
		executors ? [
			h('ul.tools', {}, seen.map(a => row(app, a))),
			inventory(app, extras),
		] : h('p.dim', { role: 'status' }, app.checking ? t`Checking sign-in and quota…` : t`Check the available tools again.`),
		problems,
		machine && h('section.machine', { key: 'machine' },
			h('h2', {}, icon('computer'), t`This computer`),
			h('p.dim', {}, [
				machine.processors && t`${digits(machine.processors)} logical CPUs`,
				machine.free_bytes != null && t`${bytes(machine.free_bytes)} free`,
			].filter(Boolean).join(' · ')),
			machine.low_disk && h('p.warn', { role: 'alert' }, t`Less than 1 GB available. Free up space before starting.`),
			machine.sandbox === false && h('p.warn', { role: 'alert' }, t`The sandbox is unavailable. Automatic execution is paused.`)),
		offer.id !== 'fake' && h('section.strategy', { key: 'limits' },
			h('h2', {}, icon('branch'), custom ? t`Custom settings` : t`Automatic allocation`),
			h('button.limit-readout', { type: 'button', onclick: () => adjust('budget'), title: api ? t`Adjust the budget` : t`Workload limit` }, summary, icon('tune'),
				h('span', {}, t`Adjust limits`)),
			!api && h('p.dim', {}, offer.local ? t`Uses the configured server on this computer.` :
				t`Uses your signed-in client. No switch to API billing.`),
			api && !wish.usd && h('p.dim', {}, t`The estimated limit adjusts as you type. Set a fixed amount in Advanced settings.`),
			executors && !app.checking && eligible(app, offer) && !problems.some(Boolean) && reasoning(app, limits)),
		h('details.advanced', { key: 'advanced', ontoggle: event => {
			const panel = event.currentTarget;
			if (panel.open && !panel.querySelector('.adjustments')?.contains(document.activeElement)) {
				panel.querySelector('summary').scrollIntoView({ block: 'start' });
			}
		} },
			h('summary', {}, icon('tune'), t`Advanced settings`, icon('chevron')),
			h('div.adjustments', {},
				!api && offer.id !== 'fake' &&
					h('p.dim', { key: 'reference' }, t`Work limit ${'US' + money(limits.total)} at API rates. This estimate controls workload and does not trigger API billing.`),
				advanced, projectPairing(app))));
}
