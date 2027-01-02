// The desktop window and the local browser use the same self-contained artwork.
// Keep it in the DOM so it follows the text color, including in high contrast.
import { h } from './dom.js';
import { t } from './i18n.js';

const setting = 'aixlarity-appearance';
const system = globalThis.matchMedia?.('(prefers-color-scheme: dark)');
const modes = ['system', 'light', 'dark'];
let selected = 'system';

function paint() {
	document.documentElement.dataset.theme = selected === 'system'
		? (system?.matches ? 'dark' : 'light') : selected;
}

export function initAppearance() {
	const choice = localStorage.getItem(setting);
	if (modes.includes(choice)) {
		selected = choice;
	}
	paint();
	system?.addEventListener('change', paint);
}

export function appearance() {
	const labels = [t`System theme`, t`Light`, t`Dark`];
	return h('label.appearance', {}, icon('theme'),
		h('select', { 'aria-label': t`Appearance`, value: selected, onchange: event => {
			selected = event.target.value;
			paint();
			localStorage.setItem(setting, selected);
		} }, modes.map((mode, i) => h('option', { value: mode }, labels[i]))));
}

// Same paths as the wordmark on the product page in docs/build.mjs.
export function wordmark(compact = false) {
	return h('svg.wordmark', { viewBox: compact ? '0 -338 360 350' : '0 -338 1664 426',
		...(compact ? { 'aria-hidden': 'true' } : { role: 'img', 'aria-label': 'Aixlarity' }) },
		h('g', { fill: 'currentColor' },
			h('path', { d: 'M0 0 153-335H206L360 0H310L180-278 48 0Z M69-54 86-89H122V-54ZM291-54 274-89H238V-54Z' }),
			!compact && [
				h('path', { d: 'M400-240H446V0H400ZM534-240H476L618 0H676ZM676-240H618L476 0H534ZM706-335H752V0H706ZM981-240H1027V0H981ZM1068-240H1114V0H1068ZM1242-240H1288V0H1242ZM1312-240H1440V-198H1312Z' }),
				h('path', { d: 'M1504-240H1452L1560 14 1585-46ZM1664-240H1612L1476 86H1528Z' }),
				h('circle', { cx: 423, cy: -305, r: 29 }), h('circle', { cx: 1265, cy: -305, r: 29 }),
				h('g', { fill: 'none', stroke: 'currentColor', 'stroke-width': 45 },
					h('circle', { cx: 904, cy: -120, r: 100 }),
					h('path', { d: 'M1091-112A106 106 0 0 1 1197-218H1212M1359-316V-76A53 53 0 0 0 1412-22.500H1440' }))]),
		h('circle', { cx: 180, cy: -67, r: 65, fill: 'none', stroke: 'var(--ring)', 'stroke-width': 21 }));
}

const lines = {
	send: 'M12 20V4m-7 7 7-7 7 7',
	check: 'M3 12l5 5L21 4M4 20h16',
	attach: 'M21 11.5 12 20a6 6 0 0 1-8-9L13 2.8a4 4 0 1 1 5.5 5.8L10 17a2 2 0 0 1-3-3l8-7.6',
	compose: 'M3 21l4-1L21 6l-4-4L3 16l-1 6 1-1ZM14 5l4 4M12 21h9',
	tune: 'M3 6h9m4 0h5M3 18h4m4 0h10M12 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0ZM7 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0Z',
	computer: 'M3 4h18v13H3zM9 21h6m-3-4v4',
	again: 'M20 6v5h-5M4 18v-5h5m-4-5a8 8 0 0 1 15 3M4 13a8 8 0 0 0 15 3',
	import: 'M12 3v12m-4-4 4 4 4-4M3 15v5h18v-5',
	chevron: 'M9 5l7 7-7 7',
	document: 'M5 2h10l4 4v16H5zM9 11h6m-6 5h6',

	shield: 'M12 2 4 5v6c0 5 3 8 8 11 5-3 8-6 8-11V5L12 2ZM8 11l3 3 5-6',
	search: 'M17 10.5a6.5 6.5 0 1 0-13 0 6.5 6.5 0 1 0 13 0ZM15 15l6 6',
	folder: 'M3 17V5a1 1 0 0 1 1-1h6l2 3h8a1 1 0 0 1 1 1v2M3 19l3-8h16l-3 9H4a1 1 0 0 1-1-1Z',
	branch: 'M6 8v9m0-3c7 0 12 0 12-6M3.5 5.5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M15.5 5.5a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M3.5 19a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0',
	theme: 'M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18Zm0 0v18m4-16v14m3-12v10',
	arrow: 'M4 12h16m-6-6 6 6-6 6',
	team: 'M2 9h6v6H2zM16 3h6v6h-6zM16 15h6v6h-6zM8 12h4m4-6h-2q-2 0-2 2v8q0 2 2 2h2',
	play: 'M6 4v16l14-8Z',
	clock: 'M3 12a9 9 0 1 0 9-9C8 3 5 5 3 8m0-5v5h5m4-1v5l3 2',
	back: 'M19 12H5m6 6-6-6 6-6',
};

export function icon(name) {
	return h('svg.glyph', { 'aria-hidden': 'true', viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor',
		'stroke-width': 1.8, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }, h('path', { d: lines[name] }));
}
