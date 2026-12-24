// Reading and showing patches.

import { h } from './dom.js';
import { t } from './i18n.js';

const LONGEST = 1500;

/** A patch from git, taken apart into files. */
export function parse(patch) {
	const files = [];
	let file;
	let left = 0;
	let right = 0;
	let numbers = [0, 0];
	for (const line of patch.split('\n')) {
		const hunk = line.match(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/);
		if (left > 0 || right > 0) {
			// Inside a hunk its length decides, not what a line looks like.
			const kind = { '+': 'add', '-': 'del', '\\': 'note' }[line[0]] ?? 'same';
			const both = kind === 'same';
			file.lines.push({
				kind, text: line.slice(1),
				old: both || kind === 'del' ? numbers[0]++ : '',
				new: both || kind === 'add' ? numbers[1]++ : '',
			});
			left -= both || kind === 'del';
			right -= both || kind === 'add';
			file.added += kind === 'add';
			file.removed += kind === 'del';
		} else if (line.startsWith('diff --git ')) {
			file = { name: line.replace(/^diff --git a\/.* b\//, ''), what: '', lines: [], added: 0, removed: 0 };
			files.push(file);
		} else if (hunk && file) {
			numbers = [Number(hunk[1]), Number(hunk[3])];
			[left, right] = [Number(hunk[2] ?? 1), Number(hunk[4] ?? 1)];
			file.lines.push({ kind: 'hunk', text: line, old: '', new: '' });
		} else if (file) {
			const what = line.match(/^(new|deleted) file|^rename (?:from|to) |^Binary files/);
			if (what) {
				file.what = what[1] ?? (line.startsWith('Binary') ? 'binary' : 'renamed');
			}
		}
	}
	return files;
}

const WHAT = { new: t`new`, deleted: t`deleted`, renamed: t`renamed` };

/** `src/a.rs  new  +12 −3` */
export function headline(file) {
	return [
		h('span.file', { title: file.name }, file.name),
		file.what && h('span.dim', {}, WHAT[file.what] ?? file.what),
		file.added > 0 && h('span.plus', {}, `+${file.added}`),
		file.removed > 0 && h('span.minus', {}, `−${file.removed}`),
	];
}

export function lines(file) {
	if (file.lines.length === 0) {
		return h('p.dim', {}, file.what === 'binary' ? t`Not a text file.` : t`No lines changed.`);
	}
	const signs = { add: '+', del: '−' };
	return [
		h('table.diff', {}, h('tbody', {}, file.lines.slice(0, LONGEST).map((line, i) =>
			h('tr', { key: i, class: line.kind },
				h('td.at', {}, line.old), h('td.at', {}, line.new),
				h('td.sign', {}, signs[line.kind] ?? ''), h('td', {}, line.text))))),
		file.lines.length > LONGEST
			&& h('p.dim', {}, t`${file.lines.length - LONGEST} more lines. The whole patch: aixlarity goal diff`),
	];
}
