import time
import unittest

from toolbox.spelling import closest, distance


class Spelling(unittest.TestCase):
    def test_distances(self):
        for a, b, far in [
            ("", "", 0), ("", "abc", 3), ("kitten", "sitting", 3), ("ab", "ba", 1), ("ca", "abc", 3), ("abcd", "badc", 2), ("Ab", "ab", 1),
            ("flaw", "lawn", 2),
        ]:
            self.assertEqual(distance(a, b), far, (a, b))
            self.assertEqual(distance(b, a), far, (b, a))

    def test_closest(self):
        known = ["commit", "comment", "Command", "checkout", "comment"]
        self.assertEqual(closest("comit", known), ["commit"])
        self.assertEqual(closest("commant", known), ["comment", "Command"])
        self.assertEqual(closest("command", known), ["Command"])
        self.assertEqual(closest("xyz", known), [])
        self.assertEqual(closest("chekcotu", known, 1), [])
        self.assertEqual(closest("chekcotu", known), ["checkout"])
        self.assertEqual(closest("Set", ["set", "Set", "SET"]), ["Set"])
        self.assertEqual(closest("sEt", ["set", "Set"]), ["set", "Set"])
        self.assertEqual(closest("a", []), [])

    def test_it_is_fast(self):
        known = [f"{n:x}".zfill(12) for n in range(10**6, 10**6 + 5000)]
        begin = time.monotonic()
        closest("0000000f42ff", known)
        self.assertLess(time.monotonic() - begin, 6)

    def test_what_is_refused(self):
        with self.assertRaises(ValueError):
            closest("a", ["b"], -1)
