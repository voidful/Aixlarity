// Keep navigation local to the current dialog. In particular Enter must not
// acknowledge a recap, approve a request or run a ticket command.
import { h } from './dom.js';
import { t } from './i18n.js';
import { digits } from './words.js';

export function ticketSearch({ label, placeholder = t`Title or ID`, value, found, total, change, target }) {
	return h('div.ticket-search', {},
		h('label', {}, label, h('span.dim', { role: 'status', 'aria-atomic': 'true' },
			digits(found), ' / ', digits(total)),
			h('input', { type: 'text', role: 'searchbox', placeholder, 'aria-label': label,
				autocomplete: 'off', spellcheck: 'false', autocapitalize: 'none', value,
				oninput: event => change(event.target.value),
				onkeydown: event => {
					if (event.isComposing || event.keyCode === 229) return;
					if (event.key === 'Escape' && event.target.value) {
						event.preventDefault();
						event.stopPropagation();
						change('');
					} else if (event.key === 'Enter') {
						event.preventDefault();
						// An input event can arrive before the new rows were drawn.
						if (found && value === event.target.value) {
							event.target.closest('.ticket-search').parentElement.querySelector(target)?.focus();
						}
					}
				},
			})),
		value && h('button', { type: 'button', 'aria-label': t`Clear search`, onclick: event => {
			event.currentTarget.parentElement.querySelector('input').focus();
			change('');
		} }, '×'),
		!found && h('p.dim', {}, t`None found`));
}
