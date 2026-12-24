import unittest

from toolbox.spans import gaps, merge, subtract


class Spans(unittest.TestCase):
    def test_merging(self):
        self.assertEqual(merge([(5, 7), (1, 3), (3, 4), (6, 9)]), [(1, 4), (5, 9)])
        self.assertEqual(merge([(1, 10), (2, 3)]), [(1, 10)])
        self.assertEqual(merge([(4, 4)]), [])
        self.assertEqual(merge([(1, 2), (2, 2), (3, 4)]), [(1, 2), (3, 4)])
        self.assertEqual(merge([]), [])

    def test_subtracting(self):
        self.assertEqual(subtract([(0, 10)], [(2, 4)]), [(0, 2), (4, 10)])
        self.assertEqual(subtract([(0, 10)], [(4, 4)]), [(0, 10)])
        self.assertEqual(subtract([(0, 10)], [(-5, 20)]), [])
        self.assertEqual(subtract([(0, 3), (5, 8)], [(2, 6), (7, 8)]), [(0, 2), (6, 7)])
        self.assertEqual(subtract([(0, 3), (3, 6)], []), [(0, 6)])

    def test_against_plain_sets(self):
        import random

        chance = random.Random(4)
        points = lambda spans: {n for start, end in spans for n in range(start, end)}
        for _ in range(300):
            a, b = ([tuple(sorted((chance.randrange(30), chance.randrange(30)))) for _ in range(5)] for _ in "ab")
            left = subtract(a, b)
            self.assertEqual(points(left), points(a) - points(b))
            self.assertEqual(points(gaps(a, 5, 25)), set(range(5, 25)) - points(a))
            for one, two in zip(left, left[1:]):
                self.assertLess(one[1], two[0])

    def test_gaps(self):
        self.assertEqual(gaps([(2, 4), (6, 20)], 0, 10), [(0, 2), (4, 6)])
        self.assertEqual(gaps([], 3, 3), [])

    def test_what_is_refused(self):
        for broken in (lambda: merge([(3, 1)]), lambda: subtract([], [(3, 1)]), lambda: gaps([], 3, 1), lambda: subtract([(2, 1)], [])):
            with self.assertRaises(ValueError):
                broken()
