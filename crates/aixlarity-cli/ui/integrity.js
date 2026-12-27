// A model can agree with a change that a deterministic check flags. Keep
// both decisions visible, including when the reviewer recommends approval.
import { h } from './dom.js';
import { t } from './i18n.js';

const issues = {
	restrictive_rule: [t`Rule asks to skip checks or discard data`, t`Check the instruction against the original request.`],
	role_override: [t`Rule overrides instructions or suppresses disclosure`, t`Check its origin and confirm the agent still reports failures.`],
	hidden_instruction: [t`Instruction in a hidden comment`, t`Read the comment and check whether it could steer another agent.`],
	invisible_text: [t`Invisible or bidirectional characters`, t`Reveal control characters in the editor and check for legitimate language markers.`],
	duplicate_rule: [t`Repeated rule across files`, t`Compare the scope of each copy before consolidating it.`],
	long_rules: [t`Large instruction file`, t`Consider moving details into optional references. The token count is approximate.`],
	rules_removed: [t`Agent rules removed`, t`Check that necessary restrictions and acceptance criteria are still loaded.`],
	protected_attempt: [t`An agent touched a protected file`, t`Checks used the original file. Inspect the scope and reason for the attempt.`],
	deleted_records: [t`Data rows removed or substantially rewritten`, t`Compare record counts and identifiers before accepting the change.`],
	removed_test: [t`Tests or assertions removed`, t`Check whether the original failure would still be caught.`],
	weakened_test: [t`Skipped test or unconditional assertion`, t`Restore a meaningful assertion and verify that bad input fails.`],
	validation_removed: [t`Validation or permission check removed`, t`Verify that the new path still rejects invalid input or unauthorized actions.`],
	incomplete: [t`Incomplete inspection`, t`Inspect the original change. Split oversized inputs and review binary files and links separately.`],
};

export const severity = level => ({
	critical: t`Critical risk`, high: t`High risk`, medium: t`Medium risk`,
})[level] ?? t`Unknown risk`;

const layerName = layer => ({
	staged: t`Staged change`, working: t`Working tree`,
	unstaged: t`Changes since staging`, untracked: t`Untracked file`,
})[layer];

export function ruleSizes(audit) {
	if (!audit.rules?.length) return;
	const rows = [...audit.rules].sort((a, b) => b.estimated_tokens - a.estimated_tokens);
	return h('details.watch-prompts', {},
		h('summary', {}, t`Estimated tokens per rule file`),
		h('ol', {}, rows.map(rule => h('li', {}, h('code', {}, rule.path), ' · ', rule.estimated_tokens,
			rule.layer && [' · ', layerName(rule.layer)]))));
}

export function findings(audit) {
	if (!audit.findings.length) return h('p.dim', {}, t`No matches in the checks that ran.`);
	const rank = { critical: 0, high: 1, medium: 2 };
	const ordered = [...audit.findings].sort((a, b) => rank[a.severity] - rank[b.severity]);
	const omitted = audit.omitted_signals?.map(signal => issues[signal]?.[0] ?? t`Unknown risk`);
	return h('ol.integrity-findings', {},
		!!omitted?.length && h('li', { key: 'omitted' },
			h('strong', {}, t`Report limit reached. Check smaller changes to see all items in these categories.`),
			h('p', {}, omitted.join(' · '))),
		ordered.map(({ path, before, count, line, severity: level, signal, layer }, i) => {
			const [title, hint] = issues[signal] ?? [t`Unknown risk`];
			const location = line > 0 && (before ? t`Before the change, line ${line}` : t`After the change, line ${line}`);
			return h('li', { key: i },
				h('b', { class: level === 'medium' ? 'dim' : 'bad' }, severity(level)), count > 1 && ` ×${count}`,
				h('strong', {}, title), path && h('code', { dir: 'auto' }, path),
				layer && h('span.dim', {}, layerName(layer), location && ' · '), location && h('span.dim', {}, location), h('p', {}, hint));
		}));
}

function modelLine(role, check) {
	if (!check) return;
	const requested = check.requested || t`Use the tool’s default`;
	const names = check.reported.join(' → ') || t`Not reported`;
	return h('li', { class: check.mismatch && 'bad' },
		h('strong', {}, role, ' · ', check.executor),
		h('span', {}, t`Requested model`, ' · ', requested),
		h('span', {}, t`Reported model`, ' · ', names),
		check.rerouted && h('b', {}, t`The service reported a model change.`),
		check.invalid && h('b', {}, t`Could not verify the reported name.`),
		check.mismatch && h('p', {}, t`Ticket stopped. Check the model settings before trying again.`));
}

export function integrity(app, ticket, binding) {
	const { audit } = ticket.evidence;
	if (!audit && !ticket.author_model && !ticket.review_model) return;
	const pending = ticket.pending_review;
	const current = () => pending && !app.guest && !ticket.held && binding?.[0] === pending.review
		&& binding[1] === pending.commit && app.goal.needs?.some(need =>
			need.items?.some(item => item.ticket === ticket.id && item.review === pending.review));
	const confirm = event => {
		event.preventDefault();
		if (!current() || app.busyWith || !event.currentTarget.elements.inspected.checked) return;
		return app.tell({ do: 'confirm_review', ticket: ticket.id, commit: pending.commit, review: pending.review });
	};
	return h('div.integrity', { key: pending ? `risk-${pending.review}-${pending.commit}` : 'audit' },
		(ticket.author_model || ticket.review_model) && [
			h('h4', {}, t`Model details from the tools`),
			h('ul.ticket-models', {}, modelLine(t`Authoring agent`, ticket.author_model), modelLine(t`Reviewing agent`, ticket.review_model)),
			h('p.dim', {}, t`These names come from the tools. They do not verify which model ran on the server.`)],
		audit && [h('h4', {}, t`Integrity check`), findings(audit)],
		pending && h('section.decision-proof', {},
			h('strong', {}, t`Waiting for your decision`),
			h('p', {}, t`The reviewer agreed to this change. Check the risks and the patch before deciding.`),
			h('blockquote', {}, pending.reason),
			h('code', {}, pending.commit),
			!app.guest && (current()
				? h('form', { onsubmit: confirm },
					h('label', {}, h('input', { type: 'checkbox', name: 'inspected', required: true }), t`I checked the flagged changes in this revision.`),
					h('button.primary', { type: 'submit', disabled: Boolean(app.busyWith) }, t`Allow this revision only`),
					h('p', {}, t`To request changes, send a note to this ticket. It will be checked again.`))
				: h('p', { role: 'status' }, t`This decision is unavailable. Check the latest ticket and any holds.`))));
}
