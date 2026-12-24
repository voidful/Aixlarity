import unittest

from toolbox import durations


class Durations(unittest.TestCase):
    def test_reading(self):
        for text, seconds in [
            ("1h30m", 5400), (" 1h 30m ", 5400), ("90m", 5400), ("1w2d3h4m5s", 788645),
            ("-1m1s", -61), ("0s", 0), ("0h0m", 0), ("36h", 129600), ("2w 1s", 1209601),
        ]:
            self.assertEqual(durations.parse(text), seconds, text)

    def test_writing(self):
        for seconds, text in [
            (5400, "1h30m"), (0, "0s"), (-61, "-1m1s"), (788645, "1w2d3h4m5s"), (604800, "1w"),
            (86399, "23h59m59s"), (1209601, "2w1s"),
        ]:
            self.assertEqual(durations.format(seconds), text)
        for seconds in range(-100000, 1000000, 7919):
            self.assertEqual(durations.parse(durations.format(seconds)), seconds)

    def test_what_is_refused(self):
        for text in ("", " ", "-", "5", "h", "30m1h", "1m1m", "1 h", "1h-30m", "1.5h", "1x", "+1h", "1H"):
            with self.assertRaises(ValueError, msg=text):
                durations.parse(text)
