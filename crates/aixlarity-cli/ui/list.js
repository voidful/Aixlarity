// The same tickets in words, sorted by who has to do something next, the user first.
//
// It is no lesser view than the timeline: nobody has compared the two yet with many
// agents at work, so both say the same and act the same. However long it is, only
// the lines on the screen are drawn.

import { choose, toggle } from './choice.js';
import { dispatchText } from './dispatch.js';
import { h } from './dom.js';
import { t } from './i18n.js';
import { linesAt } from './layout.js';
import { agents, area, count, digits, doing, duration, missing, money, stageLabel, standing, workload } from './words.js';

/** Height of a line, of the title above some of them, and of the names of the columns. */
const LINE = 32;
const TITLE = 40;
const HEADS = 31;
/** For so long after the last movement in the list everything stays where it is. */
const STILL_MS = 4000;

const GROUPS = {
	asking: t`Need your answer`,
	parked: t`Need a look`,
	suggested: t`Suggested`,
	working: t`Agents work on these`,
	proving: t`Being checked and integrated`,
	next: t`Start next`,
	queued: t`Waiting for dispatch`,
	later: t`Wait for other tickets`,
	held: t`On hold`,
	integrated: t`Integrated`,
};

/** Whose turn it is. */
function groupOf(row) {
	const stands = standing(row);
	if (stands === 'waiting' && row.dispatch) {
		return row.dispatch.reason === 'ready' ? 'next' : row.dispatch.reason === 'prerequisite' ? 'later' : 'queued';
	}
	return stands === 'waiting' ? (row.ready ? 'next' : 'later')
		: stands === 'claimed' || stands === 'verified' ? 'proving' : stands;
}

/** How long agents have had it, from the beginning to the end. */
function spent(app, row) {
	return row.began === undefined ? 0 : (row.stage === 'integrated' ? row.since : app.now()) - row.began;
}

/** What comes first in a group: a number for each ticket, small ones on top. */
function rank(app, group, index) {
	const row = app.rows[index];
	switch (app.sort ?? group) {
		case 'time': return -spent(app, row);
		case 'cost': return -row.spent_usd;
		case 'tries': return -row.failures;
		case 'asking':
		case 'parked': return app.asks.get(row.id)?.number ?? 0;
		case 'next':
		case 'queued':
		case 'later': return (row.first ? 0 : 1e15) + (app.clips[index]?.from ?? 0);
		case 'integrated': return -row.since;
		// Whoever began first stays on top, and new ones come below.
		case 'working':
		case 'proving':
		case 'held': return row.since;
		default: return 0;
	}
}

/**
 * The groups with their tickets. Agents finish something every few seconds, and what
 * the user is about to click must not slide away. So while the mouse moves in the
 * list, everything keeps its line and only says what became of it.
 */
export function arranged(app) {
	const wish = [app.filter, app.only, app.sort];
	const last = app.arranged;
	// Keep the order stable, never the membership. An undo can bring back
	// tickets at the same indexes before the pointer has left the list.
	// A user placing work on hold must see it leave "Start next" at
	// once, even in a draft that may not redraw for another 20 seconds.
	if (last && performance.now() < app.inUse && last.wish.every((part, i) => part === wish[i])
		&& app.rows.length === last.rows.length
		&& app.rows.every((row, i) => row === last.rows[i]
			|| (row.held === last.rows[i].held && row.dispatch?.reason === last.rows[i].dispatch?.reason
				&& app.matches(row) === last.visible[i]))) {
		return last.groups;
	}
	const found = new Map(Object.keys(GROUPS).map(name => [name, []]));
	const visible = app.rows.map(row => app.matches(row));
	app.rows.forEach((row, index) => visible[index] && found.get(groupOf(row)).push(index));
	const groups = [...found].filter(([, indexes]) => indexes.length > 0).map(([name, indexes]) => ({
		name,
		indexes: indexes.map(index => [rank(app, name, index), index])
			.sort(([a, i], [b, j]) => a - b || i - j).map(([, index]) => index),
	}));
	app.arranged = { wish, groups, visible, rows: app.rows.slice() };
	return groups;
}

export function list(app) {
	const { layers } = app;
	const measure = box => {
		layers.list = box;
		new ResizeObserver(app.schedule).observe(box);
	};
	const box = layers.list?.isConnected ? layers.list : { scrollTop: 0, clientHeight: innerHeight };
	const [top, height] = [box.scrollTop, box.clientHeight];
	app.window = { top };
	const groups = arranged(app);
	const use = () => {
		app.inUse = performance.now() + STILL_MS;
	};
	let y = HEADS;
	return h('div.list', {
		key: 'list', role: 'table', 'aria-label': t`Tickets`, class: app.goal.budget_usd === null && 'free',
		'aria-rowcount': groups.reduce((sum, { indexes }) => sum + indexes.length, 1),
		ref: measure, onpointermove: use, onwheel: use, onkeydown: use, onclick: event => click(app, event),
		// Shift means more tickets here, not more text.
		onmousedown: event => event.shiftKey && event.preventDefault(),
		onscroll: () => Math.abs(layers.list.scrollTop - app.window.top) > 150 && app.schedule(),
	},
		heads(app),
		groups.length === 0 && h('p.dim', { key: 'none' }, t`No ticket matches.`),
		groups.map(({ name, indexes }) => {
			const isOpen = !app.folds.has(name);
			const tall = isOpen ? indexes.length * LINE : 0;
			const from = top - y - TITLE;
			const [first, last] = isOpen ? linesAt(indexes.length, LINE, from, from + height) : [0, 0];
			y += TITLE + tall;
			return h('section', { key: name, role: 'rowgroup', class: name, style: { height: `${TITLE + tall}px` } },
				title(app, name, indexes, isOpen),
				h('div', { style: { 'padding-top': `${first * LINE}px` } },
					indexes.slice(first, last).map(index => line(app, index))));
		}));
}

function heads(app) {
	const sortable = (name, text) => h('span.figure', {
		role: 'columnheader', class: name, 'aria-sort': app.sort === name ? 'descending' : 'none',
	}, h('button.link', {
		type: 'button', class: app.sort === name && 'on', title: t`The most on top, in every group`,
		onclick: () => {
			app.sort = app.sort === name ? undefined : name;
			app.schedule();
		},
	}, text, app.sort === name && ' ↓'));
	const plain = (name, text) => h('span', { role: 'columnheader', class: name }, text);
	return h('div.heads', { key: 'heads', role: 'row' },
		h('span', {}), plain('what', t`Ticket`), plain('doing', t`Now`), plain('where', t`Where`),
		sortable('time', t`Time`), sortable('cost', app.goal.funding === 'client' ? t`Workload` : t`Cost`), sortable('tries', t`Failed`));
}

function title(app, name, indexes, isOpen) {
	const label = app.guest && name === 'asking' ? stageLabel(app, name) : GROUPS[name];
	const all = indexes.every(index => app.chosen.has(index));
	const fold = () => {
		app.folds[isOpen ? 'add' : 'delete'](name);
		app.schedule();
	};
	const pick = () => choose(app, all
		? [...app.chosen].filter(index => !indexes.includes(index)) : [...app.chosen, ...indexes]);
	return h('header', {},
		h('input', { type: 'checkbox', 'aria-label': t`Select all: ${label}`, checked: all, onchange: pick }),
		h('button.fold', { type: 'button', 'aria-expanded': String(isOpen), onclick: fold },
			h('i', {}, isOpen ? '▾' : '▸'), label, h('b', {}, digits(indexes.length))));
}

function line(app, index) {
	const row = app.rows[index];
	const { number } = app.asks.get(row.id) ?? {};
	const time = spent(app, row);
	const cell = (name, ...content) => h('span', { role: 'cell', class: name,
		title: name === 'doing' && content[0] || undefined }, ...content);
	return h('div.line', {
		key: index, role: 'row', 'data-index': index,
		class: [
			standing(row), app.chosen.has(index) && 'selected', index === app.selected && 'open',
			row.suggested && row.suggested !== 'add' && `would-${row.suggested}`,
		].filter(Boolean).join(' '),
	},
		cell('pick', h('input', {
			type: 'checkbox', 'aria-label': t`Select ${row.title}`, checked: app.chosen.has(index),
			onchange: () => toggle(app, index),
		})),
		cell('what',
			h(`i.swatch.${standing(row)}`, {}),
			number && h('b.number', {}, number),
			row.unread && h('i.unread', { title: t`Has not read your message yet` }),
			row.first && h('i.first', { title: t`Comes first` }, '↑'),
			h('button.link', { type: 'button', title: row.title }, row.title),
			(!!app.goal.team?.length || !!row.executor) && h('span.dim.maker', {}, agents(row.executor || app.goal.executor))),
		cell('doing', now(app, row, index)),
		cell('where', area(row.area)),
		cell('figure time', time > 0 && duration(time)),
		cell('figure cost', row.spent_usd > 0 && (app.goal.funding === 'client' ? workload(row.spent_usd, app.goal.budget_usd) : money(row.spent_usd))),
		cell('figure tries', row.failures || ''));
}

/** What the state alone does not say. */
function now(app, row, index) {
	if (row.suggested === 'change' || row.suggested === 'remove') {
		return row.suggested === 'change' ? t`the suggestion would change it` : t`the suggestion would remove it`;
	}
	switch (groupOf(row)) {
		case 'later': {
			const { before: waits } = missing(app.rows, row);
			const more = waits.length > 1 ? t` and ${count(waits.length - 1, 'other')}` : '';
			return t`after ${app.rows[waits[0]]?.title ?? '…'}${more}`;
		}
		case 'queued': return dispatchText(app, row);
		case 'next': {
			if (row.dispatch) return dispatchText(app, row);
			const clip = app.clips[index];
			const isKnown = app.forecast?.pace.basis > 0 && app.scene.runs && clip && !clip.beyond;
			return doing(app, row) ?? (isKnown ? t`in about ${duration(clip.from - app.present())}`
				: clip?.beyond && (app.goal.funding === 'client' ? t`Workload limit reached` : t`the spending limit does not reach this far`));
		}
		case 'integrated':
			return t`${duration(app.now() - row.since)} ago`;
		case 'held':
			return row.began !== undefined && t`its work is kept`;
		case 'suggested':
			return undefined;
		default:
			return doing(app, row);
	}
}

/** The same as in the picture: one ticket opens; with Shift, Ctrl or Cmd it joins the others. */
function click(app, event) {
	const at = event.target.closest('.line');
	if (!at || event.target.matches('input') || getSelection().toString()) {
		return;
	}
	const index = Number(at.dataset.index);
	if (event.shiftKey || event.metaKey || event.ctrlKey) {
		toggle(app, index);
	} else if (index === app.selected) {
		choose(app, []);
	} else {
		app.select(index);
	}
}

/** The ticket above or below the one with the keyboard, as far as its group is open. */
export function besides(app, key) {
	const all = arranged(app).flatMap(({ name, indexes }) => app.folds.has(name) ? [] : indexes);
	const here = all.indexOf(app.cursor);
	const by = { ArrowUp: -1, ArrowDown: 1 }[key];
	return by && all[here === -1 ? 0 : here + by];
}

/** Bring a ticket that was chosen elsewhere into view, above the drawer. */
export function showLine(app, index, drawer) {
	const { list: box } = app.layers;
	let y = HEADS;
	for (const { name, indexes } of arranged(app)) {
		const at = indexes.indexOf(index);
		if (at < 0) {
			y += TITLE + (app.folds.has(name) ? 0 : indexes.length * LINE);
			continue;
		}
		if (app.folds.delete(name)) {
			// It has the height that it needs once it is drawn.
			app.reveal = index;
			return app.schedule();
		}
		y += TITLE + at * LINE;
		if (y - TITLE - HEADS < box.scrollTop) {
			box.scrollTop = y - TITLE - HEADS;
		} else if (y + LINE > box.scrollTop + box.clientHeight - drawer) {
			box.scrollTop = y + LINE + 12 - box.clientHeight + drawer;
		}
		return;
	}
}
