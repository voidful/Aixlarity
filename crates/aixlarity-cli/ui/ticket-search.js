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
				'data-rendered-query': found ? value : undefined,
				oninput: event => change(event.target.value),
				onkeydown: event => {
					if (event.isComposing || event.keyCode === 229) return;
					if (event.key === 'Escape' && event.target.value) {
						event.preventDefault();
						event.stopPropagation();
						change('');
					} else if (event.key === 'Enter') {
						event.preventDefault();
						// A fast Enter can arrive in the same frame as a paste. Move
						// only after those exact results have been drawn. Never pick
						// the first row of the previous query or take focus back.
						const input = event.target;
						const query = input.value;
						const move = () => input.closest('.ticket-search').parentElement.querySelector(target)?.focus();
						if (found && value === query) move();
						else if (value !== query && input.isConnected) requestAnimationFrame(() => {
							if (input === document.activeElement && input.value === query &&
								input.dataset.renderedQuery === query) move();
						});
					}
				},
			})),
		value && h('button', { type: 'button', 'aria-label': t`Clear search`, onclick: event => {
			event.currentTarget.parentElement.querySelector('input').focus();
			change('');
		} }, '×'),
		!found && h('p.dim', {}, t`None found`));
}
