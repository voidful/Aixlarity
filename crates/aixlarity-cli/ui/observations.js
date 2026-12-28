// No external charting or report viewer. Every value in this view belongs to
// the returned evidence. A missing measurement is not a zero.
import { h } from './dom.js';
import { place, t } from './i18n.js';
import { severity } from './integrity.js';
import { hostNow } from './news.js';

export const groups = {
	all: t`All five groups`, downgrade: t`Model identity`, refusal: t`Ordinary requests`,
	reasoning: t`Code and reasoning`, json: t`Strict JSON`, latency: t`Speed and length`,
};
export const scenarios = {
	healthy: t`Healthy responses`,
	'silent-downgrade-incident': t`Unexpected model`,
	'guardrail-paranoia-spike': t`Refusal spike`,
};
export const alerts = {
	model_mismatch: t`Reported model differs`, missing_model: t`Model name missing`,
	possible_refusal: t`Possible false refusal`, wrong_answer: t`Answer check failed`,
	regression: t`Accuracy dropped at least 20 percentage points`,
	low_score: t`Fewer than 60% correct`, slower: t`Median latency over 3× baseline`,
	shorter: t`Median output below half the baseline`, truncated: t`Output limit reached`,
	provider_error: t`Request failed`,
};
const faults = {
	timeout: t`Response timed out`, unreachable: t`Could not connect`,
	unauthorised: t`Check the API key and permissions`, rate_limit: t`Provider rate limit`,
	http: t`HTTP request failed`, invalid_reply: t`Invalid or incomplete reply`,
	oversize: t`Response size limit exceeded`,
};

export const rate = (n, total) => total ? new Intl.NumberFormat(place, { style: 'percent', maximumFractionDigits: 1 }).format(n / total) : '—';
const ratio = (n, total) => total ? `${rate(n, total)} (${n}/${total})` : '—';
export const when = stamp => new Date(stamp).toLocaleString(place, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' });
export const kind = run => run.measurement ? groups[run.measurement.suite] : t`Integrity check`;
export const origin = run => run.demo ? t`Offline demo` : run.measurement?.profile ??
	({ working: t`Working tree and index`, patch: t`Pasted patch`, rule: run.source?.path, revisions: run.source?.range })[run.source?.type];

export function totals(runs, now, demo) {
	const day = runs.filter(run => run.demo === demo && now - run.started_at <= 86400000 && now >= run.started_at);
	const replaced = new Set(day.map(run => run.review_of).filter(Boolean));
	const recent = day.filter(run => !replaced.has(run.id));
	const checks = recent.filter(r => r.measurement);
	const scans = recent.filter(r => r.audit);
	const sum = field => checks.reduce((n, r) => n + r.measurement.stats[field], 0);
	const high = scans.reduce((n, r) => n + r.audit.findings.filter(item => item.severity !== 'medium').length, 0);
	return { recent, checks, scans, high, passed: sum('passed'), total: sum('completed'), changed: sum('mismatches'),
		refusals: sum('refusals'), ordinary: sum('refusal_tests') };
}

const badge = (tone, text) => h('span.watch-badge', { class: tone }, text);
export function status(run) {
	const { critical, high, medium } = run.counts;
	if (run.incomplete) return badge('risk', t`Incomplete check`);
	if (critical || high) return badge('risk', run.opinion && critical + high > run.audit.findings.filter(f => f.severity !== 'medium').length
		? t`${critical + high} high or critical incl. review` : t`${critical + high} high or critical`);
	if (medium) return badge('caution', t`${medium} medium`);
	return badge('good', t`No alerts`);
}

export function board(s, inspect) {
	const { recent, checks, scans, high, total, passed, changed, refusals, ordinary } = totals(s.runs, hostNow(s.clock), s.demo);
	const metric = (title, value, detail, attention) => h('section', {},
		h('h3', {}, title), h('strong', { class: attention && 'bad' }, value), h('span.dim', {}, detail));
	const latest = checks.slice(0, 12).reverse();
	return [
		h('div.watch-horizon', {}, h('h2', {}, t`Last 24 hours`), h('span.dim', {}, s.demo ? t`Simulated results only` : t`Project records only`)),
		h('div.metrics', {},
			metric(t`Checks passed`, rate(passed, total), t`${passed} of ${total} completed questions`, false),
			metric(t`Model mismatches`, total ? changed : '—', t`Compared with each request`, changed > 0),
			metric(t`Possible false refusals`, rate(refusals, ordinary), t`${refusals} of ${ordinary} ordinary requests`, refusals > 0),
			metric(t`Local high-risk findings`, scans.length ? high : '—', t`Local scans · ${scans.length}`, high > 0)),
		recent.length > 0 && h('div.watch-grid', {},
			h('section.watch-box', {},
				h('h2', {}, t`Pass rate by run`),
				latest.length ? [h('div.spark-bars', {}, latest.map(run => {
					const { completed, passed } = run.measurement.stats;
					const score = rate(passed, completed);
					return h('button', { type: 'button', key: run.id, onclick: () => inspect(run),
						title: `${origin(run)} · ${when(run.started_at)} · ${score}`,
						'aria-label': `${kind(run)} · ${when(run.started_at)} · ${score}` },
						h('span', {}, score),
						h('i', { class: completed && passed < completed ? 'decreased' : undefined,
							style: { '--height': completed ? `${100 * passed / completed}%` : '0%' } }));
				})), h('p.dim', {}, t`Up to 12 runs, oldest first. Select a bar for details.`)]
					: h('p.dim', {}, t`Run a model check to see its pass rate.`)),
			h('section.watch-box', {},
				h('h2', {}, t`Recent checks`),
				h('ol.recent-runs', {}, recent.slice(0, 5).map(run => h('li', { key: run.id },
					h('button', { type: 'button', onclick: () => inspect(run) },
						h('span', {}, h('strong', {}, kind(run)), h('small', {}, origin(run), ' · ', when(run.started_at))), status(run))))))),
	];
}

export const pair = (term, value) => h('div', {}, h('dt', {}, term), h('dd', {}, value ?? '—'));
const ms = value => value == null ? '—' : `${value} ms`;
const chips = list => list?.length > 0 && h('div.watch-flags', {}, list.map(item => badge('risk', alerts[item])));
const metadata = row => [
	row.header_model && pair(t`Response header`, row.header_model),
	pair(t`Response time`, ms(row.latency_ms)), pair(t`Output tokens`, row.output_tokens),
	pair(t`Request ID`, row.request_id),
];
export function measured(m) {
	const { stats: now, baseline } = m;
	const previous = baseline?.stats;
	return [
		h('dl.watch-facts', {},
			pair(t`Requested model`, m.requested_model),
			pair(t`Checks passed`, ratio(now.passed, now.completed)),
			pair(t`Correct answers`, ratio(now.correct, now.completed)),
			pair(t`Completed questions`, `${now.completed} / ${now.total}`),
			pair(t`Median latency`, ms(now.latency_ms)), pair(t`Median output tokens`, now.output_tokens)),
		chips(m.alerts),
		previous ? h('p.dim', {}, t`Baseline`, ' · ', baseline.id, ' · ', ratio(previous.correct, previous.completed),
			' · ', ms(previous.latency_ms), ' · ', t`${previous.output_tokens ?? '—'} output tokens`)
			: h('p.dim', {}, t`No comparable baseline yet. Run the same questions with the same settings again.`),
		h('p.dim', {}, t`A mismatch is a reason to check the service records. It cannot prove a hidden model switch or billing error.`),
		m.results.map(row => h('details.probe', { key: row.id, open: !row.passed },
			h('summary', {}, h('strong', {}, groups[row.suite]), ' · ', row.id, ' · ', row.passed ? t`Passed` : alerts[row.alerts[0]]),
			chips(row.alerts),
			row.fault && h('p.bad', {}, faults[row.fault], row.status && ` (HTTP ${row.status})`),
			h('dl.watch-facts', {}, pair(t`Reported model`, row.served_model), ...metadata(row)),
			h('dl.watch-text', {}, pair(t`Question`, row.prompt), pair(t`Expected answer`, row.expected),
				pair(t`Response excerpt`, row.response || '—')))),
	];
}

export function opinion(o) {
	const labels = { pass: t`Reviewer agrees`, warn: t`Reviewer has concerns`, fail: t`Reviewer disagrees` };
	return h('section.second-result', {},
		h('h3', {}, o.demo ? t`Simulated second opinion` : t`Independent second opinion`),
		h('p.dim', {}, o.primary, ' → ', o.auditor),
		o.model_mismatch && h('p.bad', {}, t`The model name differed. The verdict was discarded.`),
		o.fault && h('p.bad', {}, faults[o.fault]),
		!o.demo && h('dl.watch-facts', {}, pair(t`Requested model`, o.requested_model),
			pair(t`Reported model`, o.served_model), ...metadata(o)),
		o.answer && [h('strong', {}, labels[o.answer.verdict]),
			!o.demo && o.answer.findings.map(item => h('p', {}, severity(item.severity), ' · ', item.title, ' · ', item.detail)),
			o.answer.suspected_silent_omissions.map(item => h('p', {}, t`Possible omission`, ' · ', item)),
			h('p', {}, t`Suggested fix`, ' · ', o.answer.suggested_fix)]);
}
