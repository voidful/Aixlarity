// The main picture. Like a score, it has a line for every part, bars that play at
// the same time, and one line that moves through all of them: now. Left of it is
// what happened, right of it what is expected.

import { choose, chooseOpen, toggle } from './choice.js';
import { h, render } from './dom.js';
import { waitFor } from './form.js';
import { t } from './i18n.js';
import { areaAt, clipAt, clipsIn, pins, ticks } from './layout.js';
import { agents, area, CAUSES, clock, count, digits, doing, duration, mark, missing, quiet, reliesOn, stageLabel, standing } from './words.js';

/** Width of the names on the left and height of the ruler, in pixels. */
export const GUTTER = 184;
export const TOP = 92;
/** From which lane height on a clip has a title, one of full size, and a line on what it does. */
const TITLE = 16;
const LARGE = 20;
const DOING = 34;
/** Height of one line of words in a clip. */
const LINE = 15;
const PIN = 18;
/** With so many tickets only those on the screen and this far around it are drawn. */
const MANY = 300;
const AROUND = 300;

const px = number => `${number.toFixed(1)}px`;
/** Nobody sees less than half a pixel, but the browser would have to draw it. */
const half = number => Math.round(number * 2) / 2;

export function score(app) {
	const { layers } = app;
	const measure = box => {
		layers.box = box;
		const see = () => {
			if (box.clientWidth) {
				app.size = { width: box.clientWidth, height: box.clientHeight };
				app.schedule();
			}
		};
		new ResizeObserver(see).observe(box);
		see();
	};
	return h('div.score', { key: 'score' },
		h('div.scroll', {
			key: 'scroll', ref: measure,
			onscroll: () => scrolled(app),
			onwheel: event => wheel(app, event),
			onclick: event => click(app, event),
			onpointerdown: event => press(app, event),
			onpointermove: event => app.frame ? stretch(app, event) : hover(app, event),
			onpointerup: () => release(app),
			onpointercancel: () => release(app),
			onpointerleave: () => hover(app),
		}, app.picture && sheet(app)),
		h('div', { key: 'tip', ref: box => { layers.tip = box; } }));
}

function sheet(app) {
	const { picture, goal, layers } = app;
	const width = GUTTER + picture.width + 40;
	const now = half(GUTTER + picture.now * picture.scale);
	const drawer = app.selected !== undefined ? 400 : 0;
	const isThin = picture.lane < TITLE;
	const shown = visible(app);
	const cursor = picture.clips[app.cursor] ?? picture.drawn[0];
	// How many lines a clip has room for: two of three belong to the title.
	const room = Math.max(1, Math.floor((picture.lane - 4) / LINE));
	const more = Math.max(1, Math.floor(room / 3));
	return h('div.sheet', { style: {
		width: px(width), height: px(TOP + picture.height + drawer),
		'--room': room, '--title': Math.max(1, room - more), '--more': more,
	} },
		picture.bands.map(band => bandRow(app, band)),
		goal.mode !== 'draft' && h('div.now', { key: 'now', style: { left: px(now) } }),
		isThin ? hairs(app, shown) : shown.map(clip => block(app, clip, clip === cursor)),
		isThin && cursor && handle(app, cursor),
		h('div', { key: 'links', ref: box => { layers.links = box; } }),
		isThin && numbered(app, now),
		app.frame?.to && frame(app.frame),
		ruler(app, now));
}

/**
 * The lines between tickets and the words beside the mouse. They are drawn by
 * themselves, so that moving the mouse over a thousand tickets draws none of them.
 */
export function pointed(app) {
	const { links: lines, tip: box } = app.layers;
	if (lines?.isConnected && app.picture) {
		render(lines, links(app));
		render(box, tip(app));
	}
}

/** What the mouse is about to select. */
function frame({ from, to }) {
	return h('div.frame', { style: {
		left: px(GUTTER + Math.min(from.x, to.x)), top: px(TOP + Math.min(from.y, to.y)),
		width: px(Math.abs(to.x - from.x)), height: px(Math.abs(to.y - from.y)),
	} });
}

// ---- parts of the project ----

function bandRow(app, band) {
	const { picture } = app;
	const cut = band.name.lastIndexOf('/') + 1;
	const inside = row => row.area === band.name;
	const left = band.total - band.done;
	return h('div.band', {
		key: `band ${band.name}`, class: picture.lane < TITLE && 'fine',
		style: { top: px(TOP + band.y), height: px(band.height), 'background-size': `100% ${px(picture.lane)}` },
	},
		h('div.part', {}, h('div', {},
			h('button.path', {
				type: 'button', disabled: left === 0, onclick: () => chooseOpen(app, inside),
				title: left > 0 ? t`${area(band.name)}: select what is left to do` : area(band.name),
			},
				cut > 0 && h('span', {}, band.name.slice(0, cut)),
				h('b', {}, area(band.name.slice(cut)))),
			h('span.sum', {}, t`${digits(band.done)} of ${digits(band.total)}`))));
}

// ---- tickets ----

/** With many tickets only those on the screen are drawn, and those close to it. */
function visible(app) {
	const { picture, size, layers: { box } } = app;
	if (!box || picture.drawn.length < MANY) {
		app.window = undefined;
		return picture.drawn;
	}
	const { left, right, top, bottom } = app.window = {
		left: box.scrollLeft - AROUND, right: box.scrollLeft + size.width + AROUND,
		top: box.scrollTop - AROUND, bottom: box.scrollTop + size.height + AROUND,
	};
	return picture.drawn.filter(clip => clip.index === app.selected || clip.index === app.cursor
		|| clip.x + clip.w > left && clip.x < right && clip.y + picture.lane > top && clip.y < bottom);
}

/** The tip does not belong to what is under the mouse now, and the rest only has to be drawn if there is more to see. */
function scrolled(app) {
	const { window, size, layers: { box } } = app;
	if (app.hover !== undefined) {
		app.hover = undefined;
		pointed(app);
	}
	if (window && (box.scrollLeft < window.left || box.scrollLeft + size.width > window.right
		|| box.scrollTop < window.top || box.scrollTop + size.height > window.bottom)) {
		app.schedule();
	}
}

const isDim = (app, row) => Boolean(app.filter || app.only) && !app.matches(row);
const isChosen = (app, { row, index }) => app.form
	? app.form.depends_on.includes(row.id) || app.form.relies_on.includes(row.id)
	: app.chosen.has(index);

/** How much of a clip lies in the past. It ends where the agent was last heard of. */
function known(app, clip) {
	const { now, scale } = app.picture;
	const until = now - (app.scene.runs ? quiet(clip.row, app.now()) : 0);
	return half(Math.min(clip.w, Math.max(0, until - clip.start) * scale));
}

const describe = (app, row) => `${row.title}. ${agents(row.executor || app.goal.executor)}. ${stageLabel(app, standing(row))}. ${area(row.area)}`;

/**
 * Tickets that are too thin for words: one shape for all that look alike. A
 * thousand of them are as much work for the browser as a few buttons. The mouse
 * finds them by where they are, and the list has the same ones in words.
 */
function hairs(app, shown) {
	const { lane, scale } = app.picture;
	const [below, above] = [new Map(), new Map()];
	const add = (shapes, look, line) => {
		const lines = shapes.get(look);
		lines ? lines.push(line) : shapes.set(look, [line]);
	};
	for (const clip of shown) {
		const { row } = clip;
		const stands = standing(row);
		const dim = isDim(app, row) ? ' dim' : '';
		clip.line ??= `M${half(clip.x)} ${half(clip.y)}h${half(clip.w)}`;
		if (isChosen(app, clip)) {
			add(below, `selected${dim}`, clip.line);
		} else {
			const more = stands !== 'waiting' ? '' : `${row.ready ? ' ready' : ''}${clip.beyond ? ' beyond' : ''}`;
			add(below, stands + more + dim, clip.line);
			if (stands === 'working' || stands === 'claimed') {
				add(above, `past ${stands}${dim}`, `M${half(clip.x)} ${half(clip.y)}h${known(app, clip)}`);
			}
		}
		for (const at of clip.cuts) {
			add(above, `cut${dim}`, `M${half(at * scale - 1.5)} ${half(clip.y)}h3`);
		}
		if (row.suggested && row.suggested !== 'add') {
			add(above, `would${dim}`, clip.line);
		}
	}
	const shapes = looks => [...looks].sort(([a], [b]) => a < b ? -1 : 1)
		.map(([look, lines]) => h('path', { key: look, class: look, d: lines.join('') }));
	return h('svg.hairs', {
		key: 'hairs', role: 'img', 'aria-label': t`${count(shown.length, 'ticket')} over time. The list says the same in words.`,
		style: { top: px(TOP + lane / 2) }, 'stroke-width': lane - (lane >= 4 ? 1 : 0.5),
	}, shapes(below), shapes(above));
}

/** The one that the keyboard is at, where the others are only shapes. */
function handle(app, clip) {
	const { lane } = app.picture;
	return h('button.clip.thin', {
		key: 'handle', type: 'button', 'data-index': clip.index, tabindex: 0,
		'aria-pressed': String(app.chosen.has(clip.index)), 'aria-label': describe(app, clip.row),
		style: { left: px(GUTTER + clip.x), top: px(TOP + clip.y), width: px(clip.w), height: px(lane) },
	});
}

/** A ticket with room for words. As long as nothing about it changes, it is not described again. */
function block(app, clip, isCursor) {
	const { lane, scale } = app.picture;
	const { row, index } = clip;
	const more = lane >= DOING && doing(app, row);
	const number = app.asks.get(row.id)?.number;
	const past = clip.begun && !clip.done && known(app, clip);
	const [chosen, dim] = [isChosen(app, clip), isDim(app, row)];
	const facts = [
		row, clip.cuts, clip.beyond, half(clip.x), half(clip.y), half(clip.w), lane, clip.cuts.length && scale,
		more, number, past, chosen, dim, isCursor, app.chosen.has(index),
	];
	if (clip.facts?.every((fact, i) => fact === facts[i])) {
		return clip.shape;
	}
	clip.facts = facts;
	const stands = standing(row);
	return clip.shape = h('button.clip', {
		key: index, type: 'button', 'data-index': index,
		class: [
			stands,
			row.ready && 'ready',
			clip.begun && 'begun',
			lane < LARGE && 'small',
			clip.beyond && stands === 'waiting' && 'beyond',
			row.suggested && row.suggested !== 'add' && `would-${row.suggested}`,
			chosen && 'selected',
			dim && 'dim',
		].filter(Boolean).join(' '),
		tabindex: isCursor ? 0 : -1,
		'aria-pressed': String(app.chosen.has(index)), 'aria-label': describe(app, row),
		style: { left: px(GUTTER + half(clip.x)), top: px(TOP + half(clip.y)), width: px(half(clip.w)), height: px(lane - 3) },
	},
		past !== false && h('i.past', { style: { width: px(past) } }),
		clip.cuts.map((at, i) => h('i.cut', { key: `cut ${i}`, style: { left: px((at - clip.start) * scale) } })),
		h('span.label', {},
			number && h('b.number', {}, number),
			clip.w > 34 && h('span.words', { class: !more && 'alone' },
				h('span.title', {},
					row.unread && h('i.unread', { title: t`Has not read your message yet` }),
					row.first && h('i.first', { title: t`Comes first` }, '↑'),
					(!!app.goal.team?.length || !!row.executor) && h('b.maker', {}, agents(row.executor || app.goal.executor), ' · '),
					row.title),
				more && h('span.doing', {}, more))));
}

/** Whoever needs the user stands out at any size. */
function numbered(app, now) {
	const { picture, asks } = app;
	const waiting = picture.drawn.filter(clip => asks.has(clip.row.id));
	return pins(waiting, picture.lane, PIN).map(({ clip, y, column }) => h('button.number.pin', {
		key: `pin ${clip.index}`, type: 'button', tabindex: -1, 'data-index': clip.index, 'aria-hidden': 'true',
		style: { left: px(now + 5 + column * (PIN + 2)), top: px(TOP + y - PIN / 2) },
	}, asks.get(clip.row.id).number));
}

/**
 * From the end of one clip to the beginning of another. Where clips have titles, the
 * line runs between the lanes: through a title it would strike it out, and that means
 * something else here.
 */
function route(from, to, lane) {
	const [x1, y1] = [from.x + from.w, from.y + lane / 2 - 1];
	const [x2, y2] = [to.x, to.y + lane / 2 - 1];
	if (x2 < x1 - 1) {
		// With a promise it begins before the other is done, maybe together with it.
		const aside = Math.min(from.x, x2) - 7;
		return `M${from.x} ${y1} H${aside} V${y2} H${x2}`;
	}
	if (lane < 14 || x2 - x1 < 16) {
		const bend = Math.max(14, Math.abs(x2 - x1) / 2);
		return `M${x1} ${y1} C${x1 + bend} ${y1} ${x2 - bend} ${y2} ${x2} ${y2}`;
	}
	const between = to.y < from.y ? from.y - 1 : from.y + lane - 1;
	const [out, back] = [Math.sign(between - y1) * 4, Math.sign(y2 - between) * 4];
	return `M${x1} ${y1} q4 0 4 ${out} V${between - out} q0 ${out} 4 ${out} `
		+ `H${x2 - 8} q4 0 4 ${back} V${y2 - back} q0 ${back} 4 ${back}`;
}

/** What a ticket waits for and what waits for it, one step each way. */
function links({ picture, rows, hover, selected }) {
	const index = hover ?? selected;
	const clip = picture.clips[index];
	if (!clip) {
		return null;
	}
	const line = (from, to, name) => h('path', {
		key: `${from.index} ${to.index}`, class: name, d: route(from, to, picture.lane),
	});
	const isDrawn = i => picture.clips[i];
	const before = [
		...clip.row.depends_on.filter(isDrawn).map(i => line(picture.clips[i], clip, 'before')),
		...reliesOn(clip.row).filter(isDrawn).map(i => line(picture.clips[i], clip, 'before promise')),
	];
	const after = rows.flatMap((row, i) => !isDrawn(i) ? []
		: row.depends_on.includes(index) ? [line(clip, picture.clips[i], 'after')]
			: reliesOn(row).includes(index) ? [line(clip, picture.clips[i], 'after promise')] : []);
	return h('svg.links', { 'aria-hidden': 'true' },
		picture.lane < TITLE && h('path.here', {
			d: `M${half(clip.x)} ${half(clip.y + picture.lane / 2)}h${half(clip.w)}`, 'stroke-width': Math.max(3, picture.lane),
		}),
		before, after.slice(0, 200));
}

// ---- time ----

function ruler(app, now) {
	const { picture, goal, forecast } = app;
	const { scale } = picture;
	const timed = forecast.pace.basis > 0;
	// Before the first ticket is finished, the future has an order but no length.
	const marks = ticks(timed ? picture.width / scale : picture.now, scale);
	const isFree = at => goal.mode === 'draft' || Math.abs(at * scale + 20 - picture.now * scale) > 56
		&& picture.breaks.every(pause => Math.abs(at * scale + 15 - pause.at * scale) > 24);
	return h('div.ruler', {},
		h('div.corner', {},
			h('strong', {}, digits(goal.counts.integrated)),
			h('span', {}, t`of ${count(goal.counts.total, 'ticket')} integrated`),
			// A total that grows makes progress look smaller than it is.
			goal.counts.late > 0 && h('span', {}, t`${digits(goal.counts.late)} added since the start`)),
		burnUp(app),
		marks.filter(isFree).map(at => h('span.tick', { key: at, style: { left: px(GUTTER + at * scale) } },
			`${at > picture.now ? '≈ ' : ''}${mark(at, marks[0])}`)),
		picture.breaks.map(({ at, skipped }) => h('span.break', {
			key: `break ${at}`, title: t`Nobody worked for ${duration(skipped)}`,
			style: { left: px(GUTTER + at * scale) },
		})),
		goal.mode === 'draft'
			? h('span.order', { style: { left: px(GUTTER) } }, t`The order of work. Times come with the first finished ticket.`)
			: h('span.now-tag', { style: { left: px(now) } }, goal.running ? t`now` : clock(app.now())));
}

/** How many tickets were integrated by when, on the same time scale. */
function burnUp({ picture, goal, scene }) {
	const height = 48;
	const { past, ahead } = scene.frame;
	const most = Math.max(goal.counts.total, ahead.at(-1)?.[1] ?? 0, 1);
	const x = at => half(at * picture.scale);
	const y = done => half(height - (height - 4) * done / most);
	const stairs = steps => steps.map(([at, done]) => `H${x(at)}V${y(done)}`).join('');
	const line = `M0 ${height}${stairs(past)}`;
	const [now, done] = [x(picture.now), y(past.at(-1)?.[1] ?? 0)];
	// What is late is still to come.
	const rest = stairs(ahead.map(([at, done]) => [Math.max(at, picture.now), done]));
	return h('svg.burn', { width: half(picture.width), height, 'aria-hidden': 'true' },
		h('path.area', { d: `${line}H${now}V${height}Z` }),
		h('path.line', { d: `${line}H${now}` }),
		h('path.ahead', { d: `M${now} ${done}${rest}` }));
}

// ---- mouse ----

function indexAt(app, event) {
	const at = event?.target.closest('[data-index], .part, .ruler');
	if (!event || at) {
		return at?.dataset.index && Number(at.dataset.index);
	}
	const { x, y } = placeOf(event);
	return app.picture.lane < TITLE ? clipAt(app.picture, x, y)?.index : undefined;
}

/** In the picture, wherever it is scrolled to. */
function placeOf(event) {
	const box = event.currentTarget;
	const corner = box.getBoundingClientRect();
	return { x: event.clientX - corner.left + box.scrollLeft - GUTTER, y: event.clientY - corner.top + box.scrollTop - TOP };
}

/** One ticket opens; with Shift, Ctrl or Cmd it joins the others. */
function click(app, event) {
	if (app.wasDragged || event.target.closest('.part, .ruler')) {
		app.wasDragged = false;
		return;
	}
	const index = indexAt(app, event);
	if (app.form) {
		// Instead of losing what is typed: which tickets does this one wait for?
		return index !== undefined && waitFor(app, index);
	}
	if (index === undefined) {
		choose(app, []);
	} else if (event.shiftKey || event.metaKey || event.ctrlKey) {
		toggle(app, index);
	} else if (index === app.selected) {
		choose(app, []);
	} else {
		app.select(index);
	}
}

/** Tickets cannot be moved, so a drag may begin on one as well. */
function press(app, event) {
	const box = event.currentTarget;
	const corner = box.getBoundingClientRect();
	const onBar = event.clientX - corner.left > box.clientWidth || event.clientY - corner.top > box.clientHeight;
	app.wasDragged = false;
	const onPicture = !onBar && !event.target.closest('.part, .ruler');
	if (event.button === 0 && event.pointerType !== 'touch' && onPicture && !app.form) {
		const kept = event.shiftKey || event.metaKey || event.ctrlKey ? [...app.chosen] : [];
		app.frame = { from: placeOf(event), to: undefined, kept };
	}
}

function stretch(app, event) {
	const { from, to, kept } = app.frame;
	const here = placeOf(event);
	if (!to && Math.hypot(here.x - from.x, here.y - from.y) < 5) {
		return;
	}
	if (!to) {
		event.currentTarget.setPointerCapture(event.pointerId);
		hover(app);
	}
	app.frame.to = here;
	choose(app, [...kept, ...clipsIn(app.picture, from, here).map(clip => clip.index)]);
}

function release(app) {
	app.wasDragged = Boolean(app.frame?.to);
	app.frame = undefined;
	app.schedule();
}

function hover(app, event) {
	const index = app.picture && indexAt(app, event);
	if (index !== app.hover) {
		app.hover = index;
		app.layers.box.style.cursor = index === undefined ? '' : 'pointer';
		pointed(app);
	}
}

/** Ctrl or Cmd and the wheel, or two fingers on a trackpad. */
function wheel(app, event) {
	if (event.ctrlKey || event.metaKey) {
		event.preventDefault();
		const corner = event.currentTarget.getBoundingClientRect();
		zoom(app, Math.exp(-event.deltaY / 300), [event.clientX - corner.left, event.clientY - corner.top]);
	}
}

/**
 * Show less, but larger. What is under `point` stays there; without a mouse that
 * is the line of now, or the middle.
 */
export function zoom(app, by, point) {
	const { picture } = app;
	const box = document.querySelector('.scroll');
	if (!box || !picture) {
		return;
	}
	app.zoom = Math.min(60, Math.max(1, app.zoom * by));
	app.schedule();
	if (app.afterDraw) {
		// The step before is not drawn yet, so its fixed point still holds.
		return;
	}
	const wide = box.clientWidth - GUTTER;
	const now = picture.now * picture.scale - box.scrollLeft;
	const x = point ? point[0] - GUTTER : now > 0 && now < wide ? now : wide / 2;
	const y = (point ? point[1] : box.clientHeight / 2) - TOP;
	const share = (box.scrollLeft + x) / picture.zoom;
	const place = areaAt(picture.bands, box.scrollTop + y);
	app.afterDraw = () => {
		const band = app.picture.bands[place?.index];
		box.scrollLeft = share * app.picture.zoom - x;
		box.scrollTop = band ? band.y + place.share * band.height - y : 0;
	};
}

function tip(app) {
	const { picture, hover, forecast, size, layers: { box } } = app;
	const clip = picture.clips[hover];
	if (!clip || !box || hover === app.selected) {
		return null;
	}
	const { row } = clip;
	const stands = standing(row);
	const x = GUTTER + clip.x - box.scrollLeft;
	const y = TOP + clip.y - box.scrollTop + picture.lane;
	const above = y > size.height - 170;
	const { before: { length: waits }, promised: { length: early } } = missing(app.rows, row);
	const spent = clip.begun && duration((clip.done ? clip.until : picture.now) - clip.start);
	return h('div.tip', {
		style: {
			left: px(Math.max(8, Math.min(x, size.width - 330))),
			top: above ? 'auto' : px(y + 4),
			bottom: above ? px(size.height - y + picture.lane + 4) : 'auto',
		},
	},
		h('strong', {}, row.title),
		h('span', {}, [stageLabel(app, stands), spent, area(row.area), row.executor && agents(row.executor)].filter(Boolean).join(' · ')),
		(stands === 'working' || stands === 'asking') && h('span.doing', {}, doing(app, row)),
		row.suggested === 'change' && h('span', {}, t`The suggestion would change it`),
		row.suggested === 'remove' && h('span', {}, t`The suggestion would remove it`),
		row.first && h('span', {}, t`Comes before others`),
		row.unread && h('span', {}, t`Has not read your message yet`),
		row.failures > 0 && h('span', {}, t`Failed ${count(row.failures, 'time')}, last: ${CAUSES[row.cause] ?? ''}`),
		waits > 0 && h('span', {}, t`Waits for ${count(waits, 'ticket')}`),
		waits === 0 && early > 0 && h('span', {}, t`Need not wait for ${count(early, 'ticket')}, because it knows what comes`),
		clip.stuck && h('span', {}, t`Nothing happens until a ticket on hold goes on`),
		clip.beyond && !clip.stuck && stands === 'waiting' && h('span', {}, t`The spending limit does not reach this far`),
		!clip.begun && !clip.beyond && forecast.pace.basis > 0 && app.goal.running
			&& h('span', {}, t`Starts in about ${duration(clip.start - picture.now)}`));
}
