import unittest

import random
import time

from toolbox.changes import apply, diff, undo


def in_order(changes):
    signs = "".join(sign for sign, _ in changes)
    return "+-" not in signs


class Changes(unittest.TestCase):
    def test_known_ones(self):
        self.assertEqual(diff(["a", "b", "c"], ["a", "x", "c"]), [(" ", "a"), ("-", "b"), ("+", "x"), (" ", "c")])
        self.assertEqual(diff([], ["a"]), [("+", "a")])
        self.assertEqual(diff(["a"], []), [("-", "a")])
        self.assertEqual(diff([], []), [])

    def test_there_and_back(self):
        chance = random.Random(7)
        for _ in range(200):
            old, new = ([chance.choice("abcd") for _ in range(chance.randrange(9))] for _ in "ab")
            changes = diff(old, new)
            self.assertTrue(in_order(changes), changes)
            self.assertEqual(apply(old, changes), new)
            back = undo(changes)
            self.assertTrue(in_order(back), back)
            self.assertEqual(apply(new, back), old)

    def test_as_few_as_possible(self):
        for old, new, count in [("abcabba", "cbabac", 5), ("kitten", "sitting", 5), ("abc", "bcd", 2), ("xaxbx", "ab", 3)]:
            changes = diff(list(old), list(new))
            self.assertEqual(sum(sign != " " for sign, _ in changes), count, (old, new))

    def test_what_does_not_fit(self):
        for old, changes in [(["a"], [(" ", "b")]), (["a"], [("-", "b")]), (["a", "b"], [(" ", "a")]), ([], [("-", "a")])]:
            with self.assertRaises(ValueError):
                apply(old, changes)

    def test_long_lists(self):
        old = [f"line {i % 50}" for i in range(400)]
        new = [f"line {i % 47}" for i in range(400)]
        begin = time.process_time()
        self.assertEqual(apply(old, diff(old, new)), new)
        self.assertLess(time.process_time() - begin, 2)
