import time
import unittest
from fractions import Fraction as F

from toolbox.dice import at_least, chances


class Dice(unittest.TestCase):
    def test_known_ones(self):
        self.assertEqual(chances("d2"), {1: F(1, 2), 2: F(1, 2)})
        self.assertEqual(chances("2d2+1"), {3: F(1, 4), 4: F(1, 2), 5: F(1, 4)})
        self.assertEqual(chances("d2 - d2"), {-1: F(1, 4), 0: F(1, 2), 1: F(1, 4)})
        self.assertEqual(chances("7"), {7: 1})
        self.assertEqual(chances("-d2+3"), {1: F(1, 2), 2: F(1, 2)})
        self.assertEqual(chances("2d2k1"), {1: F(1, 4), 2: F(3, 4)})
        self.assertEqual(chances("2d2l1"), {1: F(3, 4), 2: F(1, 4)})
        self.assertEqual(chances("4d6k3")[18], F(21, 1296))
        self.assertEqual(chances("3d6k3"), chances("3d6"))

    def test_order_and_sum(self):
        found = chances("2d4 - d6 + 1")
        self.assertEqual(list(found), list(range(-3, 9)))
        self.assertEqual(sum(found.values()), 1)

    def test_at_least(self):
        self.assertEqual(at_least("2d6", 10), F(1, 6))
        self.assertEqual(at_least("d6", 1), 1)
        self.assertEqual(at_least("d6", 7), 0)

    def test_it_is_fast(self):
        begin = time.monotonic()
        self.assertEqual(chances("10d10")[10], F(1, 10**10))
        self.assertEqual(sum(chances("6d6k3").values()), 1)
        self.assertLess(time.monotonic() - begin, 4)

    def test_what_is_refused(self):
        for text in ("", "d", "0d6", "101d6", "d0", "d101", "3d6k0", "3d6k4", "2d6+", "2d6 3", "+ +1", "x", "3d6k", "1.5"):
            with self.assertRaises(ValueError, msg=text):
                chances(text)
