// Everything that waits for the user, and nothing else. Requests with the same
// cause are one decision. Its number is also on the ticket in the picture.
//
// What an agent waits for and what the user may look at when it suits them are two
// different things, and only the first one costs time. So they do not mix.

import { above, forgetPlan, planAgain } from './desk.js';
import { dashboard, focusLimits } from './allocation.js';
import { spotlight } from './coordination.js';
import { h } from './dom.js';
import { assignments } from './team.js';
import { editor } from './editor.js';
import { decisionsButton, openExplanation } from './explain.js';
import { edit } from './form.js';
import { limit } from './header.js';
import { calling, feedback } from './help.js';
import { fromProgram, t } from './i18n.js';
import { isOpen } from './layout.js';
import { willCall } from './notify.js';
import { readable } from './pictures.js';
import { prose } from './prose.js';
import { deliveriesButton, instructionIssues } from './deliveries.js';
import { goalGroup } from './overview.js';
import { serverNow } from './news.js';
import { recapButton } from './recap.js';
import { currentRequest, inGoal, requestButton, returnToRequests, sameRequest } from './requests.js';
import { chosenRevision, outdated, resultNotice } from './result.js';
import { CAUSES, count, digits, duration, money, workEstimate, workload } from './words.js';

/** More of the same kind are only listed when the user wants to see them. */
const LONGEST = 6;

/** Work stands still until these are decided. */
const URGENT = new Set(['approve', 'look', 'quotas', 'budget', 'paused', 'held']);
const isUrgent = need => URGENT.has(need.kind);

const nameOf = need => `${need.kind} ${need.title}`;

/** Those that were there before in the order they had, and the others after them. */
export function keepOrder(before, now, name) {
	const places = new Map(before.map((item, i) => [name(item), i]));
	const place = item => places.get(name(item)) ?? before.length;
	return [...now].sort((a, b) => place(a) - place(b));
}

/**
 * Put the decisions in order: what holds up most work comes first. `inUse`: the user
 * is among them. Then none changes its place, and what is new comes last; nobody
 * should have to look for the command they were just reading.
 */
export function arrange(app, inUse, target, oldestFirst = false) {
	app.spared ??= new Set();
	const before = inUse ? app.needs : [];
	const previous = new Map(app.needs.map(need => [nameOf(need), need]));
	const all = keepOrder(before, app.goal.needs, nameOf).map(need => {
		if (!need.items) return need;
		const prior = previous.get(nameOf(need));
		const items = keepOrder(prior && (inUse || prior.pin) ? prior.items : [], need.items, item => item.ticket);
		const card = { ...need, items };
		if (need === target && items.length > 1 && !prior) {
			// The requested item can be well below the six visible rows.
			// Start with just that item. Revealing its neighbours or receiving
			// new ones must never extend this selection on the owner's behalf.
			const wait = item => item.since || Number.MAX_SAFE_INTEGER;
			items.sort((a, b) => {
				const age = wait(a) - wait(b), impact = b.holds_up - a.holds_up;
				return oldestFirst ? age || impact : impact || age;
			});
			for (const item of items.slice(1)) app.spared.add(item.ticket);
			card.pin = { oldestFirst: oldestFirst || !items[0].holds_up };
		} else if (prior?.pin && items.length > 1 && sameRequest(items[0], prior.items[0])) {
			card.pin = prior.pin;
		}
		if (need.kind === 'approve' || need.kind === 'look') prepareBatch(app, card, prior);
		return card;
	});
	app.needs = [...all.filter(isUrgent), ...all.filter(need => !isUrgent(need))];
	const asked = app.needs.filter(isUrgent).flatMap(({ items = [] }) => items);
	app.asks = new Map(asked.map((item, i) => [item.ticket, { item, number: i + 1 }]));
	if (app.located && !currentRequest(app, app.located)) app.located = undefined;
}

/** An answer must never grow just because the list opened, moved or received news. */
function prepareBatch(app, need, prior) {
	const earlier = new Map(prior?.items.map(item => [item.ticket, item]));
	const replaced = prior && need.items.some(item => !sameRequest(item, earlier.get(item.ticket)));
	need.revision = (prior?.revision ?? 0) + Number(!!replaced);
	if (!prior) app.unfolded?.delete(nameOf(need));
	const folded = !app.unfolded?.has(nameOf(need));
	need.checklist = prior?.checklist || need.items.length > 1;
	need.items.forEach((item, index) => {
		const last = earlier.get(item.ticket);
		// A second request from the same ticket is a new decision too.
		if (prior ? !sameRequest(item, last) : folded && index >= LONGEST) {
			app.spared.add(item.ticket);
		}
		if (app.spared.has(item.ticket)) need.checklist = true;
	});
}

export function needs(app) {
	const { goal } = app;
	const urgent = app.needs.filter(isUrgent);
	const others = app.needs.filter(need => !isUrgent(need));
	const reminder = !goal.accepted && instructionIssues(app);
	// Keep the same category on both sides of the navigation. A result
	// awaiting review does not count as a blocked goal in the overview.
	const heading = goalGroup(goal) === 'review' && !reminder ? t`Ready to review` : t`Needs you`;
	return h('aside.side', { key: 'needs', 'aria-label': heading },
		h('div.needs-title', {},
			h('h2', { tabindex: -1 }, heading, app.needs.length > 0 && h('b.number', {},
				app.needs.length === 1 ? t`1 decision` : t`${digits(app.needs.length)} decisions`)),
			h('div.needs-tools', {}, deliveriesButton(app), recapButton(app))),
		requestButton(app),
		app.view !== 'result' && !app.needs.some(n => n.kind === 'accept') && reminder,
		app.needs.length === 0 && !reminder && h('p.calm', {}, calm(goal)),
		app.needs.length === 0 && goal.running && !willCall() && calling(app),
		urgent.map(need => decision(app, need)),
		urgent.length > 0 && others.length > 0 && h('h2.later', { key: 'later' }, t`When it suits you`),
		others.map(need => decision(app, need)),
		!goal.accepted && goal.counts.integrated > 0 && app.view !== 'result'
			&& !others.some(n => n.kind === 'accept') && h('div.partial-result', { key: 'partial' },
				resultNotice(app) || h('button.link', { type: 'button', onclick: app.look, 'data-result': 'preview' },
					t`Preview integrated work · ${count(goal.counts.integrated, 'ticket')}`)),
		spotlight(app),
		dashboard(app),
		assignments(app),
		goal.accepted && accepted(app),
		lately(app),
		feedback(app, true),
		!goal.running && h('div.away', {}, deletion(app, 'goal')));
}

/** The only thing on this page that cannot be undone. */
export function deletion(app, what) {
	const remove = async () => {
		if (await app.act('goals/remove')) {
			app.close();
		}
	};
	const name = what === 'plan' ? t`plan` : t`goal`;
	return above(app, 'delete', t`Delete this ${name}…`, () => [
		h('p', {}, what === 'plan'
			? t`This deletes its tickets for good. Your project stays as it is.`
			: t`This deletes ${app.goal.accepted ? t`its tickets and what the agents did` : t`its tickets, what the agents did and the result`} for good. Your project stays as it is.`),
		h('button.primary', { type: 'button', onclick: remove }, t`Delete this ${name}`),
	]);
}

function calm(goal) {
	switch (goal.state) {
		case 'running': return t`Nothing. The agents go on by themselves.`;
		case 'finishing': return t`Nothing. The tickets that are started will be finished.`;
		case 'stopping': return t`Nothing. The agents are being stopped.`;
		case 'accepted': return t`Nothing. The result is in your project, not committed.`;
		default: return t`Nothing happens until you resume.`;
	}
}

export function decision(app, need) {
	const body = { approve, look, suggestion, no_plan, held, quotas, budget, paused, accept }[need.kind];
	const first = need.items?.[0];
	const reveal = app.rows?.[app.reveal]?.id;
	if (reveal && need.items?.some((item, index) => index >= LONGEST && item.ticket === reveal)) {
		app.unfolded.add(nameOf(need));
	}
	return h('section.decision', {
		key: `${need.kind} ${need.title}`, class: need.kind, tabindex: -1,
		'data-tickets': need.items?.map(item => item.ticket).join(' '),
		'data-revision': need.revision,
		'aria-label': fromProgram(need.title),
	}, body(app, need, first));
}

const rowOf = (app, item) => app.indexOf(item.ticket);

/** The tickets behind a decision that the user can see. */
function shownOf(app, need) {
	if (app.unfolded.has(nameOf(need)) || need.items.length <= LONGEST) return need.items;
	if (!need.checklist) return need.items.slice(0, LONGEST);
	// Jumping to row 800 should not render 799 commands. Keep earlier
	// selections visible if sorting moves them beyond the initial six.
	return need.items.filter((item, index) =>
		index < LONGEST || checked(app, item) || sameRequest(item, app.located));
}

const checked = (app, item) => !app.spared.has(item.ticket) && !app.sent.has(item.call);

// The main action below a search hit can otherwise authorize only the
// unrelated rows that were already checked. Keep those checks, but require
// an explicit return to the group before acting on more than the hit.
function includesOthers(app, need, picked) {
	return !!app.located && need.items.some(item => sameRequest(item, app.located))
		&& picked.some(item => !sameRequest(item, app.located));
}

function groupNotice(app, need, picked) {
	if (!includesOthers(app, need, picked)) return;
	const here = inGoal(app);
	const group = event => {
		if (!here() || !app.needs.includes(need)) return;
		const summary = event.currentTarget.closest('.decision')?.querySelector('[data-summary]');
		app.located = undefined;
		app.schedule();
		app.afterDraw = () => {
			summary?.focus({ preventScroll: true });
			summary?.scrollIntoView({ block: 'center' });
		};
	};
	return h('div.group-notice', {}, h('span', { role: 'status' },
		t`Other tickets are checked. Select just this ticket or return to the group to act on the selection.`),
		h('button', { type: 'button', onclick: group }, t`Return to group`));
}

// Finding one request and selecting it for an answer are separate actions.
// An explicit selection never reaches across cards or submits a command.
function locatedActions(app, need, item, selected) {
	const one = selected.length === 1 && sameRequest(item, selected[0]);
	const here = inGoal(app);
	const only = event => {
		if (!here() || !currentRequest(app, item) || !app.needs.includes(need) || app.sent.has(item.call)) return;
		for (const other of need.items) app.spared.add(other.ticket);
		app.spared.delete(item.ticket);
		const row = event.currentTarget.closest('[data-located]');
		app.afterDraw = () => here() && row?.querySelector('.view-selection')?.focus({ preventScroll: true });
		app.schedule();
	};
	const go = event => {
		const summary = event.currentTarget.closest('.decision')?.querySelector('[data-summary]');
		summary?.focus({ preventScroll: true });
		summary?.scrollIntoView({ block: 'center' });
	};
	return h('div.located-actions', {},
		h('code', {}, item.ticket),
		need.checklist && !checked(app, item) && h('span.dim', {}, t`This ticket is unchecked.`),
		need.checklist && h('button', { type: 'button', disabled: one || app.sent.has(item.call),
			onclick: only }, one ? t`Only this ticket selected` : t`Select only this ticket`),
		need.checklist && h('button.view-selection', { type: 'button', onclick: go }, t`View selection`),
		returnToRequests(app));
}

/**
 * Lists them, each with its number. Where the answer may differ from one to the
 * next, the user can take some out of it.
 */
function tickets(app, need, content, canDiffer = false) {
	const { items } = need;
	const shown = shownOf(app, need);
	// Even when all workers have stopped, the owner can still be away.
	// Keep the execution timeline frozen but count time awaiting a reply.
	const now = serverNow(app);
	const grouped = items.length > 1 && need.holds_up > 0;
	const alike = grouped && items.every(item => item.holds_up === items[0].holds_up);
	const selected = app.rows?.[app.selected]?.id;
	const picked = canDiffer ? included(app, need) : [];
	const located = item => canDiffer && sameRequest(item, app.located);
	const tick = item => h('input', {
		type: 'checkbox', 'aria-label': t`Include ${item.title}`, checked: checked(app, item), disabled: app.sent.has(item.call),
		onchange: event => {
			app.spared[event.target.checked ? 'delete' : 'add'](item.ticket);
			app.schedule();
		},
	});
	return [need.pin && h('p.dim', {}, need.pin.oldestFirst
		? t`The first request had the longest wait when you opened this group.`
		: t`The first request held up the most tickets when you opened this group.`),
	grouped && h('p.dim.group-impact', {},
		t`Waiting on this group · ${count(need.holds_up, 'ticket')}`, ' ',
		items.reduce((n, item) => n + item.holds_up, 0) > need.holds_up && t`Shared tickets count once.`),
	h('ol.tickets', {},
		// A new question must not inherit a browser checkbox toggled just before this draw.
		shown.map(item => h('li', { key: `${item.ticket} ${item.call ?? item.failure_seq ?? ''} ${item.since}`,
			'data-located': located(item) && 'true', tabindex: located(item) ? -1 : undefined },
			h('div.which', { 'data-ticket': item.ticket },
				canDiffer && need.checklist && tick(item),
				h('button.link', { type: 'button', 'aria-current': selected === item.ticket && 'true',
					onclick: () => app.select(rowOf(app, item)) },
					app.asks.has(item.ticket) && h('b.number', {}, app.asks.get(item.ticket).number),
					selected === item.ticket ? h('strong', {}, item.title) : item.title),
				isUrgent(need) && h('time', { title: t`It has waited for so long` }, duration(now - item.since))),
			content(item),
			located(item) && locatedActions(app, need, item, picked),
			!alike && item.holds_up > 0 && h('span.dim', {}, t`Holds up ${count(item.holds_up, 'ticket')}`))),
		items.length > shown.length && h('li', { key: '#more' }, h('button', {
			type: 'button', onclick: () => {
				app.unfolded.add(nameOf(need));
				app.schedule();
			},
		}, t`Show ${digits(items.length - shown.length)} more`))),
	need.checklist && h('p.dim', { 'data-summary': 'true', tabindex: -1, 'aria-live': 'polite' },
		t`${digits(picked.length)} of ${digits(items.length)} selected`,
		picked.length === 1 && [' · ', h('code', {}, picked[0].ticket)],
		picked.length > 1 && shown.some(located)
			&& h('code.selection-ids', {}, picked.map(item => item.ticket).join(', '))),
	canDiffer && groupNotice(app, need, picked)];
}

/** Re-read the checkboxes at submission too: the next paint may still be pending. */
function included(app, need) {
	return shownOf(app, need).filter(item => checked(app, item));
}

/** "Allow", "Allow all 3" or "Allow 2 of 3" */
function forHowMany(verb, some, all) {
	return all.length < 2 || some.length === 0 ? verb
		: some.length === all.length ? t`${verb} all ${all.length}` : t`${verb} ${some.length} of ${all.length}`;
}

// ---- may it run this command ----

function approve(app, need) {
	const open = need.items.filter(item => !app.sent.has(item.call));
	const some = included(app, need);
	const none = some.length === 0 || includesOthers(app, need, some);
	const here = inGoal(app);
	const send = (allowed, note = null) => {
		if (!here()) return;
		const items = included(app, need);
		if (includesOthers(app, need, items)) return;
		if (!app.needs.includes(need) || items.some(item => !currentRequest(app, item))) {
			app.report(t`The request changed. Check the current decisions before answering.`);
			return;
		}
		app.refusing = undefined;
		const sent = app.sent;
		for (const item of items) {
			app.sent.add(item.call);
			app.tell({ do: 'answer', ticket: item.ticket, call: item.call, allowed, note }).then(taken => {
				// An agent still waits for an answer that got lost on the way.
				if (!taken && here() && app.sent === sent) {
					sent.delete(item.call);
					app.schedule();
				}
			});
		}
	};
	const refuse = event => {
		event.preventDefault();
		send(false, app.instead.trim() || null);
	};
	const askInstead = event => {
		if (!here() || !app.needs.includes(need) || includesOthers(app, need, included(app, need))) return;
		const card = event.target.closest('.decision');
		app.refusing = need.title;
		app.instead = '';
		app.afterDraw = () => card.querySelector('[name=note]')?.focus();
		app.schedule();
	};
	// Hardly anybody refuses because of danger alone. They want it done another way.
	const refusal = app.instead.trim()
		? t`${forHowMany(t`Refuse`, some, open)} and tell ${some.length > 1 ? 'them' : 'it'}`
		: forHowMany(t`Just refuse`, some, open);
	return [
		h('h3', {}, open.length > 1 ? t`May they run these?` : t`May it run this?`),
		h('p.cause', {}, fromProgram(need.title)),
		tickets(app, need, item => h('pre', {}, item.detail), true),
		app.refusing === need.title
			? h('form', { key: 'refuse', onsubmit: refuse },
				h('div.note', {}, h('input', {
					name: 'note', 'aria-label': t`What to do instead`,
					placeholder: some.length > 1 ? t`What should they do instead?` : t`What should it do instead?`,
					value: app.instead,
					oninput: event => {
						app.instead = event.target.value;
						app.schedule();
					},
				})),
				h('div.buttons', {},
					h('button.primary', { type: 'submit', disabled: none }, refusal),
					h('button', { type: 'button', onclick: () => {
						app.refusing = undefined;
						app.schedule();
					} }, t`Back`)))
			: h('div.buttons', { key: 'answer' },
				h('button.primary', { type: 'button', 'data-key': 'y', 'aria-keyshortcuts': 'Y', disabled: none, onclick: () => send(true) },
					forHowMany(t`Allow`, some, open), h('kbd', { 'aria-hidden': 'true' }, 'Y')),
				h('button', { type: 'button', 'data-key': 'n', 'aria-keyshortcuts': 'N', disabled: none, onclick: askInstead },
					t`No, do this instead…`, h('kbd', { 'aria-hidden': 'true' }, 'N'))),
	];
}

// ---- out of tries ----

function look(app, need) {
	const some = included(app, need);
	const blocked = includesOthers(app, need, some);
	const inspection = need.items.some(item => item.review);
	const withheld = need.items.some(item => item.context_blocked);
	const here = inGoal(app);
	const recover = async (items, resolution) => {
		if (!items.length || !here() || includesOthers(app, need, included(app, need))) return;
		// Never fall back to ticket names when the view predates failure IDs.
		// The engine also checks each record after queueing, under the goal lock.
		if (!app.needs.includes(need) || items.some(item => !Number.isSafeInteger(item.failure_seq) || !currentRequest(app, item))) {
			app.report(t`The request changed. Check the current decisions before answering.`);
			return;
		}
		const failures = items.map(item => ({ ticket: item.ticket, seq: item.failure_seq }));
		const reply = await app.tell({ do: 'resolve_failures', failures, resolution });
		if (here() && reply?.queued) app.report(t`Request queued. Check the tickets for updates.`);
		return reply;
	};
	const again = event => {
		event.preventDefault();
		const form = event.target;
		const note = new FormData(form).get('note') || null;
		recover(included(app, need), {
			action: 'retry', note,
			fresh: withheld || event.submitter?.name === 'over',
		}).then(reply => {
			if (reply && form.isConnected && (new FormData(form).get('note') || null) === note) form.reset();
		});
	};
	const several = need.items.length > 1;
	// A recheck skips the author. A required review must still take place.
	const canCheck = item => item.can_be_checked && !item.context_blocked;
	const checkable = some.filter(canCheck);
	const recheck = () => {
		recover(included(app, need).filter(canCheck), { action: 'recheck' });
	};
	return [
		h('h3', {}, inspection ? t`Check the flagged changes` : several ? t`${need.items.length} tickets are stuck` : t`A ticket is stuck`),
		h('p.cause', {}, fromProgram(need.title)),
		tickets(app, need, item => [
			item.review && h('button', { type: 'button', onclick: () => {
				app.select(rowOf(app, item));
				app.afterDraw = () => document.querySelector('.drawer .proof')?.focus();
			} }, t`Inspect risks and decide`),
			item.said && h('div.says', {}, prose(item.said)),
			item.detail && h('pre.short', {}, withheld ? fromProgram(item.detail) : item.detail.replace(/Rate limit reached\. Automatic retries stopped\. Check your usage before retrying\.$/, fromProgram)),
		], true),
		withheld && h('p.dim', {}, t`The reply was withheld. Check the task before starting a new session.`),
		checkable.length > 0 && app.goal.reviewer && h('p.dim', {}, t`Checking again includes a new peer review, charged to the ticket.`),
		h('form', { onsubmit: again },
			h('div.note', {}, h('input', { name: 'note', 'aria-label': t`A hint for the agent`, placeholder: t`A hint for the agent (optional)` })),
			h('div.buttons', {},
				!withheld && h('button.primary', { type: 'submit', disabled: !some.length || blocked, title: t`It goes on where it stopped` },
					!several || some.length === 0 ? t`Try again`
						: some.length === need.items.length ? t`Try all again` : t`Try ${some.length} again`),
				h('button', { type: 'submit', disabled: !some.length || blocked, name: 'over', title: t`A new agent begins with the newest code` },
					t`Start over`),
				checkable.length > 0 && h('button', { key: 'recheck', type: 'button', disabled: blocked, onclick: recheck, title: app.goal.reviewer ? undefined : t`Without an agent, so it costs nothing` },
					checkable.length > 1 ? t`Check ${checkable.length} again` : t`Check again`),
				// Not every ticket can be done as it is written.
				!several && h('button', { type: 'button', onclick: () => edit(app, rowOf(app, need.items[0])) }, t`Edit…`))),
	];
}

// ---- tickets that an agent wrote for the user's words ----

function suggestion(app, need) {
	const { request, running, budget_usd } = app.goal;
	const { forecast } = app;
	const longer = forecast?.without === undefined || forecast.pace.basis === 0 || forecast.unaffordable || app.goal.counts.held || !running
		? undefined : forecast.finish - forecast.without;
	const costs = [
		longer !== undefined && (longer > 1000 ? t`about ${duration(longer)} longer` : t`no longer than now`),
		budget_usd !== null && request.most_usd > 0 && (app.goal.funding === 'client'
			? t`up to ${workload(request.most_usd, budget_usd)} of the workload limit` : t`at most ${money(request.most_usd)} more`),
	].filter(Boolean).join(t`, `);
	const what = { new: undefined, changed: t`would change`, removed: t`would be removed` };
	return [
		h('h3', {}, t`${fromProgram(need.title)}?`),
		h('p.cause.lines', {}, t`For “`, readable(request.text), t`”`),
		costs && h('p', {}, costs[0].toUpperCase() + costs.slice(1), t`.`),
		request.note && h('div.says', {}, prose(request.note)),
		decisionsButton(app, true),
		tickets(app, need, item => what[item.detail] && h('span.dim', {}, what[item.detail])),
		request.why && h('p.warn', {}, t`It does not fit any more: ${fromProgram(request.why)}.`),
		h('div.buttons', {},
			request.why
				? h('button.primary', { key: 'again', type: 'button', onclick: () => planAgain(app) }, t`Plan again`)
				: h('button.primary', { key: 'adopt', type: 'button', 'data-key': 'y', 'aria-keyshortcuts': 'Y', onclick: () => app.tell({ do: 'adopt' }) },
					adoptIt(request), h('kbd', { 'aria-hidden': 'true' }, 'Y')),
			h('button', { type: 'button', onclick: () => {
				app.verb = 'plan';
				app.focusDesk();
			} }, t`Change…`),
			h('button', { type: 'button', onclick: () => app.tell({ do: 'dismiss' }) }, t`Discard`)),
	];
}

function adoptIt({ add, change, remove }) {
	return change.length + remove.length > 0 ? t`Do it` : add.length === 1 ? t`Add it` : t`Add them`;
}

function no_plan(app, need) {
	const { request } = app.goal;
	return [
		h('h3', {}, t`Your words did not become tickets`),
		h('p.cause', {}, fromProgram(request.why ?? need.title)),
		h('p.says', {}, readable(request.text)),
		h('div.buttons', {},
			h('button.primary', { type: 'button', onclick: () => planAgain(app) }, t`Try again`),
			h('button', { type: 'button', onclick: () => forgetPlan(app) },
				request.revises ? t`Keep the last suggestion` : t`Forget it`)),
	];
}

function held(app, need) {
	const { id, project } = app;
	const open = row => row?.held && isOpen(row);
	const all = app.rows.filter(open).map(row => row.id);
	const selected = app.rows[app.selected];
	// Inspecting one repair must not release unrelated work on the same
	// goal. Keep the bulk action explicit and bound to the displayed set.
	const one = all.length > 1 && open(selected);
	const release = tickets => {
		if (app.guest || app.id !== id || app.project !== project || !tickets.length) return;
		const current = new Set(app.rows.filter(open).map(row => row.id));
		if (tickets.every(ticket => current.has(ticket))) app.tell({ do: 'hold', tickets, on: false });
	};
	return [
		h('h3', {}, t`Tickets are on hold`),
		h('p', {}, t`${fromProgram(need.title)}.`),
		all.length > 1 && !one && h('p.dim', {}, t`Select a ticket to release it separately.`),
		h('div.buttons', {},
			one && h('button.primary', { type: 'button', key: selected.id,
				onclick: () => release([selected.id]) }, t`Release only ${selected.id}`),
			h('button', { type: 'button', class: !one && 'primary', disabled: !all.length,
				onclick: () => release(all) }, all.length === 1 ? t`Let it go on` : t`Release all ${digits(all.length)} tickets`)),
	];
}

// ---- the goal as a whole ----

function quotas(app, need) {
	return [
		h('h3', {}, fromProgram(need.title)),
		app.goal.quotas?.length > 0 && !app.goal.accepted && h('button.primary', { type: 'button', onclick: focusLimits }, t`Adjust allocation`),
	];
}

function budget(app, need) {
	if (app.goal.funding === 'client') return [
		h('h3', {}, t`Workload limit reached`), h('p', {}, workEstimate(app.goal)), limit(app),
	];
	return [h('h3', {}, t`The spending limit is reached`), h('p', {}, fromProgram(need.title)), limit(app)];
}

function paused(app, need) {
	return [
		h('h3', {}, t`It paused itself`),
		h('p', {}, fromProgram(need.title)),
		h('button.primary', { type: 'button', onclick: () => app.tell({ do: 'mode', mode: 'running' }) }, t`Resume`),
	];
}

function accept(app, need) {
	const toLookAt = need.items ?? [];
	const put = resultAction(app, 'goals/accept');
	return [
		h('h3', {}, t`All tickets are integrated`),
		h('p', {}, outdated(app)
			? t`Review the latest changes before applying or sending the result.`
			: app.preview?.comparing
				? t`To apply or send the whole result, review All changes first.`
				: t`Your project has not changed yet. Look at the result, then put it in. Nothing will be committed.`),
		app.view !== 'result' && instructionIssues(app),
		app.view !== 'result' && resultNotice(app),
		!outdated(app) && !app.resultFailed && decisionsButton(app),
		app.goal.weak_checks && h('p.warn', { role: 'status', 'data-weak-checks': 'true' },
			t`Some checks cannot verify the result. Review the evidence before applying.`, ' ',
			!app.guest && !app.form && h('button.link', { type: 'button', 'aria-haspopup': 'dialog',
				onclick: event => openExplanation(app, undefined, undefined, event.currentTarget, { filter: 'missing' }),
			}, t`Missing evidence`)),
		// Passed checks make people look less closely, also at what no check covers.
		toLookAt.length > 0 && [
			h('p.cause', {}, t`No check can judge this, only you:`),
			tickets(app, need, item => h('p.lines', {}, item.detail)),
		],
		h('div.buttons', {},
			app.view !== 'result' && !outdated(app) && !app.resultFailed && h('button.primary', {
				key: 'look', type: 'button', 'data-result': 'look', onclick: app.look,
			}, t`Look at the result`),
			h('button', {
				// The primary button swaps from reading to writing. Break
				// pointer and keyboard focus when leaving that view.
				key: app.view === 'result' ? 'put-preview' : 'put-card',
				type: 'button', 'data-result': 'apply', disabled: !put,
				class: app.view === 'result' && 'primary', onclick: put,
			}, t`Put into my project`),
			!outdated(app) && editor(app)),
		branch(app),
	];
}

/** The other way out, for whoever works together on GitHub or has no editor here. */
function branch(app) {
	const { goal: { published }, info } = app;
	if (!info?.origin) {
		return null;
	}
	const send = resultAction(app, 'goals/publish');
	return h('div.branch', { key: 'branch' },
		published && h('p', {}, t`${info.origin} has it as the branch `, h('code', {}, published.branch),
			published.newest ? t`. ` : t`, without the newest tickets. `,
			published.page && h('a', { href: published.page, target: '_blank', rel: 'noreferrer' },
				published.page.includes('/merge_requests/') ? t`Open a merge request` : t`Open a pull request`)),
		!published && h('p', {}, t`Or leave your project as it is, and send the result as a new branch. Whoever sees that repository sees the branch.`),
		!published?.newest && h('button', { type: 'button', 'data-result': 'send', disabled: !send, onclick: send },
			t`Send ${published ? t`them ` : ''}to ${info.origin}`));
}

/** Bind the click to the actual card, including a direct click from
 * the timeline. A late click cannot select another project's result. */
function resultAction(app, method) {
	const { id, project, preview, view, overview } = app;
	const revision = chosenRevision(app);
	const publish = method === 'goals/publish';
	const origin = publish ? app.info?.origin : undefined;
	const destination = publish ? app.info?.origin_version : undefined;
	if (!revision || (publish && (!origin || !destination))) return;
	return async () => {
		if (app.id !== id || app.project !== project || app.view !== view || app.overview !== overview
			|| app.preview !== preview || chosenRevision(app) !== revision
			|| (publish ? app.info?.origin !== origin || app.info?.origin_version !== destination
				|| app.goal.published?.newest : app.goal.accepted)) return;
		const token = app.sendingResult = {};
		app.schedule();
		try {
			const params = publish ? { revision, origin, origin_version: destination } : { revision };
			const answer = await app.act(method, params, project);
			if (answer && app.sendingResult === token) {
				app.report(publish ? t`Sent to ${origin}. Nothing is merged.`
					: t`${count(answer.files, 'file')} changed in your project. Nothing is committed.`);
			}
		} finally {
			if (app.sendingResult === token) {
				app.sendingResult = undefined;
				app.schedule();
			}
		}
	};
}

function accepted(app) {
	const undo = async () => {
		const answer = await app.act('goals/undo');
		if (answer) {
			app.report(t`${count(answer.files, 'file')} put back. What you changed since then stays.`);
		}
	};
	return h('div', { key: 'accepted' },
		h('div.buttons', {},
			app.view !== 'result' && h('button', { key: 'look', type: 'button', onclick: app.look }, t`Look at the result`),
			h('button', { key: 'undo', type: 'button', onclick: undo }, t`Take it out again`),
			editor(app)),
		branch(app));
}

// ---- what happened by itself ----

function lately(app) {
	const now = serverNow(app);
	return app.lately.length > 0 && h('section.lately', { key: 'lately' },
		h('h2', {}, t`Lately`),
		h('ol', {}, app.lately.map(({ ticket, at, cause, again }) =>
			h('li', { key: `${ticket} ${at}`, class: cause ? 'failed' : 'done' },
				h('button.link', { type: 'button', onclick: () => app.select(ticket) }, app.rows[ticket].title),
				h('span.dim', {}, cause ? CAUSES[cause] : t`integrated`, again && t`, tries again`,
					t` · ${duration(now - at)} ago`)))));
}
