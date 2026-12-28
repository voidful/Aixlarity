// Reading and showing patches.

import { h } from './dom.js';
import { t } from './i18n.js';
import { digits } from './words.js';

const LONGEST = 1500;

/** The runtime can delimit each file even when a hunk ends early. Use
 * Git's exact names and totals, including files with no room for a line. */
export function parse(patch, index) {
	const rows = patch.split('\n');
	if (!index) return sections(rows);
	let first = 0;
	return index.map(({ name, shown, added, removed, truncated }) => {
		const parts = sections(rows.slice(first, first + shown));
		first += shown;
		return {
			name, truncated, added: added ?? 0, removed: removed ?? 0,
			what: added == null ? 'binary' : parts.length > 1 ? 'type' : parts[0]?.what ?? '',
			before: parts[0]?.before, after: parts.at(-1)?.after,
			lines: parts.flatMap(p => p.lines), omitted: parts.reduce((sum, p) => sum + p.omitted, 0),
		};
	});
}

function sections(rows) {
	const files = [];
	let file;
	let left = 0;
	let right = 0;
	let numbers = [0, 0];
	for (const line of rows) {
		const hunk = line.match(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/);
		if (left > 0 || right > 0) {
			// Inside a hunk its length decides, not what a line looks like.
			const kind = { '+': 'add', '-': 'del', '\\': 'note' }[line[0]] ?? 'same';
			const both = kind === 'same';
			if (file.lines.length < LONGEST) file.lines.push({
				kind, text: line.slice(1),
				old: both || kind === 'del' ? numbers[0]++ : '',
				new: both || kind === 'add' ? numbers[1]++ : '',
			});
			else file.omitted++;
			left -= both || kind === 'del';
			right -= both || kind === 'add';
			file.added += kind === 'add';
			file.removed += kind === 'del';
		} else if (line.startsWith('diff --git ')) {
			file = { name: line.replace(/^diff --git a\/.* b\//, ''), what: '', lines: [], omitted: 0, added: 0, removed: 0 };
			files.push(file);
		} else if (hunk && file) {
			numbers = [Number(hunk[1]), Number(hunk[3])];
			[left, right] = [Number(hunk[2] ?? 1), Number(hunk[4] ?? 1)];
			if (file.lines.length < LONGEST) file.lines.push({ kind: 'hunk', text: line, old: '', new: '' });
			else file.omitted++;
		} else if (file) {
			const mode = line.match(/^(old|deleted file|new|new file) mode ([0-7]{6})$/);
			if (mode) file[mode[1].startsWith('new') ? 'after' : 'before'] = mode[2];
			const what = line.match(/^(new|deleted) file|^rename (?:from|to) |^Binary files|^GIT binary patch/);
			if (what) {
				file.what = what[1] ?? (line.startsWith('rename') ? 'renamed' : 'binary');
			}
		}
	}
	return files;
}

const WHAT = { new: t`new`, deleted: t`deleted`, renamed: t`renamed`, binary: t`binary`, type: t`type changed` };

export const partial = file => file.truncated || file.omitted > 0 || file.lines.length > LONGEST;

// A script can become executable without changing a single line. Show the
// effect in the file list as well as the Git modes in its details.
function modeChange({ before, after }) {
	if (after === '100755' && before !== after) return t`Made executable`;
	if (before === '100755' && after === '100644') return t`Removed execute permission`;
	if (after === '120000') return t`Symbolic link`;
	if (after === '160000') return t`Git submodule`;
}

/** `src/a.rs  new  +12 −3` */
export function headline(file) {
	const mode = modeChange(file);
	return [
		h('span.file', { title: file.name }, file.name),
		file.what && h('span.dim', {}, WHAT[file.what] ?? file.what),
		mode && h('span.dim', {}, mode),
		partial(file) && h('span.dim', {}, t`Partial preview`),
		file.added > 0 && h('span.plus', {}, `+${digits(file.added)}`),
		file.removed > 0 && h('span.minus', {}, `−${digits(file.removed)}`),
	];
}

export function lines(file, command) {
	const mode = modeChange(file);
	const permissions = mode && h('p.preview-note', {}, mode, ' · ',
		h('code', {}, [file.before, file.after].filter(Boolean).join(' → ')));
	const note = partial(file) && h('p.dim.preview-note', {},
		t`Only part of this file’s changes fit in the preview.`,
		command && [' ', t`For the full text diff, run`, ' ', h('code', {}, command)]);
	if (file.lines.length === 0) {
		return [permissions, note || (!permissions || file.what === 'binary')
			&& h('p.dim', {}, file.what === 'binary' ? t`Not a text file.` : t`No lines changed.`)];
	}
	const signs = { add: '+', del: '−' };
	return [
		permissions,
		note,
		h('table.diff', {}, h('tbody', {}, file.lines.slice(0, LONGEST).map((line, i) =>
			h('tr', { key: i, class: line.kind },
				h('td.at', {}, line.old), h('td.at', {}, line.new),
				h('td.sign', {}, signs[line.kind] ?? ''), h('td', {}, line.text))))),
	];
}
