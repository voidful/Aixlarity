import unittest

from toolbox.shares import share


class Shares(unittest.TestCase):
    def test_known_ones(self):
        for amount, weights, parts in [
            (100, [1, 1, 1], [34, 33, 33]), (100, [1, 2, 3], [17, 33, 50]), (5, [3, 7], [2, 3]),
            (10, [0, 1, 0], [0, 10, 0]), (1, [1, 1], [1, 0]), (0, [1, 2], [0, 0]), (7, [2, 2, 3], [2, 2, 3]),
            (101, [1, 2, 3], [17, 34, 50]), (3, [5, 0, 5], [2, 0, 1]), (-100, [1, 1, 1], [-34, -33, -33]),
        ]:
            self.assertEqual(share(amount, weights), parts, (amount, weights))

    def test_nothing_is_lost(self):
        for amount in range(-50, 200, 7):
            for weights in ([1, 1, 1], [3, 5, 11], [1, 0, 1000], [7]):
                parts = share(amount, weights)
                self.assertEqual(sum(parts), amount)
                self.assertEqual(parts, [-part for part in share(-amount, weights)])

    def test_large_ones_are_exact(self):
        amount = 10**30 + 1
        self.assertEqual(share(amount, [1, 1]), [amount // 2 + 1, amount // 2])
        self.assertEqual(share(3 * 10**20, [10**20, 2 * 10**20]), [10**20, 2 * 10**20])

    def test_what_is_refused(self):
        for weights in ([], [0, 0], [1, -1], [3, -1]):
            with self.assertRaises(ValueError):
                share(10, weights)
