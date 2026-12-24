import unittest
from fractions import Fraction

from toolbox.stats import mean, median, modes, quantile, spread


class Stats(unittest.TestCase):
    def test_middles(self):
        self.assertEqual(mean([1, 2]), Fraction(3, 2))
        self.assertEqual(mean([10**20, 1, 1]), Fraction(10**20 + 2, 3))
        self.assertEqual(median([3, 1, 2]), 2)
        self.assertEqual(median([4, 1, 2, 3]), Fraction(5, 2))
        self.assertEqual(median([7]), 7)

    def test_quantiles(self):
        values = [4, 1, 3, 2]
        for q, result in [(0, 1), (1, 4), ("0.25", Fraction(7, 4)), (Fraction(1, 3), 2), ("0.1", Fraction(13, 10))]:
            self.assertEqual(quantile(values, q), result, q)
        self.assertEqual(values, [4, 1, 3, 2])
        self.assertEqual(quantile([5], "0.7"), 5)

    def test_modes_and_spread(self):
        self.assertEqual(modes([3, 1, 3, 1, 2]), [1, 3])
        self.assertEqual(modes([2, 1]), [1, 2])
        self.assertEqual(spread([1, 2, 3, 4]), Fraction(5, 4))
        self.assertEqual(spread([5, 5]), 0)
        self.assertEqual(spread([Fraction(1, 2), Fraction(3, 2)]), Fraction(1, 4))

    def test_what_is_refused(self):
        for function in (mean, median, modes, spread):
            with self.assertRaises(ValueError):
                function([])
        for values, q in [([], 0), ([1], 2), ([1], "-0.1"), ([1, 2], Fraction(5, 4))]:
            with self.assertRaises(ValueError):
                quantile(values, q)
