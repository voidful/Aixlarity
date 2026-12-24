import unittest

from toolbox.globs import matches


class Globs(unittest.TestCase):
    def both(self, pattern, yes, no):
        for path in yes:
            self.assertTrue(matches(pattern, path), (pattern, path))
        for path in no:
            self.assertFalse(matches(pattern, path), (pattern, path))

    def test_within_a_part(self):
        self.both("*.py", ["x.py", ".py"], ["a/x.py", "x.pyc", "xpy", "x.PY"])
        self.both("a?c", ["abc", "a.c"], ["ac", "a/c", "abbc"])
        self.both("a**b", ["ab", "axxb"], ["a/b", "ax/xb"])
        self.both("(a+b).txt", ["(a+b).txt"], ["aab.txt", "a+b.txt"])
        self.both("*", ["a", "a b"], ["a/b"])

    def test_sets(self):
        self.both("[abc]", ["a", "c"], ["d", "ab", "A"])
        self.both("x[a-c0-9]", ["xb", "x7"], ["xd", "x-"])
        self.both("[!ab]", ["c", "!"], ["a", "b", "/", ""])
        self.both("a[!x]b", ["a-b"], ["a/b", "axb"])
        self.both("a[b", ["a[b"], ["ab"])
        self.both("[^a]", ["^", "a"], ["b"])
        self.both("*[", ["x[", "["], ["x"])

    def test_many_parts(self):
        self.both("src/**/x.py", ["src/x.py", "src/a/x.py", "src/a/b/x.py"], ["x.py", "src/ax.py", "a/src/x.py"])
        self.both("**", ["a", "a/b/c", "x.py"], [])
        self.both("**/test", ["test", "a/test", "a/b/test"], ["atest", "test/a"])
        self.both("a/**", ["a/b", "a/b/c"], ["ab", "b/a"])
        self.both("a/**/b/**/c", ["a/b/c", "a/x/b/y/z/c"], ["a/c", "a/x/c"])
        self.both("**/*.py", ["x.py", "a/x.py"], ["a/x.txt"])
