import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parse } from '../diff.js';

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
