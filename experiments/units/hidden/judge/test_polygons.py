import unittest
from fractions import Fraction

from toolbox.polygons import area, contains, is_convex

SQUARE = [(0, 0), (4, 0), (4, 4), (0, 4)]
ARROW = [(0, 0), (4, 0), (4, 4), (2, 1)]


class Polygons(unittest.TestCase):
    def test_areas(self):
        self.assertEqual(area(SQUARE), 16)
        self.assertEqual(area(SQUARE[::-1]), 16)
        self.assertEqual(area([(0, 0), (1, 0), (0, 1)]), Fraction(1, 2))
        self.assertEqual(area([(0, 0), (10**20, 0), (0, 10**20 + 1)]), Fraction(10**20 * (10**20 + 1), 2))

    def test_inside(self):
        for corners, point, result in [
            (SQUARE, (2, 2), True), (SQUARE, (0, 0), True), (SQUARE, (4, 2), True), (SQUARE, (5, 2), False), (SQUARE, (-1, 0), False),
            (SQUARE, (-1, 4), False), (SQUARE, (6, 4), False), (ARROW, (1, 1), False), (ARROW, (3, 1), True), (ARROW, (2, 1), True),
            ([(0, 0), (2, 2), (4, 0), (4, 4), (0, 4)], (1, 2), True), ([(0, 0), (2, 2), (4, 0), (4, 4), (0, 4)], (2, 1), False),
            ([(0, 0), (3 * 10**17, 10**17), (0, 10**17)], (3, 1), True), ([(0, 0), (3 * 10**17, 10**17), (0, 10**17)], (4, 1), False),
        ]:
            self.assertEqual(contains(corners, point), result, (corners, point))
            self.assertEqual(contains(corners[::-1], point), result, (corners, point))

    def test_convex(self):
        self.assertTrue(is_convex(SQUARE))
        self.assertTrue(is_convex([(0, 0), (2, 0), (4, 0), (4, 4)]))
        self.assertFalse(is_convex(ARROW))
        self.assertFalse(is_convex(ARROW[::-1]))

    def test_what_is_refused(self):
        for call in (lambda: area([(0, 0), (1, 1)]), lambda: contains([], (0, 0)), lambda: is_convex([(0, 0), (1, 1), (2, 2)]), lambda: is_convex([(0, 0)])):
            with self.assertRaises(ValueError):
                call()
