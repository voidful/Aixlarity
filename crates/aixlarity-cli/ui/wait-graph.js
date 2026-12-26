// Follow the scheduler's current waits. A downstream relationship in the
// plan can be useful context even when neither agent has to stop for it.
import { t } from './i18n.js';
import { isOpen } from './layout.js';
import { standing } from './words.js';

export const labels = {
	prerequisite: t`Waiting to start`,
	check_dependency: t`Waiting to run checks`,
	overlap: t`Overlapping files`,
};

export function reason(row) {
	return row && isOpen(row) && !row.held && Object.hasOwn(labels, row.dispatch?.reason)
		? row.dispatch.reason : undefined;
}

// "other" identifies one real write conflict. For prerequisites the
// complete set lives on the row, even when dispatch only shows one example.
function eachLink(rows, index, why, visit) {
	const row = rows[index];
	const candidates = why === 'overlap' ? [row.dispatch.other]
		: why === 'prerequisite' ? row.depends_on : row.relies_on;
	let missing = false, linked = false;
	for (const next of candidates ?? []) {
		if (!Number.isInteger(next) || next === index || !rows[next]) {
			missing = true;
			continue;
		}
		if (!isOpen(rows[next])) continue;
		linked = true;
		visit(next);
	}
	return linked && !missing;
}

const priority = row => {
	if (['asking', 'parked', 'held'].includes(standing(row))) return 0;
	if (['quota', 'budget'].includes(row.dispatch?.reason)) return 1;
	return 2;
};

/** A breadth-first walk keeps one shortest route to each root. Retain only
 * parent pointers, even for 5,000 tickets with many shared dependencies. */
export function traceWait(rows, start) {
	const seen = new Map([[start, { depth: 0 }]]);
	const queue = [start], roots = [];
	const parents = new Map(), degree = new Map();
	let incomplete = false;
	for (let cursor = 0; cursor < queue.length; cursor++) {
		const index = queue[cursor], row = rows[index];
		const why = reason(row);
		if (!why) {
			if (index !== start) roots.push(index);
			continue;
		}
		const complete = eachLink(rows, index, why, next => {
			if (!parents.has(next)) parents.set(next, []);
			parents.get(next).push(index);
			degree.set(index, (degree.get(index) ?? 0) + 1);
			if (seen.has(next)) return;
			seen.set(next, { from: index, why, depth: seen.get(index).depth + 1 });
			queue.push(next);
		});
		if (!complete) incomplete = true;
	}
	// A conflict can form a cycle on just one branch. Peeling the leaves
	// distinguishes it from two valid routes to the same waiting ticket.
	const done = queue.filter(index => !degree.has(index));
	for (let i = 0; i < done.length; i++) {
		for (const parent of parents.get(done[i]) ?? []) {
			degree.set(parent, degree.get(parent) - 1);
			if (degree.get(parent) === 0) done.push(parent);
		}
	}
	roots.sort((a, b) => priority(rows[a]) - priority(rows[b]) || seen.get(a).depth - seen.get(b).depth);
	return { roots, seen, incomplete: incomplete || done.length !== queue.length };
}

export function waitPath(trace, root) {
	const path = [];
	for (let at = root; trace.seen.has(at); at = trace.seen.get(at).from) path.push(at);
	return path.reverse();
}

// The scheduler already counted all sources. Reverse the edges just once
// when the reader expands a source. Retain one route per waiting ticket.
export function waitingFor(rows, root) {
	const children = new Map();
	rows.forEach((row, i) => {
		const why = reason(row);
		if (!why) return;
		eachLink(rows, i, why, parent => {
			if (!children.has(parent)) children.set(parent, []);
			children.get(parent).push(i);
		});
	});
	const via = new Map(), order = [root];
	for (let i = 0; i < order.length; i++) {
		const from = order[i];
		for (const index of children.get(from) ?? []) {
			if (index === root || via.has(index)) continue;
			via.set(index, from);
			order.push(index);
		}
	}
	return { via, order: order.slice(1) };
}

export function pathToSource(via, index) {
	const path = [index];
	while (via.has(index)) {
		index = via.get(index);
		path.push(index);
	}
	return path;
}
