// Agents write Markdown. This shows the little of it that they use in a few
// sentences: paragraphs, lists, code and bold. The rest stays as it was typed, and
// nothing of it can become part of the page's own code.

import { h } from './dom.js';

const ITEM = /^\s*(?:[-*]|\d+[.)])\s+/;
const HEADING = /^#{1,6}\s+/;
const FENCE = /^\s*```/;

/** Code and bold within a line. */
export function words(text) {
	return text.split(/(`[^`\n]+`|\*\*[^\n]+?\*\*)/).map((part, i) =>
		i % 2 === 0 ? part : part[0] === '`' ? h('code', {}, part.slice(1, -1)) : h('b', {}, words(part.slice(2, -2))));
}

export function prose(text) {
	const blocks = [];
	let open;
	const add = (kind, line) => {
		if (open?.kind !== kind) {
			open = { kind, lines: [] };
			blocks.push(open);
		}
		open.lines.push(line);
	};
	for (const line of text.trim().split('\n')) {
		if (FENCE.test(line)) {
			open = open?.kind === 'code' ? undefined : { kind: 'code', lines: [] };
			open && blocks.push(open);
		} else if (open?.kind === 'code') {
			open.lines.push(line);
		} else if (!line.trim()) {
			open = undefined;
		} else if (HEADING.test(line)) {
			open = undefined;
			add('title', line.replace(HEADING, ''));
			open = undefined;
		} else if (ITEM.test(line)) {
			add('list', line.replace(ITEM, ''));
		} else if (open?.kind === 'list') {
			// A long item goes on in the next line.
			open.lines.push(`${open.lines.pop()} ${line.trim()}`);
		} else {
			add('text', line);
		}
	}
	return blocks.map(({ kind, lines }) => {
		switch (kind) {
			case 'code': return h('pre', {}, lines.join('\n'));
			case 'title': return h('p', {}, h('b', {}, words(lines[0])));
			case 'list': return h('ul', {}, lines.map(line => h('li', {}, words(line))));
			default: return h('p', {}, words(lines.join('\n')));
		}
	});
}
