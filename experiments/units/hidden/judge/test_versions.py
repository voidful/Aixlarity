import unittest

from toolbox.versions import compare, satisfies


class Versions(unittest.TestCase):
    def test_order(self):
        rising = [
            "0.0.1", "0.9.0", "0.10.0", "1.0.0-1", "1.0.0-2", "1.0.0-10", "1.0.0-alpha",
            "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11",
            "1.0.0-rc.1", "1.0.0", "1.0.1", "2.0.0",
        ]
        for i, a in enumerate(rising):
            for j, b in enumerate(rising):
                self.assertEqual(compare(a, b), (i > j) - (i < j), (a, b))
        self.assertEqual(compare("1.0.0+a", "1.0.0+b"), 0)
        self.assertEqual(compare("1.0.0-Z", "1.0.0-a"), -1)

    def test_what_is_no_version(self):
        for text in ("", "1", "1.2", "1.02.0", "1.0.0-a..b", "1.0.0-", "v1.0.0", "1.0.0-01", "1.2.3.4", "1.0.-1", "1.0.0 "):
            with self.assertRaises(ValueError, msg=text):
                compare(text, "1.0.0")

    def test_conditions(self):
        for wanted, yes, no in [
            (">=1.2.0 <2.0.0", ["1.2.0", "1.9.9", "2.0.0-beta"], ["1.1.9", "2.0.0", "1.2.0-a"]),
            ("1.2.3", ["1.2.3", "1.2.3+b"], ["1.2.4"]),
            ("=1.2.3", ["1.2.3"], ["1.2.3-a"]),
            (">1.0.0", ["1.0.1"], ["1.0.0"]),
            ("<=1.0.0", ["1.0.0", "1.0.0-a"], ["1.0.1"]),
            ("~1.2.3", ["1.2.3", "1.2.9"], ["1.3.0", "1.2.2"]),
            ("^1.2.3", ["1.2.3", "1.9.0", "2.0.0-beta"], ["2.0.0", "1.2.2"]),
            ("^0.2.3", ["0.2.9"], ["0.3.0", "0.2.2"]),
            ("^0.0.3", ["0.0.3"], ["0.0.4", "0.0.2"]),
        ]:
            for version in yes:
                self.assertTrue(satisfies(version, wanted), (version, wanted))
            for version in no:
                self.assertFalse(satisfies(version, wanted), (version, wanted))

    def test_what_is_no_condition(self):
        for wanted in ("", "  ", ">=1.2", "!1.0.0"):
            with self.assertRaises(ValueError, msg=wanted):
                satisfies("1.0.0", wanted)
