// One journal snapshot per opening. The report is deliberately separate from
// the live queue: scrolling or following a dependency must not acknowledge,
// retry, accept, or send the contents of a ticket to another agent.
import { call, Locked } from './api.js';
import { dispatchText } from './dispatch.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { ticketSearch } from './ticket-search.js';
import { agents, CAUSES, digits, fold, reviewerName, STATES, STAGES } from './words.js';

const PAGE = 24;
const labels = {
	all: t`All tickets`, unfinished: t`Not integrated`, missing: t`Missing evidence`,
	manual: t`Manual checks`, changed: t`Edited again`, withheld: t`Had blocked handoffs`, recovered: t`Recovered`,
	decisions: t`Planning decisions`,
};
const reversal = {
	irreversible: t`Irreversible`, hard_to_reverse: t`Hard to reverse`,
	unknown: t`Reversibility uncertain`, reversible: t`Reversible`,
};
const reversalOrder = Object.keys(reversal);
const risk = decision => {
	const rank = reversalOrder.indexOf(decision.reversibility);
	return rank < 0 ? 2 : rank;
};

export function buildReport(data) {
	const byId = new Map(), next = new Map(), search = new Map();
	const groups = Object.fromEntries(Object.keys(labels).map(key => [key, []]));
	for (const item of data.tickets) {
		byId.set(item.id, item);
		for (const id of new Set([...item.depends_on, ...item.relies_on])) {
			if (!next.has(id)) next.set(id, []);
			next.get(id).push(item.id);
		}
		const roles = [item.assigned, item.author?.by, item.reviewer, item.review?.by].filter(Boolean);
		search.set(item.id, fold([item.id, item.title, item.decision?.choice, item.decision?.alternative, ...item.files,
			...(item.author?.model_check?.reported ?? []), ...(item.review?.model_check?.reported ?? []),
			...roles.flatMap(role => [role.executor, agents(role.executor), role.model])].join('\n')));
		groups.all.push(item.id);
		if (!item.order) groups.unfinished.push(item.id);
		else if (!item.proven) groups.missing.push(item.id);
		else if (item.last_failure) groups.recovered.push(item.id);
		if (item.manual) groups.manual.push(item.id);
		if (item.changed_again?.length) groups.changed.push(item.id);
		if (item.history.withheld) groups.withheld.push(item.id);
		if (item.decision) groups.decisions.push(item.id);
	}
	// Decisions first, then incomplete proof, then live work. Preserve the
	// order of integration for delivered changes touching the same file.
	const priority = id => {
		const item = byId.get(id);
		if (['asking', 'parked'].includes(item.stage)) return -3;
		if (item.order && !item.proven) return -2;
		return item.order ?? -1;
	};
	for (const ids of Object.values(groups)) ids.sort((a, b) => priority(a) - priority(b));
	groups.decisions.sort((a, b) => risk(byId.get(a).decision) - risk(byId.get(b).decision));
	return { data, byId, next, search, groups };
}

export function matching(report, query, filter, exactFile = false) {
	const ids = report.groups[filter];
	// Search is forgiving. A file link, however, attributes work. Keep case
	// and directory boundaries, and never include a mention in a title.
	if (exactFile === 'integrated') {
		// A result can only have contributors that were actually integrated.
		// A proposal touching the same path must not claim authorship.
		return ids.filter(id => {
			const item = report.byId.get(id);
			return item.order && item.files.includes(query);
		}).sort((a, b) => report.byId.get(a).order - report.byId.get(b).order);
	}
	if (exactFile) return ids.filter(id => report.byId.get(id).files.includes(query));
	const term = fold(query).trim();
	return term ? ids.filter(id => report.search.get(id).includes(term)) : ids;
}

export function explainButton(app, ticket) {
	if (app.guest || app.form) return;
	return h('button.explain-open', {
		id: ticket ? 'explain-ticket' : 'explain-team', type: 'button', 'aria-haspopup': 'dialog',
		onclick: event => openExplanation(app, ticket, call, event.currentTarget),
	}, h('svg', { width: 17, height: 17, viewBox: '0 0 20 20', 'aria-hidden': 'true',
		fill: 'none', stroke: 'currentColor', 'stroke-linecap': 'round', 'stroke-width': 1.5 },
		h('path', { d: 'M8 4h9M8 10h9M8 16h9M3.5 6v2m0 4v2' }),
		[4, 10, 16].map(cy => h('circle', { cx: 3.5, cy, r: 1.9 }))), t`Team report`);
}

export function decisionsButton(app, plan = false) {
	const { id, project } = app;
	const available = () => app.id === id && app.project === project && !app.guest && !app.form
		&& (plan ? app.goal.has_plan_decisions : app.goal.has_decisions);
	if (!available()) return;
	return h('button.link', {
		type: 'button', 'aria-haspopup': 'dialog', 'data-decision-notes': plan ? 'plan' : 'result',
		onclick: event => {
			if (!available()) return;
			const preview = app.view === 'result' ? app.preview : undefined;
			if (app.view === 'result' && (!preview || app.readingResult || app.resultFailed || preview.stale || preview.comparing
				|| preview.revision !== app.goal.result_revision)) return;
			return openExplanation(app, undefined, call, event.currentTarget, { filter: 'decisions', plan, preview });
		},
	}, t`Review planning decisions`);
}

export async function openExplanation(app, ticket, request = call, trigger, previous) {
	if (app.guest || app.form) return;
	const { project, id } = app;
	const state = app.explanation = {
		loading: true, filter: previous?.filter ?? 'all', query: previous?.query ?? '',
		exactFile: previous?.exactFile, selected: ticket, preview: previous?.preview,
		plan: previous?.plan ?? false,
		limit: PAGE, detail: previous?.detail ?? Boolean(ticket), trigger,
	};
	const here = () => app.explanation === state && app.id === id && app.project === project && !app.guest;
	app.popover = undefined;
	app.schedule();
	try {
		const data = await request('goals/explain', { goal: id }, project);
		if (!here()) return;
		if (data.goal !== id) throw new Error();
		const { preview } = state;
		if (preview && (app.preview !== preview || preview.comparing || preview.stale ||
			app.goal.result_revision !== preview.revision || data.result_revision !== preview.revision)) {
			// Keep a different result out of the dialog, even on a retry.
			state.mismatch = true;
			state.loading = false;
			app.schedule();
			return;
		}
		const report = state.report = buildReport(data);
		if (!report.groups[state.filter].length) state.filter = 'all';
		if (ticket && !report.byId.has(ticket)) state.removed = true;
		if (state.removed || (!ticket && !preview)) state.detail = false;
		const matches = matching(report, state.query, state.filter, state.exactFile);
		state.selected = !state.removed && ticket && (state.detail || matches.includes(ticket)) ? ticket : matches[0];
		state.limit = Math.max(PAGE, matches.indexOf(state.selected) + 1);
		if (!state.selected) state.detail = false;
	} catch (error) {
		if (!here()) return;
		state.error = error instanceof Locked ? t`Reopen the app to reconnect.` : t`Could not load the team report.`;
	}
	state.loading = false;
	app.schedule();
}

function close(app, restore = true) {
	const trigger = app.explanation.trigger;
	app.explanation = undefined;
	if (restore) app.afterDraw = () => trigger?.isConnected && trigger.focus({ preventScroll: true });
	app.schedule();
}

function jump(app, id, linked = false) {
	const state = app.explanation;
	if (!state?.report.byId.has(id)) return;
	if (linked === true && state.selected) state.back = [...(state.back ?? []).slice(-19), state.selected];
	else if (!linked) state.back = [];
	state.selected = id;
	state.detail = true;
	state.fileLimit = PAGE;
	state.linkLimit = PAGE;
	app.afterDraw = () => {
		const detail = document.querySelector('#team-report .report-detail');
		if (detail) { detail.scrollTop = 0; detail.querySelector('h3')?.focus({ preventScroll: true }); }
	};
	app.schedule();
}

function phase(item) {
	if (item.held) return STAGES.held;
	if (item.state === 'under peer review') return t`In peer review`;
	if (item.state === 'waiting for peer review') return t`Waiting for peer review`;
	if (item.stage === 'claimed') return t`Agent reported completion`;
	if (item.stage === 'verified') return t`Passed in isolation`;
	return STAGES[item.stage];
}

function directory(app, state) {
	const { report, filter, query, limit, exactFile } = state;
	const ids = matching(report, query, filter, exactFile);
	const set = (value, group = filter, exact = false) => {
		Object.assign(state, { filter: group, query: value, exactFile: exact, selected: matching(report, value, group, exact)[0],
			limit: PAGE, back: [], fileLimit: PAGE, linkLimit: PAGE, detail: false });
		app.schedule();
	};
	return h('section.report-list', { 'aria-label': t`All tickets` },
		h('div.report-filters', {}, Object.entries(labels).map(([key, label]) => {
			const n = report.groups[key].length;
			return (key === 'all' || n > 0) && h('button', {
				key, type: 'button', 'data-group': key, 'aria-pressed': String(filter === key),
				onclick: () => set(query, key, exactFile),
			}, label, ' ', digits(n));
		})),
		ticketSearch({ label: exactFile ? t`Exact file path` : t`Find work`, placeholder: t`File, agent, title or ID`, value: query,
			found: ids.length, total: report.groups[filter].length, change: value => set(value), target: 'li button' }),
		!ids.length && exactFile === 'integrated' && h('p.dim', { role: 'status' },
			t`No integrated ticket matches this exact path and filter.`),
		h('ul', { key: filter + '/' + query }, ids.slice(0, limit).map(id => {
			const row = report.byId.get(id);
			return h('li', { key: id },
				h('button', { type: 'button', 'data-ticket': id, 'aria-current': String(id === state.selected),
					onclick: () => jump(app, id) },
					h('span', {}, h(`i.swatch.${row.held ? 'held' : row.stage}`, {}), row.title),
					h('small', {}, row.id, ' · ', row.order && !row.proven ? t`Missing evidence` : phase(row))));
		})),
		ids.length > limit && h('button.more', { type: 'button', onclick: () => {
			state.limit += PAGE;
			app.afterDraw = () => document.querySelector(`#team-report li:nth-child(${limit + 1}) button`)?.focus();
			app.schedule();
		} }, t`Show more`));
}

function evidence(label, checks) {
	if (!checks) return;
	const status = checks.passed ? t`Passed` : checks.failed || !checks.commit ? t`Did not pass` : t`Missing evidence`;
	return step(label, checks.seq, status, [
		t`${checks.executed} executed · ${checks.cached} cached · ${checks.failed} failed · ${checks.expected} expected`,
		checks.commit && h('code', { title: checks.commit }, checks.commit.slice(0, 12)),
	]);
}

function designDecision(decision) {
	const fields = [
		[t`Alternative considered`, decision.alternative],
		[t`Why this choice`, decision.reason],
		[t`Who or what it affects`, decision.impact],
		[t`Reversibility`, reversal[decision.reversibility] ?? reversal.unknown],
	];
	return h('div.design-decision', {},
		h('strong', { dir: 'auto' }, decision.choice),
		h('dl', {}, fields.map(([title, value]) => [h('dt', {}, title), h('dd', { dir: 'auto' }, value)])));
}

function planDecisions(app, state) {
	const entries = (state.report.data.plan_decisions ?? []).toSorted((a, b) => risk(a.decision) - risk(b.decision));
	const limit = state.limit;
	return h('section.report-planning', {},
		!entries.length && h('p.dim', { role: 'status' }, t`No decisions recorded for this plan.`),
		entries.slice(0, limit).map(({ ticket, title, decision }) => h('article', { key: ticket },
			h('h3', { dir: 'auto', tabindex: -1 }, title, ' · ', h('code', {}, ticket)), designDecision(decision))),
		entries.length > limit && h('button.more', { type: 'button', onclick: () => {
			state.limit += PAGE;
			app.afterDraw = () => document.querySelector(`#team-report .report-planning article:nth-of-type(${limit + 1}) h3`)?.focus();
			app.schedule();
		} }, t`Show more`));
}

function step(label, seq, value, detail) {
	return h('li', {}, h('span', {}, label, seq && h('small', {}, ' #', String(seq))),
		h('div', {}, h('b', {}, value), detail && h('p.dim', {}, detail)));
}

function actor({ by, model_check: check }) {
	const label = [agents(by.executor)];
	if (by.model || check) label.push(t`Requested model`, by.model || t`Use the tool’s default`);
	if (check) {
		label.push(t`Reported model`, check.reported.join(' → ') || t`Not reported`);
		if (check.invalid) label.push(t`Could not verify the reported name.`);
		else if (check.rerouted) label.push(t`The service reported a model change.`);
		else if (check.mismatch) label.push(t`Reported model differs`);
	}
	return label.join(' · ');
}

function review(item) {
	const peer = item.review;
	if (!peer) return step(t`Peer review`, undefined,
		item.reviewer ? t`Planned · ${reviewerName(item.reviewer)}` : t`Not configured`);
	const status = {
		running: t`In peer review`, approved: t`Peer approved`, flagged: t`Peer raised a concern`,
		rejected: t`Changes requested`, interrupted: t`Review interrupted`,
		incomplete: t`Review incomplete`, withheld: t`Handoff blocked`,
	};
	return [
		step(t`Peer review`, peer.decided ?? peer.started, status[peer.verdict], actor(peer)),
		peer.confirmed && step(t`Owner decision`, peer.confirmed, t`Owner confirmed the flagged change`),
	];
}

function brief(item) {
	if (item.order && item.check_gap) return t`This ticket was integrated without reliable check evidence.`;
	if (item.order && !item.proven) return t`This ticket was integrated, but its check or review records are incomplete.`;
	if (item.cause === 'context_blocked') return [t`Handoff blocked`, ' · ', t`The reply was withheld. Check the task before starting a new session.`];
	if (item.cause) return CAUSES[item.cause];
	if (item.stage === 'asking') return t`Review the request on your computer.`;
	if (item.dispatch) return dispatchText({ goal: {} }, { ...item, review_by: item.state === 'waiting for peer review' });
	if (item.stage === 'integrated') return t`Integrated in position ${item.order}`;
	return phase(item);
}

function setback(item) {
	const problem = item.last_failure;
	if (!problem || problem.seq === item.failure_seq) return;
	const checkpoint = {
		agent: t`Agent`, isolation: t`Isolated checks`, review: t`Peer review`, integration: t`Integration checks`,
	}[problem.checkpoint];
	return h('span.report-setback', {}, t`Earlier issue`, ' · ', checkpoint, ' #', String(problem.seq),
		' · ', CAUSES[problem.cause]);
}

function gapMessage(gap) {
	switch (gap) {
		case 'constant': return t`A check always succeeds.`;
		case 'output_only': return t`A check only prints text.`;
		case 'masked_failure': return t`A check ignores failures.`;
	}
}

function detail(app, state) {
	const { report, selected, back, linkLimit = PAGE, fileLimit = PAGE } = state;
	const item = report.byId.get(selected);
	if (!item) return;
	const { author, assigned, history } = item;
	const links = (label, ids) => ids?.length > 0 && h('div', {},
		h('h4', {}, label),
		ids.slice(0, linkLimit).map(id => {
			const other = report.byId.get(id);
			return other ? h('button.link', { key: id, type: 'button', 'data-link': id, onclick: () => jump(app, id, true) },
				other.title, h('small', {}, ' · ', id, ' →')) : h('span', {}, id);
		}),
		ids.length > linkLimit && h('button.link', { type: 'button', onclick: () => {
			state.linkLimit = linkLimit + PAGE; app.schedule();
		} }, t`Show more`));
	const current = app.rows[app.indexOf?.(item.id)];
	const fresh = current && current.stage !== 'dropped' && current.version <= report.data.sequence;
	const list = () => {
		state.detail = false;
		app.afterDraw = () => (document.querySelector('#team-report [aria-current=true]') ??
			document.querySelector('#team-report input'))?.focus();
		app.schedule();
	};
	return h('article.report-detail', { key: selected },
		h('div.report-nav', {},
			h('button.link.report-return', { type: 'button', onclick: list }, '← ', t`All tickets`),
			back?.length > 0 && h('button.link', { type: 'button', onclick: () => jump(app, back.pop(), 'back') }, '← ', back.at(-1))),
		h('h3', { tabindex: -1 }, item.title),
		h('p.dim', {}, item.id, ' · ', phase(item)),
		h('p.report-brief', { class: ['asking', 'parked'].includes(item.stage) && 'decision-needed' }, brief(item), setback(item)),
		item.check_gap && h('p.warn', {}, gapMessage(item.check_gap), ' ',
			t`Check the actual outcome before relying on this result.`),
		item.changed_again?.length > 0 && h('section.report-later', {},
			h('h4', {}, t`Edited again`),
			h('p.dim', {}, t`Other tickets edited these files after integration. Check the last edit for each file.`),
			item.changed_again.slice(0, fileLimit).map(({ file, ticket, order }) =>
				h('button.link', { type: 'button', key: file, 'data-later': ticket,
					onclick: () => jump(app, ticket, true) }, file, ' → ', ticket, ' · #', digits(order))),
			item.changed_again.length > fileLimit && h('button.link', { type: 'button', onclick: () => {
				state.fileLimit = fileLimit + PAGE; app.schedule();
			} }, t`Show more`)),
		h('div.report-links', {},
			item.dispatch?.reason === 'overlap' && item.dispatch.other &&
				links(t`Overlapping files`, [item.dispatch.other]),
			links(t`Wait for integration`, item.depends_on),
			links(t`Can start on a promise`, item.relies_on),
			links(t`Not integrated at the last start`, item.began_without),
			links(t`Follow-up to`, item.follow_up_of ? [item.follow_up_of] : []),
			links(t`Next tickets`, report.next.get(item.id))),
		h('ol.report-steps', {},
			author && step(t`Last start`, author.seq, actor(author), t`Attempt ${author.attempt} · turn ${author.turn}`),
			(!author || author.by.executor !== assigned.executor || author.by.model !== assigned.model)
				&& step(t`Assigned to`, undefined, reviewerName(assigned)),
			item.claim && step(t`Agent report`, item.claim, t`Agent reported completion`),
			evidence(t`Isolated checks`, item.alone),
			review(item),
			evidence(t`Integration checks`, item.merged)),
		item.decision && h('section.report-decision', {},
			h('h4', {}, t`Planning decision`), designDecision(item.decision)),
		item.files.length > 0 && h('section.report-files', {},
			h('h4', {}, item.order ? t`Integrated files` : t`Proposed files`, ' · ', digits(item.files.length)),
			item.files.slice(0, fileLimit).map(path => h('button.link', { key: path, type: 'button', title: t`Find this path in the team report`,
				onclick: () => {
					const ids = matching(report, path, 'all', true);
					Object.assign(state, { query: path, exactFile: true, filter: 'all',
						limit: Math.max(PAGE, ids.indexOf(item.id) + 1), back: [] });
					list();
				} }, path)),
			item.files.length > fileLimit && h('button', { type: 'button', onclick: () => {
				state.fileLimit = fileLimit + PAGE; app.schedule();
			} }, t`Show more`)),
		(item.restored > 0 || item.ignored > 0) && h('p.dim', {}, t`${item.restored} files restored · ${item.ignored} ignored`),
		item.manual > 0 && h('p.dim', {}, t`${item.manual} manual checks listed. Open the ticket to review them.`),
		(history.failures || history.interrupted || history.reassigned) > 0 && h('p.dim', {},
			t`Failures ${history.failures} · Interruptions ${history.interrupted} · Reassignments ${history.reassigned} · Blocked handoffs ${history.withheld ?? 0}`),
		fresh && h('button.report-ticket', { type: 'button', onclick: () => {
			if (app.explanation !== state || app.guest || app.form) return;
			const index = app.indexOf(item.id);
			const row = app.rows[index];
			if (!row || row.stage === 'dropped' || row.version > report.data.sequence) return;
			close(app, false);
			app.select(index);
		} }, t`Open ticket`, ' →'));
}

function overview(report) {
	const { data: { totals, accepted } } = report;
	const metric = (label, value) => h('div', {}, h('dt', {}, label), h('dd', {}, value));
	return h('dl.report-overview', {},
		metric(accepted ? t`In your project` : t`Integrated`, [
			`${digits(totals.integrated)} / ${digits(totals.tickets)}`,
			totals.missing > 0 && h('small.missing-proof', {}, t`Missing evidence`, ' ', digits(totals.missing)),
		]),
		metric(t`Peer approvals`, digits(totals.approved)),
		metric(t`Owner confirmed`, digits(totals.confirmed)),
		metric(t`Checks executed`, [digits(totals.executed),
			h('small', {}, t`${digits(totals.cached)} cached`)]));
}

export function explanation(app) {
	if (app.guest || !app.explanation) return;
	const state = app.explanation;
	const { report, error, loading } = state;
	const data = report?.data;
	const fresh = data && app.goal.sequence > data.sequence;
	const dismiss = () => close(app);
	return h('dialog.team-report', {
		id: 'team-report', 'aria-labelledby': 'report-title', 'data-sequence': data?.sequence,
		'data-detail': String(state.detail), oncancel: dismiss,
		ref: el => queueMicrotask(() => { if (el.isConnected) el.showModal(); }),
	},
	h('header', {},
		h('div', {}, h('h2', { id: 'report-title' }, state.plan ? t`Planning decisions` : t`Team report`,
			data && h('span', { title: data.title }, data.title)),
			data && h('p.dim', {}, STATES[data.state], ' · ', t`Record ${data.sequence}`,
				' · ', data.accepted ? t`In your project` : t`Not applied to project`)),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: dismiss }, '×')),
	loading && h('p.report-info', { role: 'status' }, t`Reading…`),
	error && h('p.report-info.bad', { role: 'alert' }, error),
	state.mismatch && h('p.report-info.warn', { role: 'alert' },
		state.exactFile ? t`The result changed. Refresh the result before checking this file.`
			: t`This preview and the current result are different.`),
	state.removed && h('p.report-info', { role: 'status' }, t`This ticket is no longer on the list.`),
	data && !state.plan && overview(report),
	data && (state.plan ? planDecisions(app, state) : h('div.report-grid', {}, directory(app, state), detail(app, state))),
	(fresh || error) && h('footer', {},
		fresh && h('span', { role: 'status' }, t`The goal has changed.`),
		h('button', { type: 'button', onclick: () => openExplanation(app, state.selected, call, state.trigger, state) },
			fresh ? t`Show newer activity` : t`Try again`)));
}
