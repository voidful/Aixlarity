// Where things are on the screen. When a ticket begins and in which lane it lies is
// worked out by the program (`picture.rs`), in milliseconds and lanes, because that
// takes all tickets together. Here they are only multiplied, as often as a window
// changes, somebody zooms, or a moment passes. No page and no clock, so that it can
// be tested by itself (tests/layout.test.js).
//
// Rows keep their position for the life of a goal, so everything here is found by
// position too. Where a ticket was removed, there is a hole.

import { reliesOn } from './words.js';

/** Whether a ticket is still on the list, or would be. */
export const isWanted = row => row.stage !== 'dropped' || row.suggested === 'add';

/** Whether an agent has ever worked on it. */
export const hasBegun = row => row.began !== undefined;

/** Whether something can still be done about a ticket. */
export const isOpen = row => row.stage !== 'integrated' && row.stage !== 'dropped' && row.suggested !== 'add';

/** These tickets and all that wait for them, directly or not. */
export function withDependents(rows, indexes) {
	const all = new Set(indexes);
	let before;
	do {
		before = all.size;
		rows.forEach((row, index) => {
			if (isOpen(row) && [...row.depends_on, ...reliesOn(row)].some(other => all.has(other))) {
				all.add(index);
			}
		});
	} while (all.size > before);
	return all;
}

/** Below this height the name of an area does not fit. */
const NAME = 38;
const GAP = 8;
/** Height of a lane: from a hair in an overview to room for a whole title. */
const LEAST = 1.5;
const MOST = 96;

/**
 * Everything the timeline shows, in pixels from its upper left corner. The clips are
 * the same objects every time: a thousand new ones several times a second would only
 * be work for the browser.
 *
 * `kept`: from the last picture. Without a zoom everything fits, however much is
 * added. Once the user has zoomed in, the scale is theirs, and no agent changes it.
 */
export function place({ frame, clips, now, width, height, zoom, kept }) {
	const fit = { range: frame.range, lane: laneHeight(frame.bands.map(band => band.lanes), height) };
	const base = zoom > 1 && kept ? kept : fit;
	const lane = Math.min(MOST, zoom * base.lane);
	const scale = width * zoom / base.range;
	const tops = new Map();
	let bottom = 0;
	const bands = frame.bands.map(band => {
		const y = bottom;
		const tall = Math.max(NAME, band.lanes * lane);
		tops.set(band.name, y);
		bottom += tall + GAP;
		return { ...band, y, height: tall };
	});
	const drawn = clips.filter(Boolean);
	for (const clip of drawn) {
		clip.done = clip.row.stage === 'integrated';
		clip.begun = hasBegun(clip.row);
		// What has not begun cannot be in the past, and what is late is not over yet.
		clip.start = clip.begun ? clip.from : Math.max(clip.from, now);
		clip.end = clip.done ? clip.until
			: Math.max(clip.until, clip.begun ? now : clip.start + (clip.until - clip.from) / 2);
		const x = clip.start * scale;
		const y = tops.get(clip.row.area) + clip.lane * lane;
		const w = Math.max(3, (clip.end - clip.start) * scale - 2);
		if (x !== clip.x || y !== clip.y || w !== clip.w) {
			Object.assign(clip, { x, y, w, line: undefined });
		}
	}
	return {
		now, clips, drawn, bands, lane, scale, zoom, kept: base,
		breaks: frame.breaks, width: frame.range * scale, height: bottom,
	};
}

/** Of `count` lines that are `line` pixels high: which ones are on the screen, or nearly. */
export function linesAt(count, line, from, to, margin = 300) {
	const within = number => Math.min(count, Math.max(0, number));
	return [within(Math.floor((from - margin) / line)), within(Math.ceil((to + margin) / line))];
}

/**
 * Height of one lane so that all of them fill the screen, within reason. An area
 * is at least as high as its name, so many areas may need more than the screen.
 */
export function laneHeight(counts, height) {
	const room = Math.max(height, counts.length * (NAME + GAP));
	const fits = lane => counts.reduce((sum, count) => sum + Math.max(NAME, count * lane) + GAP, 0) <= room;
	let lane = MOST;
	while (lane > LEAST && !fits(lane)) {
		lane -= lane > 4 ? 1 : 0.5;
	}
	return lane;
}

/** The clip at a point, or the closest one: a hair is hard to hit. */
export function clipAt({ drawn, lane }, x, y, reach = 6) {
	let best;
	for (const clip of drawn) {
		const dx = Math.max(clip.x - x, 0, x - clip.x - clip.w);
		const dy = Math.max(clip.y - y, 0, y - clip.y - lane);
		const far = Math.hypot(dx, dy);
		if (far <= reach && !(far >= best?.far)) {
			best = { clip, far };
		}
	}
	return best?.clip;
}

/** The clips that a rectangle touches. */
export function clipsIn({ drawn, lane }, from, to) {
	const [left, right] = [Math.min(from.x, to.x), Math.max(from.x, to.x)];
	const [top, bottom] = [Math.min(from.y, to.y), Math.max(from.y, to.y)];
	return drawn.filter(clip => clip.x + clip.w > left && clip.x < right && clip.y + lane > top && clip.y < bottom);
}

/**
 * Where the numbers go when the clips are too thin to hold them: next to the line
 * of now, and beside each other where they would overlap.
 */
export function pins(clips, lane, size) {
	const rows = [];
	return [...clips].sort((a, b) => a.y - b.y || a.x - b.x).map(clip => {
		const y = clip.y + lane / 2;
		const row = rows.at(-1);
		if (row && y - row.y < size) {
			row.count++;
		} else {
			rows.push({ y, count: 0 });
		}
		return { clip, y: rows.at(-1).y, column: rows.at(-1).count };
	});
}

/** Where `y` lies between the areas, so that it can be found again after a zoom. */
export function areaAt(bands, y) {
	const index = Math.max(0, bands.findLastIndex(band => band.y <= y));
	const band = bands[index];
	return band ? { index, share: (y - band.y) / band.height } : undefined;
}

/** Round steps for a time axis, at least `apart` pixels from each other. */
export function ticks(length, pixelsPerMs, apart = 96) {
	const seconds = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 28800, 86400];
	const step = 1000 * (seconds.find(s => s * 1000 * pixelsPerMs >= apart) ?? seconds.at(-1));
	const marks = [];
	for (let at = step; at <= length; at += step) {
		marks.push(at);
	}
	return marks;
}

/** Fewest agents that are about as fast as any number of them. */
export function enoughAgents(times) {
	const best = Math.min(...times.map(([, time]) => time));
	return times.find(([, time]) => time <= best * 1.03)?.[0];
}

/** The clip next to `from` in the direction of an arrow key. */
export function neighbour(clips, from, key) {
	const center = clip => (clip.start + clip.end) / 2;
	const [axis, sign] = { ArrowLeft: ['x', -1], ArrowRight: ['x', 1], ArrowUp: ['y', -1], ArrowDown: ['y', 1] }[key];
	let best;
	for (const clip of clips) {
		const dx = center(clip) - center(from);
		const dy = clip.y - from.y;
		const ahead = sign * (axis === 'x' ? dx : dy);
		if (clip === from || ahead <= 0 || (axis === 'x' && dy !== 0)) {
			continue;
		}
		// Up and down: the next lane first, then whoever is closest in time.
		const cost = axis === 'x' ? [ahead, 0] : [ahead, Math.abs(dx)];
		if (!best || cost[0] < best.cost[0] || cost[0] === best.cost[0] && cost[1] < best.cost[1]) {
			best = { clip, cost };
		}
	}
	return best?.clip;
}
