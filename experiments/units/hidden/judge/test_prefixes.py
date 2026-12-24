import unittest

from toolbox.prefixes import codes, decode, encode, lengths


class Prefixes(unittest.TestCase):
    def test_lengths_are_the_best(self):
        for counts, cost in [
            ({"a": 5, "b": 2, "c": 1, "d": 1}, 15), ({"a": 1, "b": 1, "c": 1, "d": 1}, 8), ({"a": 45, "b": 13, "c": 12, "d": 16, "e": 9, "f": 5}, 224),
            ({"a": 1, "b": 1}, 2),
        ]:
            found = lengths(counts)
            self.assertEqual(sum(counts[c] * found[c] for c in counts), cost)
            self.assertLessEqual(sum(2.0 ** -n for n in found.values()), 1)
        self.assertEqual(lengths({"x": 9}), {"x": 1})
        self.assertEqual(lengths({}), {})

    def test_canonical_codes(self):
        self.assertEqual(codes({"b": 1, "a": 2, "d": 3, "c": 3}), {"b": "0", "a": "10", "c": "110", "d": "111"})
        self.assertEqual(codes({"x": 1}), {"x": "0"})
        self.assertEqual(codes({}), {})

    def test_there_and_back(self):
        text = "how much wood would a woodchuck chuck"
        table = codes(lengths({c: text.count(c) for c in text}))
        self.assertEqual(decode(encode(text, table), table), text)
        self.assertEqual(encode("abc", {"a": "0", "b": "10", "c": "11"}), "01011")
        self.assertEqual(decode("", {"a": "0"}), "")

    def test_what_is_refused(self):
        table = {"a": "00", "b": "01", "c": "10"}
        for call in (
            lambda: lengths({"a": 0, "b": 2}), lambda: codes({"a": 1, "b": 1, "c": 1}), lambda: encode("ax", table),
            lambda: decode("0", table), lambda: decode("0011", table), lambda: codes({"a": 1, "b": 2, "c": 2, "d": 2}),
        ):
            with self.assertRaises(ValueError):
                call()
