import assert from 'node:assert/strict';
import { test } from 'node:test';
import { headline, lines, parse, partial } from '../diff.js';

const patch = `diff --git a/notes/a.txt b/notes/a.txt
index 1..2 100644
--- a/notes/a.txt
+++ b/notes/a.txt
@@ -1,3 +1,3 @@
 first
--- a line that looks like a header
+diff --git a/fake b/fake
 last
@@ -10 +10,2 @@
 ten
+eleven
\\ No newline at end of file
diff --git a/new.txt b/new.txt
new file mode 100644
index 0..3
--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+hello
diff --git a/old.txt b/old.txt
deleted file mode 100644
@@ -1 +0,0 @@
-bye
diff --git a/logo.png b/logo.png
index 4..5 100644
Binary files a/logo.png and b/logo.png differ
`;

test('a patch is taken apart into files', () => {
	const files = parse(patch);
	assert.deepEqual(files.map(({ name, what, added, removed }) => [name, what, added, removed]), [
		['notes/a.txt', '', 2, 1],
		['new.txt', 'new', 1, 0],
		['old.txt', 'deleted', 0, 1],
		['logo.png', 'binary', 0, 0],
	]);
});

test('inside a hunk only its length decides', () => {
	const [{ lines }] = parse(patch);
	assert.deepEqual(lines.map(line => [line.kind, line.old, line.new, line.text]), [
		['hunk', '', '', '@@ -1,3 +1,3 @@'],
		['same', 1, 1, 'first'],
		['del', 2, '', '-- a line that looks like a header'],
		['add', '', 2, 'diff --git a/fake b/fake'],
		['same', 3, 3, 'last'],
		['hunk', '', '', '@@ -10 +10,2 @@'],
		['same', 10, 10, 'ten'],
		['add', '', 11, 'eleven'],
	]);
});

test('no patch, no files', () => assert.deepEqual(parse(''), []));

test('a clipped hunk cannot absorb the next file or change the totals from Git', () => {
	const preview = 'diff --git a/long b/long\n@@ -0,0 +1,6000 @@\n+first\n'
		+ 'diff --git a/a b/report b/a b/report\n@@ -0,0 +1 @@\n+second\n';
	const files = parse(preview, [
		{ name: 'long', shown: 3, added: 6000, removed: 0, truncated: true },
		{ name: 'logo.png', shown: 0, added: null, removed: null, truncated: true },
		{ name: 'a b/report', shown: 3, added: 1, removed: 0, truncated: false },
		{ name: 'no-room', shown: 0, added: 1, removed: 0, truncated: true },
	]);
	assert.equal(files[0].added, 6000);
	assert.deepEqual(files[0].lines.map(line => line.text), ['@@ -0,0 +1,6000 @@', 'first']);
	assert.equal(files[1].what, 'binary');
	assert.equal(files[2].name, 'a b/report');
	assert.equal(files[2].lines[1].text, 'second');
	assert.equal(partial(files[2]), false);
	assert.match(JSON.stringify(lines(files[3])), /Only part/);
	assert.doesNotMatch(JSON.stringify(lines(files[3])), /No lines changed/);
});

test('file type changes keep both hunks and a single path', () => {
	const path = '目錄/"a".txt';
	const [file] = parse('diff --git a/f b/f\n@@ -1 +0,0 @@\n-old\ndiff --git a/f b/f\n@@ -0,0 +1 @@\n+new\n',
		[{ name: path, added: 1, removed: 1, shown: 6, truncated: false }]);
	assert.equal(file.name, path);
	assert.equal(file.what, 'type');
	assert.equal(file.removed, 1);
	assert.equal(file.added, 1);
	assert.equal(file.lines[3].text, 'new');
});

test('the row limit keeps exact counts and points to the right comparison', () => {
	const [file] = parse('diff --git a/x b/x\n@@ -0,0 +1,3500 @@\n' + '+changed\n'.repeat(3500));
	assert.equal(file.added, 3500);
	assert.equal(file.lines.length, 1500);
	assert.ok(partial(file));
	const command = 'aixlarity goal diff current --since earlier';
	assert.match(JSON.stringify(lines(file, command).find(Boolean)), new RegExp(command));
});

test('an executable bit change stays visible with no text edit', () => {
	for (const [before, after, message] of [
		['100644', '100755', 'Made executable'],
		['100755', '100644', 'Removed execute permission'],
	]) {
		const diff = `diff --git a/test b/test\nold mode ${before}\nnew mode ${after}\n`;
		const [file] = parse(diff, [{ name: 'test', shown: 3, added: 0, removed: 0, truncated: false }]);
		assert.match(JSON.stringify(headline(file)), new RegExp(message));
		assert.match(JSON.stringify(lines(file)), new RegExp(`${before} → ${after}`));
		assert.doesNotMatch(JSON.stringify(lines(file)), /No lines changed/);
	}
});
