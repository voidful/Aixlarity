// Inspired by DeskFleet's shared backlog. Only journal receipts can change a
// delivery label. A later message and an accepted result are separate facts.
import { call, Locked } from './api.js';
import { h } from './dom.js';
import { edit } from './form.js';
import { fromProgram, t } from './i18n.js';
import { isWanted } from './layout.js';
import { readable } from './pictures.js';
import { agents, digits, standing, STAGES } from './words.js';

const PAGE = 24;

export function deliveriesButton(app) {
	return app.goal.has_messages && h('button.recap-open', {
		id: 'deliveries-open', type: 'button', 'aria-haspopup': 'dialog', onclick: () => openDeliveries(app),
	}, t`Track instructions`);
}

export function openDeliveries(app, request = call, concern) {
	if (app.guest || !app.goal) return;
	app.toast = app.popover = undefined;
	app.deliveries = { filter: concern ? 'needs_changes' : 'all', note: concern, flagged: Boolean(concern),
		limit: PAGE, search: '', request, project: app.project, goal: app.id };
	return load(app, app.deliveries);
}

// No personal checks exist until an instructed ticket integrates. Reuse the
// last count during a burst of agent events, then read again on returning.
// Guest links and the live goal feed never carry the owner's assessment.
export async function refreshIssues(app, force = false, request = call) {
	const { goal, id, project } = app;
	if (app.guest || !goal?.has_messages ||
		(!force && !goal.counts?.integrated && app.view !== 'result' && !['finished', 'accepted'].includes(goal.state))) {
		app.instructionIssues = undefined;
		return;
	}
	const old = app.instructionIssues;
	const same = old?.project === project && old?.id === id;
	const resultReady = ['finished', 'accepted'].includes(goal.state);
	if (!force && same && (old.sequence >= goal.sequence || !resultReady)) return;
	const state = app.instructionIssues = { id, project, sequence: goal.sequence,
		counts: same ? old.counts : undefined, corrections: same ? old.corrections : undefined };
	const current = () => !app.guest && app.id === id && app.project === project && app.instructionIssues === state;
	try {
		const report = await request('goals/instruction_issues', { goal: id }, project);
		if (!current()) return;
		if (!(report.sequence >= state.sequence) || !report.issues) throw new Error();
		state.counts = report.issues;
		state.corrections = report.corrections;
		state.sequence = report.sequence;
	} catch {
		if (!current()) return;
		state.error = true;
	}
	state.checkedAt = Date.now();
	app.schedule();
	return state;
}

// The switcher carries no private note numbers. Resolve the queue after
// entering the goal and recheck the recipient when opening its diff. Never
// substitute the most recent message when the queue has since emptied.
function concerns(state) {
	return Object.keys(state?.counts ?? {}).map(Number)
		.filter(id => Number.isSafeInteger(id) && id > 0 && state.counts[id] > 0)
		.sort((a, b) => Number(Boolean(state.corrections?.[b]?.ready))
			- Number(Boolean(state.corrections?.[a]?.ready)) || a - b);
}

export async function openCorrections(app, request = call) {
	const { project, id, overview } = app;
	const here = () => !app.guest && app.goal && app.id === id && app.project === project &&
		app.overview === overview && !overview?.open && !app.form && !app.deliveries && !app.recap && !app.waits;
	if (!here()) return;
	const latest = await refreshIssues(app, true, request);
	if (!here() || latest !== app.instructionIssues) return;
	if (latest?.error) return app.report(t`Cannot read the saved instruction checks.`);
	const [note] = concerns(latest);
	if (!note || app.goal.accepted) return app.report(t`The list changed. Check this goal’s current instructions.`);
	return openDeliveries(app, request, note);
}

export function instructionIssues(app) {
	const state = app.instructionIssues;
	if (app.guest || !state || state.id !== app.id || state.project !== app.project) return;
	if (state.error) return h('button.link', { type: 'button', onclick: () => refreshIssues(app, true) },
		t`Could not read your checks. Try again.`);
	const [first] = concerns(state);
	if (!first) return;
	const total = Object.values(state.counts).reduce((sum, n) => sum + n, 0);
	return h('button.instruction-issues', { type: 'button', 'aria-haspopup': 'dialog',
		onclick: () => openDeliveries(app, call, first) }, t`Marked for changes · ${digits(total)}`, ' ↗');
}

const active = (app, state) => !app.guest && app.deliveries === state &&
	app.project === state.project && app.id === state.goal;

function close(app) {
	app.deliveries = undefined;
	app.schedule();
	app.afterDraw = () => (document.getElementById('deliveries-open') ?? document.getElementById('recap-open'))?.focus({ preventScroll: true });
}

// A live poll can race a selection, a withdrawal, a project switch or a
// second tab. Never substitute an older reply or silently choose another id.
async function load(app, state, note = state.note) {
	const { id, project } = app;
	const token = state.token = {};
	const current = () => active(app, state) && state.token === token;
	if (!current()) return;
	state.note = note;
	state.loading = true;
	state.error = undefined;
	const sequence = app.goal.sequence;
	app.schedule();
	try {
		const data = await state.request('goals/deliveries', { goal: id, note }, project);
		if (!current()) return;
		if (data.sequence < sequence || data.sequence < (state.data?.sequence ?? 0) ||
			(note && data.selected && note !== data.selected)) throw new Error();
		state.data = data;
		if (app.instructionIssues && data.selected && !data.checks_unavailable) {
			const counts = { ...app.instructionIssues.counts };
			const flagged = assessments(data.recipients).needs_changes;
			if (flagged.length) counts[data.selected] = flagged.length;
			else delete counts[data.selected];
			app.instructionIssues.counts = counts;
			const ready = flagged.filter(item => item.work.follow_up?.state === 'integrated').length;
			app.instructionIssues.corrections = { ...app.instructionIssues.corrections, [data.selected]: { ready } };
		}
		state.note ??= data.selected ?? undefined;
		if (!data.selected) {
			state.confirm = false;
			state.comparison = state.result = undefined;
		}
		// A check made elsewhere changes no agent events. Don't show a
		// previous success notice next to a newer personal decision.
		if (state.result) {
			const current = data.recipients.find(r => r.ticket === state.result.ticket)?.work;
			if (!current || revision(current) !== state.result.revision) state.result = undefined;
		}
		const open = state.comparison;
		if (open) {
			const item = data.recipients.find(r => r.ticket === open.ticket);
			if (item?.work?.commit !== open.commit) state.comparison = undefined;
			else if (open.data && changed(item.work, open.data.work)) open.stale = true;
		}
	} catch (error) {
		if (!current()) return;
		state.error = error instanceof Locked ? t`Reopen the app to reconnect.` : t`Could not refresh delivery status.`;
	}
	if (!current()) return;
	state.loading = false;
	app.schedule();
	if (!state.error && dataBehind(app, state)) refreshDeliveries(app);
}

const dataBehind = (app, state) => state.data && app.goal.sequence > state.data.sequence;

export function refreshDeliveries(app) {
	const state = app.deliveries;
	if (!state || state.loading || state.saving || state.timer || !dataBehind(app, state)) return;
	// Coalesce a burst of ticket events. The last response still has to
	// cover activity that happened while the request was in flight.
	state.timer = setTimeout(() => {
		state.timer = undefined;
		if (app.deliveries === state && !state.loading && !state.saving && dataBehind(app, state)) load(app, state);
	}, 350);
}

// Personal checks do not cause agent events. A returning owner should see
// decisions made through the CLI or on a different device.
export function revisitDeliveries(app) {
	refreshIssues(app, true);
	const state = app.deliveries;
	if (state && !state.loading && !state.saving && active(app, state)) return load(app, state);
}

export function buckets(recipients) {
	const groups = { all: recipients, waiting: [], included: [], received: [], needs: [] };
	for (const item of recipients) {
		if (item.delivery === 'received') groups.received.push(item);
		else if (item.delivery === 'queued') {
			if (!item.closed) groups.waiting.push(item);
		} else groups.included.push(item);
		if (!item.closed && (item.needs_user || item.held || item.blocked)) groups.needs.push(item);
	}
	return groups;
}

export function assessments(recipients) {
	const groups = { unchecked: [], matches: [], needs_changes: [], resolved: [] };
	for (const item of recipients) {
		if (!item.work) continue;
		const verdict = item.work.assessment?.verdict;
		if (verdict === 'matches') groups.matches.push(item);
		else if (verdict === 'needs_changes') groups.needs_changes.push(item);
		else if (verdict === 'resolved') groups.resolved.push(item);
		else groups.unchecked.push(item);
	}
	return groups;
}

const revision = work => work.assessment?.revision ?? 0;
const changed = (latest, displayed) => revision(latest) !== revision(displayed) ||
	latest.follow_up?.id !== displayed.follow_up?.id || latest.follow_up?.commit !== displayed.follow_up?.commit;
const verdictLabel = verdict => verdict === 'matches' ? t`Matches instruction` :
	verdict === 'needs_changes' ? t`Needs changes` : verdict === 'resolved' ? t`Correction verified` : t`Not checked yet`;

function label(item) {
	if (item.delivery === 'received') return t`Delivered`;
	if (item.delivery === 'at_start') return t`Included at start`;
	if (item.delivery === 'sent') return t`Included in this turn`;
	if (item.closed) return t`Closed before delivery`;
	return t`Awaiting delivery`;
}

function correction(app, state, item) {
	const { ticket, work } = item;
	const { id, state: stage } = work?.follow_up ?? {};
	if (app.guest || !id || state.data.checks_unavailable) return;
	const index = app.indexOf(id);
	const row = app.rows[index];
	const exists = Boolean(row && isWanted(row));
	const draft = stage === 'available';
	if (draft && (app.goal.accepted || work.assessment?.verdict !== 'needs_changes')) return;
	if (draft === exists) return h('button', { type: 'button', disabled: state.loading || state.saving,
		onclick: () => load(app, state) }, t`Refresh status`);
	const disabled = state.loading || state.saving || state.confirm || state.error || app.form || app.quotaEdit;
	const open = () => {
		if (!active(app, state) || state.saving || state.loading || state.error || state.confirm
			|| app.form || app.quotaEdit || state.data.selected !== state.note) return;
		const current = state.data.recipients.find(r => r.ticket === ticket)?.work;
		if (!current || current.commit !== work.commit || changed(current, work) || current.follow_up.state !== stage) return;
		const position = app.indexOf(id);
		if (!draft && app.rows[position] && isWanted(app.rows[position])) {
			close(app);
			app.select(position);
			return;
		}
		if (!draft || app.goal.accepted || (app.rows[position] && isWanted(app.rows[position]))) return;
		close(app);
		// Only the person can turn the finding into a new assignment. Keep
		// the instruction as a reference, never copy a command from the diff.
		const everyone = state.data.messages.find(m => m.id === state.note)?.everyone;
		edit(app, undefined, { id, text: readable(state.data.text), everyone,
			from: { ticket, note: state.note, commit: work.commit, previous: revision(work) } });
	};
	return h('button', { type: 'button', 'data-follow-up': ticket, disabled: Boolean(disabled), onclick: open },
		exists ? t`View follow-up · ${STAGES[standing(row)]}` : t`Draft a follow-up`);
}

function recipient(app, state, item) {
	const index = app.indexOf(item.ticket);
	const row = app.rows[index];
	const disabled = !row || !isWanted(row);
	const inspect = () => {
		close(app);
		app.select(index);
		if (app.selected === index) app.afterDraw = () => document.querySelector('.drawer header button')?.focus();
	};
	const stage = item.blocked ? t`Handoff blocked` : item.held && !item.closed ? t`Work on hold` :
		item.needs_user ? t`Needs you` : row ? STAGES[standing(row)] : '';
	const work = item.work;
	const verdict = work?.assessment?.verdict;
	const ready = verdict === 'needs_changes' && work.follow_up?.state === 'integrated';
	return h('li', { key: item.ticket }, h('button', {
		type: 'button', 'data-delivery-ticket': item.ticket, disabled, onclick: inspect,
	}, h('strong', {}, row?.title || item.ticket),
	h('span.dim', {}, [item.ticket, row && agents(row.executor || app.goal.executor), row?.model].filter(Boolean).join(' · ')),
	h('span', { class: item.blocked || item.needs_user ? 'delivery-attention' : 'recap-current' }, [label(item), stage].filter(Boolean).join(' · ')),
	!disabled && h('span.arrow', { 'aria-hidden': 'true' }, '↗')),
	work && h('div.inspect-row', {},
		h('span', { class: verdict === 'needs_changes' ? 'delivery-attention' : 'dim' },
			!state.data.checks_unavailable && (ready ? t`Ready to verify` : verdictLabel(verdict))),
		h('button', { type: 'button', 'data-inspect-ticket': item.ticket, disabled: state.saving || state.confirm || Boolean(state.error),
			'aria-label': t`Compare ${row?.title || item.ticket} with this instruction`, onclick: () => examine(app, state, item),
		}, t`Compare changes`), correction(app, state, item)));
}

function back(app, state) {
	const ticket = state.comparison.ticket;
	state.comparison = undefined;
	app.schedule();
	app.afterDraw = () => {
		const root = document.getElementById('deliveries');
		const target = [...(root?.querySelectorAll('[data-inspect-ticket]') ?? [])].find(el => el.dataset.inspectTicket === ticket);
		(target ?? root?.querySelector('[aria-pressed=true]'))?.focus();
	};
}

async function examine(app, state, item) {
	if (!active(app, state) || state.saving || state.confirm || state.error || state.data?.selected !== state.note) return;
	const { goal, project, note } = state;
	const { ticket, work: { commit } } = item;
	const open = state.comparison = { ticket, commit, from: state.data.sequence };
	const current = () => active(app, state) && state.comparison === open && state.note === note;
	state.result = undefined;
	app.schedule();
	app.afterDraw = () => document.getElementById('inspection-back')?.focus();
	try {
		const answer = await state.request('goals/deliveries', { goal, note, patch: ticket, commit }, project);
		if (!current()) return;
		if (answer.stale || answer.selected !== note || answer.ticket !== ticket ||
			answer.work?.commit !== commit || typeof answer.diff !== 'string' ||
			(answer.work.follow_up?.commit && typeof answer.follow_up_diff !== 'string') ||
			!(answer.sequence >= open.from)) throw new Error();
		open.data = answer;
		const latest = state.data.recipients.find(r => r.ticket === ticket)?.work;
		if (latest && (revision(latest) > revision(answer.work) ||
			(state.data.sequence >= answer.sequence && revision(latest) === revision(answer.work) &&
				changed(latest, answer.work)))) open.stale = true;
	} catch {
		if (!current()) return;
		open.error = t`Could not verify this change. Refresh delivery status before comparing it again.`;
	}
	app.schedule();
}

async function record(app, state, open, verdict) {
	const current = () => active(app, state) && state.comparison === open && state.note === open.data?.selected;
	if (!current() || !open.data || state.saving || open.stale || open.error || state.error ||
		open.data.checks_unavailable || state.data.checks_unavailable) return;
	const { ticket, commit } = open;
	const previous = revision(open.data.work);
	const check = { note: state.note, ticket, commit, previous, verdict };
	const another = verdict === 'needs_changes' && open.data.work.assessment?.verdict === 'needs_changes';
	if (verdict === 'resolved' || another) {
		const fix = open.data.work.follow_up;
		if (open.data.work.assessment?.verdict !== 'needs_changes' || fix?.state !== 'integrated' ||
			!fix.commit || !fix.id || typeof open.data.follow_up_diff !== 'string' || open.data.truncated) return;
		check.follow_up = { id: fix.id, commit: fix.commit };
	}
	// Supersede any in-flight list refresh. It may have read the old
	// decision, or it may remove the open comparison during this save.
	state.token = {};
	state.loading = false;
	state.saving = true;
	app.schedule();
	try {
		const saved = await state.request('goals/check_instruction', { goal: state.goal, check }, state.project);
		if (!current()) return;
		if (saved.revision !== previous + 1 || saved.verdict !== verdict) throw new Error();
		state.saving = false;
		state.result = { ticket, revision: saved.revision, message: another ?
			t`${ticket} still needs changes. You can draft another follow-up.` : t`Saved for ${ticket} · ${verdictLabel(verdict)}` };
		refreshIssues(app, true);
		back(app, state);
		await load(app, state);
	} catch (error) {
		if (!current()) return;
		state.saving = false;
		// An interrupted connection might have lost only the reply. Never
		// submit the assessment again or assume that an old answer won.
		open.error = error instanceof Locked ? t`Reopen the app to reconnect.` :
			error.message ? fromProgram(error.message) : t`Check the saved result before trying again.`;
		app.schedule();
	}
}

function comparison(app, state) {
	const open = state.comparison;
	const { ticket, data } = open;
	const row = app.rows[app.indexOf(ticket)];
	const work = data?.work;
	const verdict = work?.assessment?.verdict;
	const fix = work?.follow_up;
	const paired = fix?.state === 'integrated' && Boolean(fix.commit);
	const another = paired && verdict === 'needs_changes' && !app.goal.accepted;
	const unavailable = state.data.checks_unavailable || data?.checks_unavailable;
	const reload = () => { back(app, state); return load(app, state); };
	const failed = state.error || open.error || (open.stale && t`The saved result changed. Refresh before checking it again.`);
	const action = (name, label) => h('button', {
		type: 'button', 'data-verdict': name, disabled: state.saving ||
			(verdict === name && !another) || (data.truncated && (name === 'resolved' || (another && name === 'needs_changes'))),
		onclick: () => record(app, state, open, name),
	}, label);
	const change = (title, id, evidence, patch) => h('section', { key: id },
		title && h('h4', {}, title),
		h('p.dim', {}, id, ' · ', t`Integrated commit`, ' ', h('code', {}, evidence.commit)),
		h('p.dim', {}, evidence.checks ? t`Ticket checks passed · ${evidence.passed}/${evidence.checks}` : t`No ticket checks were recorded.`,
			evidence.reused > 0 && [' · ', t`Reused results · ${evidence.reused}`]),
		patch || h('p.dim', {}, t`No text changes in this commit.`));
	return [
		h('div.recap-body.instruction-comparison', { key: 'compare' },
			h('button', { type: 'button', id: 'inspection-back', disabled: state.saving, onclick: () => back(app, state) }, t`Back to tickets`),
			h('h3', {}, row?.title || ticket),
			h('p.delivery-note', { dir: 'auto' }, readable(state.data.text)),
			!data && !failed && h('p.dim', { role: 'status' }, t`Reading…`),
			work && [
				data.truncated && h('p.bad', {}, t`Some lines are hidden. Read the full change with this command.`,
					h('code', {}, 'aixlarity goal deliveries --goal ', state.goal, ' --note ', state.note, ' --patch ', ticket)),
				h('div.changes', {},
					change(paired && [t`Original change`, ' · ', verdictLabel(fix.original.verdict)], ticket, work,
						data.diff && (open.patch ??= highlighted(data.diff))),
					paired && change(t`Follow-up changes`, fix.id, fix, data.follow_up_diff &&
						(open.followUpPatch ??= highlighted(data.follow_up_diff, t`Follow-up changes`)))),
				h('p.dim', {}, t`Your check stays on this computer. It does not start agents, grant permission or apply work.`),
				unavailable ? h('p.bad', { role: 'alert' }, t`Cannot read the saved instruction checks.`) :
					h('p', {}, t`Your assessment`, ' · ', h('b', {}, verdictLabel(verdict))),
				!failed && !unavailable && correction(app, state, { ticket, work }),
			]),
		h('footer', { key: 'assessment' },
			failed && h('p.bad', { role: 'alert' }, failed),
			h('div', {}, failed || unavailable ? h('button', { type: 'button', disabled: state.saving, onclick: reload }, t`Refresh status`) :
				work && [
					(verdict === 'matches' || verdict === 'needs_changes' || verdict === 'resolved') && action('clear', t`Clear result`),
					action('needs_changes', another ? t`Needs another correction` : t`Needs changes`),
					paired ? action('resolved', t`Confirm correction`) : action('matches', t`Matches instruction`),
				])),
	];
}

function highlighted(diff, label = t`Integrated change`) {
	// Preserve the exact text for copying. Highlight only lines in hunks,
	// including added lines beginning with ++. Bound the number of DOM nodes.
	let hunk = false;
	const lines = diff.match(/[^\n]*\n|[^\n]+$/g) ?? [];
	return h('pre.instruction-diff', { tabindex: 0, dir: 'ltr', 'aria-label': label },
		lines.length > 2000 ? diff : lines.map(line => {
			if (line.startsWith('diff --git ')) hunk = false;
			if (line.startsWith('@@ ')) hunk = true;
			const mark = hunk && { '+': 'add', '-': 'del' }[line[0]];
			return mark ? h(`span.${mark}`, {}, line) : line;
		}));
}

function receipt(app, state) {
	const { recipients, text } = state.data;
	const groups = { ...buckets(recipients), ...assessments(recipients) };
	// Verification is a personal decision. Bring integrated fixes into
	// view before open work, even when the list is longer than one page.
	const ready = item => item.work.follow_up?.state === 'integrated';
	groups.needs_changes.sort((a, b) => Number(ready(b)) - Number(ready(a)));
	const filters = { all: t`All tickets`, waiting: t`Awaiting delivery`, included: t`In the prompt`, received: t`Delivered`, needs: t`Needs you` };
	const checked = { unchecked: t`Not checked yet`, matches: t`Matches instruction`, needs_changes: t`Needs changes` };
	if (groups.resolved.length || state.filter === 'resolved') checked.resolved = t`Correction verified`;
	const canCheck = !state.data.checks_unavailable && recipients.some(r => r.work);
	if (!canCheck && Object.hasOwn(checked, state.filter)) state.filter = 'all';
	// A narrow screen should reach the fix before the explanatory material
	// about delivery. Keep the full receipt one explicit action away.
	const focused = state.flagged && canCheck;
	const relevant = Object.fromEntries(Object.entries(checked)
		.filter(([key]) => key === 'needs_changes' || key === 'resolved'));
	const search = state.search.trim().toLowerCase();
	const visible = groups[state.filter].filter(item => {
		if (!search) return true;
		const row = app.rows[app.indexOf(item.ticket)];
		return [item.ticket, row?.title, agents(row?.executor || app.goal.executor), row?.model].join(' ').toLowerCase().includes(search);
	});
	const select = filter => {
		state.filter = filter;
		state.limit = PAGE;
		app.schedule();
	};
	const buttons = choices => Object.entries(choices).map(([key, title]) => h('button', { type: 'button', key, 'data-delivery-filter': key,
		'aria-pressed': String(state.filter === key), onclick: () => select(key),
	}, h('b', {}, digits(groups[key].length)), title));
	return [
		h('p.delivery-note', { dir: 'auto' }, readable(text)),
		focused && h('div.correction-filters', {},
			h('div.recap-filters', { role: 'group', 'aria-label': t`Your checks on integrated work` }, buttons(relevant)),
			h('button.link', { type: 'button', 'data-show-delivery': '', onclick: () => {
				state.flagged = false;
				select('all');
				app.afterDraw = () => document.querySelector('#deliveries [data-delivery-filter=all]')?.focus();
			} }, t`Show delivery status`)),
		!focused && h('div.recap-filters.delivery-filters', { role: 'group', 'aria-label': t`Delivery status` }, buttons(filters)),
		!focused && h('p.dim', {}, t`In the prompt means the instruction was included at launch. Delivered means the agent showed activity after receiving it. Check the work to see whether it followed it.`),
		!focused && canCheck && h('section.instruction-totals', {}, h('h3', {}, t`Your checks on integrated work`),
			h('div.recap-filters', { role: 'group', 'aria-label': t`Your checks on integrated work` }, buttons(checked))),
		state.data.checks_unavailable && h('p.bad', { role: 'alert' }, t`Cannot read the saved instruction checks.`),
		state.result && h('p.recap-current', { role: 'status' }, state.result.message),
		(!focused || recipients.length > 4 || state.search) && h('input', { type: 'search', value: state.search, placeholder: t`Find a ticket, agent or model`, 'aria-label': t`Find a ticket, agent or model`,
			oninput: e => { state.search = e.target.value; select(state.filter); } }),
		visible.length ? h('ul', {}, visible.slice(0, state.limit).map(item => recipient(app, state, item))) :
			h('p.dim', { role: 'status' }, focused && !search && state.filter === 'needs_changes'
				? t`No outstanding corrections for this instruction.` : t`No matching tickets.`),
		visible.length > state.limit && h('button', { type: 'button', onclick: () => { state.limit += PAGE; app.schedule(); } }, t`Show more`),
	];
}

async function withdraw(app, state, id) {
	if (!active(app, state) || state.comparison || state.saving || id !== state.data?.selected || id !== state.note) return;
	state.saving = true;
	app.schedule();
	const result = await app.tell({ do: 'unsay', note: id });
	if (state !== app.deliveries) return;
	state.saving = state.confirm = false;
	if (result) {
		state.withdrawn = id;
		await load(app, state, id);
	} else {
		state.error = t`Check delivery status before trying to take this instruction back again.`;
		app.schedule();
	}
}

export function deliveries(app) {
	const state = app.deliveries;
	const { loading, error, data, saving, confirm } = state;
	const current = data?.selected && data.selected === state.note;
	const message = current && data.messages.find(note => note.id === state.note);
	const hasOther = data?.messages.length > 0;
	const remaining = concerns(app.instructionIssues).filter(id => data?.messages.some(m => m.id === id));
	const next = remaining.length ? remaining[(remaining.indexOf(state.note) + 1) % remaining.length] : undefined;
	const choose = (id, flagged = false) => {
		Object.assign(state, { search: '', limit: PAGE, filter: flagged ? 'needs_changes' : 'all', flagged,
			confirm: false, withdrawn: undefined, result: undefined });
		return load(app, state, id);
	};
	const closeIt = () => close(app);
	return h('dialog.recap.delivery', {
		id: 'deliveries', 'aria-labelledby': 'delivery-title', 'aria-busy': String(loading || Boolean(saving)),
		ref: el => queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }),
		oncancel: closeIt,
	}, h('header', {},
		h('h2', { id: 'delivery-title' }, state.comparison ? t`Compare changes` : t`Track instructions`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: closeIt }, '×')),
	current && state.comparison ? comparison(app, state) : [
	h('div.recap-body', {},
		state.flagged && next && next !== state.note && h('button.link', {
			type: 'button', 'data-next-concern': '', disabled: Boolean(loading || saving || confirm),
			onclick: () => choose(next, true),
		}, t`Next instruction needing changes · #${String(next)}`, ' →'),
		hasOther && h('label.direction-choice', {}, h('span.dim', {}, t`Instruction`),
			h('select', { disabled: saving, value: String(state.note ?? ''), onchange: e => choose(Number(e.target.value)) },
				!current && !data.messages.some(m => m.id === state.note) && h('option', { value: String(state.note ?? ''), disabled: true }, t`Choose an instruction`),
				data.messages.map(m => h('option', { key: m.id, value: String(m.id) }, '#', String(m.id), ' · ',
					app.instructionIssues?.counts?.[m.id] && [t`Needs changes`, ' · '],
					m.everyone ? t`Everyone` : t`Selected tickets`, ' · ', readable(m.preview))))),
		!current && !error && h('p.dim', { role: 'status' }, loading ? t`Reading…` : state.withdrawn ? t`Instruction taken back. Actions already performed remain in place.` :
			state.note ? t`This instruction is no longer active.` : t`There are no active instructions.`),
		current && [
			message.everyone && h('p.dim', {}, t`This applies to everyone, including agents that start later.`),
			receipt(app, state),
		]),
	h('footer', {},
		error && h('p.bad', { role: 'alert' }, error),
		current && confirm && h('p', { role: 'status' }, t`Take this instruction back for all its recipients? Actions already performed will remain in place.`),
		h('div', {},
			current && !confirm && h('button', { type: 'button', disabled: saving || Boolean(error) || Boolean(app.goal.accepted), onclick: () => { state.confirm = true; app.schedule(); } }, t`Take back`),
			confirm && current && [
				h('button', { type: 'button', disabled: saving, onclick: () => { state.confirm = false; app.schedule(); } }, t`Cancel`),
				h('button.primary', { type: 'button', disabled: saving || Boolean(error) || Boolean(app.goal.accepted),
					onclick: () => withdraw(app, state, data.selected) }, t`Confirm withdrawal`),
			],
			(!confirm || error) && h('button', { type: 'button', disabled: loading || saving, onclick: () => load(app, state) }, t`Refresh status`)))]);
}
