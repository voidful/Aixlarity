import unittest

from toolbox.life import format, parse, period, step

GLIDER = {(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)}


class Life(unittest.TestCase):
    def test_reading_and_drawing(self):
        self.assertEqual(parse(".#.\n..#\n###"), GLIDER)
        self.assertEqual(format(GLIDER), ".#.\n..#\n###")
        self.assertEqual(format({(-3, 5), (-1, 6)}), "#..\n..#")
        self.assertEqual((format(set()), parse("")), ("", set()))
        for text in ("x", "# #", "#\t"):
            with self.assertRaises(ValueError):
                parse(text)

    def test_steps(self):
        line = {(0, 0), (1, 0), (2, 0)}
        self.assertEqual(step(line), {(1, -1), (1, 0), (1, 1)})
        self.assertEqual(line, {(0, 0), (1, 0), (2, 0)})
        self.assertEqual(step({(0, 0)}), set())
        block = {(0, 0), (0, 1), (1, 0), (1, 1)}
        self.assertEqual(step(block), block)

    def test_far_away(self):
        far = {(x + 10**6, y - 10**6) for x, y in GLIDER}
        cells = far
        for _ in range(4):
            cells = step(cells)
        self.assertEqual(cells, {(x + 1, y + 1) for x, y in far})

    def test_periods(self):
        self.assertEqual(period({(0, 0), (1, 0), (2, 0)}, 5), 2)
        self.assertEqual(period({(0, 0), (0, 1), (1, 0), (1, 1)}, 5), 1)
        self.assertIsNone(period(GLIDER, 20))
        self.assertIsNone(period({(0, 0), (1, 0), (2, 0)}, 1))
