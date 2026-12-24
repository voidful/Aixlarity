import unittest

from toolbox.bowling import score


class Bowling(unittest.TestCase):
    def test_games(self):
        for throws, points in [
            ([10] * 12, 300), ([0] * 20, 0), ([5] * 21, 150), ([9, 0] * 10, 90), ([10, 3, 4] + [0] * 16, 24),
            ([6, 4, 5, 0] + [0] * 16, 20), ([0] * 18 + [10, 10, 10], 30), ([0] * 18 + [10, 3, 7], 20), ([0] * 18 + [3, 7, 10], 20),
            ([0, 10, 5, 0] + [0] * 16, 20), ([0] * 18 + [10, 10, 3], 23),
            ([10, 7, 3, 9, 0, 10, 0, 8, 8, 2, 0, 6, 10, 10, 10, 8, 1], 167),
        ]:
            self.assertEqual(score(throws), points, throws)

    def test_what_is_refused(self):
        for throws in (
            [], [0] * 19, [0] * 21, [11] + [0] * 18, [-1] + [0] * 19, [6, 5] + [0] * 18, [10] * 11, [10] * 13,
            [0] * 18 + [5, 5], [0] * 18 + [10, 6, 5], [0] * 18 + [10], [0] * 18 + [3, 4, 5],
        ):
            with self.assertRaises(ValueError, msg=throws):
                score(throws)
