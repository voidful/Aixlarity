import unittest
from fractions import Fraction as F

from toolbox.bins import borders, count, step


class Bins(unittest.TestCase):
    def test_steps(self):
        for low, high, most, size in [
            (3, 97, 5, 20), (0, 100, 5, 20), (0, 100, 4, 50), (0, 1, 10, F(1, 10)), (0, 1, 2, F(1, 2)), (-7, 7, 4, 5),
            (0, 10**6, 10, 10**5), (F(1, 1000), F(9, 1000), 5, F(1, 500)), (19, 21, 2, 1), (99, 101, 2, 1), (9, 21, 2, 20),
        ]:
            self.assertEqual(step(low, high, most), size, (low, high, most))

    def test_borders(self):
        self.assertEqual(borders(3, 97, 5), [0, 20, 40, 60, 80, 100])
        self.assertEqual(borders(-7, 7, 4), [-10, -5, 0, 5, 10])
        self.assertEqual(borders(0, 1, 2), [0, F(1, 2), 1])

    def test_counting(self):
        self.assertEqual(count([0, 5, 10, 19, 20], [0, 10, 20]), [2, 3])
        self.assertEqual(count([], [0, 1, 2]), [0, 0])
        self.assertEqual(count([F(1, 2)], [0, F(1, 2), 1]), [0, 1])

    def test_what_is_refused(self):
        for call in (
            lambda: step(1, 1, 5), lambda: borders(2, 1, 5), lambda: step(0, 1, 1), lambda: count([3], [0, 2]),
            lambda: count([-1], [0, 2]), lambda: count([], [0]),
        ):
            with self.assertRaises(ValueError):
                call()
