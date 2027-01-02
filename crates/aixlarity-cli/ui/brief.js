// One composer for a blank window and an open project. A draft exists
// only in this tab. Neither typing nor pasting can launch an agent.
import { icon } from './appearance.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { asksForPlan } from './planning.js';
import { adjust } from './inspector.js';
import { billing, editingKey } from './offer.js';
import { pictures, preparingPictures, takes } from './pictures.js';
import { agents, count, money } from './words.js';

function route(app, { costs, limits, needsSetup, blocked }, reviewFirst) {
	const { wish } = app;
	if (!app.workspace.trusted) return h('p.warn', {}, t`Say first whether you trust this project.`);
	if (!app.executors || app.checking) return h('p.dim', {}, t`Checking this computer and AI tools…`);
	if (blocked) return h('p.warn', { role: 'alert' }, blocked, ' ',
		h('button.link', { type: 'button', onclick: () => adjust('executor') }, t`Review settings`));
	if (needsSetup) return h('p.warn', {}, t`No ready planner for this source.`);
	if (!costs) return;
	// These shortcuts only move focus. In particular the review step
	// opens the reviewer setting and cannot approve or apply a result.
	const stage = (glyph, label, value, field, title) => h('li.step', {}, icon(glyph),
		h('button.route-choice', { type: 'button', 'data-adjust': field, title,
			'aria-label': `${label} · ${value} · ${title}`, disabled: wish.submitting, onclick: () => adjust(field) },
			h('small', {}, label), h('b', {}, value)));
	const members = [wish.executor, ...wish.team ?? []].map(agents).join(' · ');
	const mutual = wish.reviewer && wish.team?.includes(wish.reviewer) && wish.reviewer !== wish.executor;
	const review = mutual ? t`${agents(wish.executor)} and ${agents(wish.reviewer)} review each other` :
		wish.reviewer ? t`Review by ${agents(wish.reviewer)}` : t`Verify`;
	return h('ol.route-preview', { 'aria-label': t`Expected workflow` },
		stage('document', t`Plan`, agents(wish.executor), 'executor', t`Choose the planner`),
		stage('team', reviewFirst ? t`After you approve` : t`Auto dispatch`,
			wish.goalMode ? t`${members} · Up to ${count(limits.parallel, 'agent')}` : members,
			wish.goalMode ? 'parallel' : 'team', wish.goalMode ? t`Total concurrent agents` : t`Parallel team`),
		stage('shield', review, t`You apply the result`, 'reviewer', t`Peer review`));
}

// The keyboard-only jump advertises numeric entry as well as Enter.
// Edit the original field, so validity, per-agent allowances and the
// submission all use the same value. Leave IME candidates untouched.
function beginLimit(event) {
	if (!/^[0-9]$/.test(event.key) || event.isComposing || event.keyCode === 229 ||
		event.metaKey || event.altKey || event.shiftKey || event.ctrlKey || event.repeat) return;
	const amount = adjust('budget');
	if (amount?.name !== 'budget' || amount !== document.activeElement) return;
	event.preventDefault();
	amount.value = event.key;
	amount.dispatchEvent(new Event('input', { bubbles: true }));
}

export function brief(app, setup, folderActions) {
	const { wish } = app;
	if (app.draftChoice) return h('section.draft-choice', { role: 'group', 'aria-labelledby': 'draft-conflict' },
		h('h2', { id: 'draft-conflict' }, t`This project already has a draft`),
		h('p.excerpt', {}, wish.text.trim().slice(0, 200)),
		h('p.dim', {}, t`Keep it to leave the new draft on the home screen. Replacing it also removes its pictures and settings.`),
		h('div', {}, h('button.primary', { type: 'button', onclick: () => app.draftChoice(false) }, t`Keep project draft`),
			h('button', { type: 'button', onclick: () => app.draftChoice(true) }, t`Replace with new draft`)));
	const mac = /mac|iphone|ipad/i.test(globalThis.navigator?.platform ?? '');
	const command = mac ? '⌘↵' : 'Ctrl ↵';
	const submit = event => {
		// Keep plain Return for multi-line specs and composition candidates.
		if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229 || event.repeat ||
			event.shiftKey || !(event.ctrlKey || event.metaKey)) return;
		event.preventDefault();
		if (setup) event.currentTarget.form.requestSubmit();
		else event.currentTarget.closest('.draft')?.querySelector('button.primary')?.click();
	};
	const draw = text => {
		if (wish.submitting) return;
		wish.text = text;
		app.schedule();
	};
	const insert = text => {
		if (wish.submitting) return;
		draw(wish.text ? wish.text + '\n' + text : text);
		app.afterDraw = () => document.querySelector('.draft textarea')?.focus();
	};
	const long = wish.text.length > 390 || wish.text.split('\n', 6).length >= 6;
	const starter = !setup && h('p.dim.start-hint', {},
		t`Choose a project to check AI tools and quota. Your draft stays in this window.`);
	const prompt = h('textarea', {
		id: 'request', name: 'text', rows: 5, required: true, value: wish.text, oninput: e => draw(e.target.value),
		placeholder: t`Describe your goal, paste a brief or drop a screenshot here.`,
		readonly: wish.submitting, onkeydown: submit, 'aria-label': t`What should be done?`, ...takes(app, 'wish'),
	});
	const requestedPlan = asksForPlan(wish.text);
	const reviewFirst = !!wish.reviewFirst || requestedPlan;
	const paid = wish.funding === 'api' && setup?.costs && !setup.needsSetup && !app.checking;
	const action = setup && h('button.primary', {
		type: 'submit', disabled: setup.disabled, 'aria-describedby': paid ? 'billing-sources' : undefined, 'aria-keyshortcuts': 'Control+Enter Meta+Enter',
	}, wish.submitting ? t`Preparing…` : !setup.costs || reviewFirst ? t`Plan it` : t`Run goal`,
	h('kbd', {}, command), icon('send'));
	return h('div.draft', { 'data-long': String(long) },
		h('label.draft-heading', { for: 'request' }, t`What should be done?`),
		h('div.prompt-surface', {},
			// From the request, Tab reaches the visible plan checkbox.
			// Shift+Tab reaches the source before typing. Once the draft
			// has an estimate, offer a quick way to adjust its limit here.
			setup?.costs && !setup.needsSetup && Boolean(wish.text.trim()) && h('button.skip-setting', {
				type: 'button', 'data-type-limit': true, onkeydown: beginLimit, onclick: () => adjust('budget'),
			}, wish.funding === 'client' ? t`Type a workload limit in estimated US$ or press Enter to adjust limits` :
				t`Type a US$ limit or press Enter to adjust limits`),
			prompt,
			// A keyboard user can jump over all example, navigation and
			// agent controls. Keep these links out of the pointer workflow.
			folderActions?.recent && h('button.skip-setting.recent-project', {
				type: 'button', onclick: () => app.go(folderActions.recent.path), title: folderActions.recent.path,
			}, t`Open recent project ${folderActions.recent.name}`),
			setup?.needsSetup && h('button.skip-setting', {
				type: 'button', onclick: () => document.querySelector('.inspector .refresh')?.click(),
			}, t`Check again`),
			h('div.execute', {},
				setup?.costs && h('label.review-first', { title: t`Review the plan before running` },
					h('input', { name: 'review-first', type: 'checkbox', checked: reviewFirst, disabled: wish.submitting || requestedPlan,
						onchange: event => { wish.reviewFirst = event.target.checked; app.schedule(); } }),
					t`Plan first`),
				setup?.costs && !setup.needsSetup && h('button.skip-setting.choose-team', {
					type: 'button', onclick: () => adjust('pair'),
				}, t`Choose agents and reviewer`),
				pictures(app, 'wish'),
				setup && wish.funding === 'api' && setup.costs && h('button.api-cap', {
					type: 'button', onclick: () => adjust('budget'), title: t`Adjust the budget`,
				}, t`Estimated limit ${'US' + money(setup.limits.total)}`),
				action || folderActions?.button)),
		paid && billing(app, [wish.executor, ...wish.team ?? [], wish.reviewer], true),
		setup && editingKey(app) && h('p.warn', { role: 'status' },
			t`Use or cancel the new key before sending.`, ' ',
			h('button.link', { type: 'button', disabled: !!app.checking, onclick: () => {
				app.keying = undefined;
				app.schedule();
			} }, t`Cancel`)),
		preparingPictures(app) && h('p.dim', { role: 'status' }, t`Wait for your pictures to finish loading.`),
		requestedPlan && h('p.dim', { role: 'status' }, t`Your request specifies a plan first. You decide when work starts.`),
		app.routeWarning && h('p.warn', { role: 'alert' }, app.routeWarning),
		(!setup || setup.costs) && examples(insert),
		setup ? h('div.current-plan', { role: 'status' }, route(app, setup, reviewFirst)) : starter,
		folderActions?.other);
}

/** Wishes that fall into many parts, which is where many agents help. */
const EXAMPLES = [
	[t`Add tests`, t`Write tests for every module that has none, one ticket for each module.`],
	[t`Resolve TODOs`, t`Do what the TODO comments in the code ask for, one ticket for each.`],
	[t`Write docs`, t`Write a page of documentation for every command, with examples that work.`],
];

function examples(insert) {
	// Keep the row in place when typing, and never replace a draft with a template.
	return h('ul.examples', { key: 'examples', 'aria-label': t`Suits many agents` },
		h('li.dim', { key: 'title' }, t`Suits many agents:`),
		EXAMPLES.map(([label, text], i) => h('li', { key: text },
			h('button', { type: 'button', title: text, onclick: () => insert(text) }, icon(['check', 'clock', 'document'][i]), label))));
}
