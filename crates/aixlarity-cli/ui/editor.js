// To the result in the user's own editor, which shows code better than a page.

import { isAway } from './api.js';
import { h } from './dom.js';
import { t } from './i18n.js';

const KEPT = 'aixlarity-editor';

/** One button for the editor that was used last. `file` is what is on the screen. */
export function editor(app, file) {
	const names = (app.info?.editors ?? []).map(({ name }) => name);
	// It would open where nobody sits.
	if (names.length === 0 || isAway()) {
		return null;
	}
	const kept = localStorage.getItem(KEPT);
	const name = names.includes(kept) ? kept : names[0];
	const open = async name => {
		localStorage.setItem(KEPT, name);
		if (await app.act('goals/open', { editor: name, file })) {
			app.report(app.goal.accepted
				? t`${name} opens your project.`
				: t`${name} opens a copy with the result. Its changes are what the agents did. What you edit there does not come into your project.`);
		}
	};
	return h('span.editor', { key: 'editor' },
		h('button', { type: 'button', onclick: () => open(name) }, t`Open in ${name}`),
		names.length > 1 && h('select', {
			'aria-label': t`Open in another editor`, value: '',
			onchange: event => {
				const chosen = event.target.value;
				event.target.value = '';
				open(chosen);
			},
		}, h('option', { value: '' }, '…'), names.filter(other => other !== name).map(other => h('option', { key: other, value: other }, other))));
}
