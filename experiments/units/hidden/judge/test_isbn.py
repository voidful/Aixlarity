import unittest

from toolbox.isbn import is_valid, to_10, to_13


class Isbn(unittest.TestCase):
    def test_valid_ones(self):
        for text, good in [
            ("0-306-40615-2", True), ("9780306406157", True), ("978 0 306 40615 7", True), ("0-306-40615-3", False),
            ("080442957X", True), ("080442957x", True), ("08044295X7", False), ("9780306406158", False),
            ("9770306406150", False), ("", False), ("123", False), ("97803064061X7", False), ("abcdefghij", False),
        ]:
            self.assertEqual(is_valid(text), good, text)

    def test_the_other_kind(self):
        self.assertEqual(to_13("0-306-40615-2"), "9780306406157")
        self.assertEqual(to_13("978-0-306-40615-7"), "9780306406157")
        self.assertEqual(to_10("9780306406157"), "0306406152")
        self.assertEqual(to_10("0-8044-2957-x"), "080442957X")
        self.assertEqual(to_10(to_13("080442957X")), "080442957X")

    def test_what_is_refused(self):
        long = next(f"979103430497{d}" for d in range(10) if is_valid(f"979103430497{d}"))
        self.assertEqual(to_13(long), long)
        with self.assertRaises(ValueError):
            to_10(long)
        for text in ("", "0306406153", "9780306406158", "x"):
            with self.assertRaises(ValueError):
                to_13(text)
            with self.assertRaises(ValueError):
                to_10(text)
