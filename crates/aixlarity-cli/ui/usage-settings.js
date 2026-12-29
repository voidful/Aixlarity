// Consent and the optional two-choice form are separate actions. The screen
// never sends the selected options while somebody is still deciding.
import { h } from './dom.js';
import { language, t } from './i18n.js';
import { desktopPains, desktopNeeds } from './usage-codes.js';
import { usage } from './usage.js';

const painLabels = {
	setup: t`Setting up the app`, repo: t`Opening a project`, login: t`Connecting an AI tool`,
	plan: t`Setting a goal or reading the plan`, quota: t`Allocating usage limits`,
	waiting: t`Finding what is holding up work`, approval: t`Deciding whether to approve an action`,
	review: t`Checking the result`, mobile: t`Pairing a phone or viewing progress`,
	other: t`Another step`, none: t`Nothing so far`,
};
const needLabels = {
	setup: t`Simpler setup`, providers: t`More AI tools`, examples: t`Step-by-step examples`,
	quota: t`Clearer usage and cost estimates`, progress: t`Progress and blockers at a glance`,
	oversight: t`Earlier warnings when agents go off track`, handoff: t`Clearer assignments and handoffs`,
	review: t`Easier review of changes and tests`, recovery: t`Resuming interrupted work`,
	alerts: t`Alerts when I need to act`, mobile: t`Better controls on a phone`,
	other: t`Something else`, none: t`Nothing right now`,
};

export function usageButton(app) {
	if (!usage.post || app?.guest || app?.locked) return;
	const active = !!usage.session?.permit;
	return h('button.link.usage-choice', {
		type: 'button', 'aria-haspopup': 'dialog', 'data-active': String(active),
		onclick: event => {
			app.usageDialog = { trigger: event.currentTarget };
			app.schedule();
		},
	}, active ? t`Analytics on` : t`Usage analytics`);
}

export function usageSettings(app) {
	const state = app.usageDialog;
	if (!state || !usage.post || app.guest || app.locked) return;
	const session = usage.session;
	const active = !!session?.permit;
	const pending = session && !active;
	const blocked = usage.blocked();
	const clear = () => { state.pain = state.need = ''; };
	const cancel = () => {
		clear();
		if (session?.open && !session.sending) usage.survey('need_cancel');
	};
	const dismiss = () => {
		cancel();
		app.usageDialog = undefined;
		app.schedule();
		app.afterDraw = () => state.trigger?.focus({ preventScroll: true });
	};
	const focus = name => {
		app.afterDraw = () => document.querySelector('.usage-settings ' + name)?.focus();
	};
	const pick = (field, label, codes, labels) => h('label', {}, label,
		h('select', { required: true, disabled: session.sending, value: state[field] || '', onchange: e => {
			state[field] = e.target.value;
			app.schedule();
		} }, h('option', { value: '' }, t`Choose one`),
		codes.map(code => h('option', { value: code }, labels[code]))));
	const privacy = [
		h('p', {}, t`Help us see where people get stuck. With your permission, Cloudflare sends Google Analytics a temporary random code, the interface language, action categories and whether actions succeeded, failed or worked on retry.`),
		h('p.dim', {}, t`No project names, code, prompts or error messages. Website analytics is separate. You can stop future sharing at any time.`),
	];
	return h('dialog.usage-settings', {
		'aria-labelledby': 'usage-title', oncancel: dismiss,
		ref: el => queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }),
	},
	h('header', {},
		h('h2', { id: 'usage-title' }, t`Desktop analytics`),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: dismiss }, '×')),
	h('p.usage-status', { role: 'status', tabindex: '-1', 'data-active': String(active) },
		blocked ? t`Off under your browser privacy settings.`
			: usage.failed ? t`Delivery could not be confirmed. Analytics is off.`
			: pending ? t`Connecting…`
			: active ? t`On until you reload or close this window, for up to 24 hours.`
			: t`Off. Your choice does not affect any feature.`),
	active ? h('details', {}, h('summary', {}, t`What gets shared?`), privacy) : privacy,
	!blocked && !session && h('div.usage-buttons', {},
		h('button', { type: 'button', onclick: dismiss }, t`Keep off`),
		h('button', { type: 'button', onclick: async () => {
			clear();
			await usage.allow(language === 'zh-Hant' ? 'zh_tw' : 'en');
			if (app.usageDialog === state) focus('.usage-status');
		} }, t`Allow for this window`)),
	session && h('div.usage-buttons', {},
		active && !session.open && !session.sent && h('button', { type: 'button', onclick: () => {
			usage.survey('need_open');
			focus('select');
		} }, t`Share a problem or request`),
		h('button', { type: 'button', onclick: () => {
			clear();
			usage.stop();
			focus('.usage-status');
		} }, t`Turn off analytics`)),
	session?.sent && h('p.received', { role: 'status', tabindex: '-1' }, t`Both choices were sent. Thank you.`),
	session?.open && h('form', { onsubmit: async event => {
		event.preventDefault();
		const sent = await usage.survey('need_submit', state.pain, state.need);
		clear();
		if (app.usageDialog === state) focus(sent ? '.received' : '.usage-status');
	} },
	pick('pain', t`Where did you get stuck?`, desktopPains, painLabels),
	pick('need', t`What should we improve first?`, desktopNeeds, needLabels),
	h('p.dim', {}, t`Only Confirm and send shares your two choices. Submitted answers cannot be withdrawn individually.`),
	h('div.usage-buttons', {},
		h('button', { type: 'button', disabled: session.sending, onclick: () => {
			cancel();
			focus('.usage-buttons button');
		} }, t`Cancel`),
		h('button.primary', { type: 'submit', disabled: session.sending || !state.pain || !state.need },
			session.sending ? t`Sending…` : t`Confirm and send`))));
}
