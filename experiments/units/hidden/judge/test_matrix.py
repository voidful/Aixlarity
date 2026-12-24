import unittest
from fractions import Fraction

from toolbox.matrix import determinant, inverse, multiply, transpose


class Matrix(unittest.TestCase):
    def test_products(self):
        self.assertEqual(multiply([[1, 2], [3, 4]], [[5], [6]]), [[17], [39]])
        self.assertEqual(multiply([[1, 2, 3]], [[1], [2], [3]]), [[14]])
        self.assertEqual(transpose([[1, 2, 3], [4, 5, 6]]), [[1, 4], [2, 5], [3, 6]])

    def test_determinants(self):
        for a, result in [
            ([[5]], 5), ([[1, 2], [3, 4]], -2), ([[0, 1], [1, 0]], -1), ([[1, 2], [2, 4]], 0),
            ([[2, 0, 1], [1, 3, 2], [1, 1, 1]], 0), ([[0, 2, 1], [1, 0, 3], [2, 1, 0]], 13),
            ([[10**20, 1], [1, 1]], 10**20 - 1), ([[Fraction(1, 2), 0], [0, Fraction(2, 3)]], Fraction(1, 3)),
        ]:
            self.assertEqual(determinant(a), result, a)
            self.assertIsInstance(determinant(a), Fraction)

    def test_inverses(self):
        a = [[0, 2, 1], [1, 0, 3], [2, 1, 0]]
        before = [row[:] for row in a]
        self.assertEqual(multiply(a, inverse(a)), [[1, 0, 0], [0, 1, 0], [0, 0, 1]])
        self.assertEqual(a, before)
        self.assertEqual(inverse([[2, 0], [0, 4]]), [[Fraction(1, 2), 0], [0, Fraction(1, 4)]])

    def test_what_is_refused(self):
        for call in (
            lambda: multiply([[1, 2]], [[1, 2]]), lambda: transpose([[1, 2], [3]]), lambda: transpose([]),
            lambda: transpose([[]]), lambda: determinant([[1, 2]]), lambda: inverse([[1, 2], [2, 4]]),
            lambda: inverse([[1, 2, 3], [4, 5, 6]]), lambda: multiply([], [[1]]),
        ):
            with self.assertRaises(ValueError):
                call()
