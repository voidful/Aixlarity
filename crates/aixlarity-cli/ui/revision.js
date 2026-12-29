// The latest ticket and the draft are both untrusted text. Keep related choices
// together: combining two edits to a checker or an executor can change its scope.
import { h } from './dom.js';
import { t } from './i18n.js';

export function fields(base, after = []) {
	const { write = [], network = [], budget_usd, timeout_seconds } = base?.mandate ?? {};
	return {
		title: base?.title ?? '',
		instructions: base?.instructions ?? '',
		depends_on: base?.depends_on ?? (base ? [] : after),
		relies_on: base?.relies_on ?? [],
		promise: base?.promise ?? '',
		write: write.join('\n'),
		network: network.join('\n'),
		checks: base?.checks ?? [{ name: '', run: '' }],
		look_at: (base?.look_at ?? []).join('\n'),
		executor: base?.executor ?? '',
		model: base?.model ?? '',
		usd: budget_usd ?? '',
		minutes: timeout_seconds ? timeout_seconds / 60 : '',
	};
}

function groups() {
	return [
		[t`Title`, 'title'], [t`What its agent is told`, 'instructions'],
		[t`Starts after`, 'depends_on', 'relies_on'], [t`What others can count on before it is done`, 'promise'],
		[t`May change: files or folders, one per line`, 'write'], [t`May reach on the network: one host per line`, 'network'],
		[t`Done when these commands pass`, 'checks'], [t`What no command can judge, one per line`, 'look_at'],
		[t`Agent and model`, 'executor', 'model'], [t`At most US$`, 'usd'], [t`At most minutes`, 'minutes'],
	];
}

export function compare(draft, { specs, versions }) {
	const base = specs?.[0];
	if (base?.id !== draft.base.id || versions?.[0]?.ticket !== base.id) return;
	const before = fields(draft.base), latest = fields(base);
	const rows = [];
	for (const [label, ...keys] of groups()) {
		const value = data => JSON.stringify(keys.map(k => ['usd', 'minutes'].includes(k) ? String(data[k]) : data[k]));
		const saved = value(latest);
		if (saved === value(before) || saved === value(draft)) continue;
		const choice = value(before) === value(draft) ? 'latest' : undefined;
		rows.push({ key: keys[0], keys, label, choice });
	}
	return { base, versions, latest, rows };
}

// Updating the draft is local. Only a second, explicit save can submit it,
// and the server checks the selected version again when reading the inbox.
export function applyChoices(draft, diff) {
	if (diff.rows.some(row => !row.choice)) return false;
	for (const row of diff.rows) {
		if (row.choice === 'latest') for (const key of row.keys) draft[key] = diff.latest[key];
	}
	Object.assign(draft, { base: diff.base, versions: diff.versions, diff: undefined, stale: false, problem: undefined });
	return true;
}

function description(data, key) {
	if (key === 'depends_on') return [
		data.depends_on.length && t`Wait for ${data.depends_on.join(', ')}`,
		data.relies_on.length && t`Use the promise from ${data.relies_on.join(', ')}`,
	].filter(Boolean).join('\n');
	if (key === 'executor') return [data.executor || t`as the goal`, data.model || t`its default`].join(' / ');
	// Include the port grant and any non-default check options in the comparison.
	if (key === 'checks') return data.checks.map(check => JSON.stringify(check, null, 2)).join('\n');
	return String(data[key]);
}

export function comparison(app) {
	const draft = app.form;
	const { rows, latest, versions } = draft.diff;
	const side = (row, name, data, label) => h('label', { key: name },
		h('input', {
			type: 'radio', name: 'revision-' + row.key, value: name, checked: row.choice === name,
			onchange: () => { row.choice = name; app.schedule(); },
		}), h('strong', {}, label),
		h('pre', { dir: 'auto' }, description(data, row.key) || t`Empty field`));
	return h('div.revision', { key: 'revision' },
		h('h3', { tabindex: -1 }, t`Compare with the latest ticket`),
		h('p.dim', {}, t`Record ${draft.versions[0].seq} → ${versions[0].seq} · Updating your draft will not save or restart this ticket.`),
		rows.length ? rows.map(row => h('fieldset', { key: row.key },
			h('legend', {}, row.label),
			h('div', {}, side(row, 'draft', draft, t`My draft`), side(row, 'latest', latest, t`Latest version`))))
			: h('p', {}, t`The ticket advanced without conflicting edits. Check its status before you save.`));
}
