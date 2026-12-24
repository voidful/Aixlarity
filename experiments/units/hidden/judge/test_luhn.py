import unittest

from toolbox.luhn import check_digit, is_valid


class Luhn(unittest.TestCase):
    def test_known_ones(self):
        self.assertEqual(check_digit("7992739871"), 3)
        self.assertEqual(check_digit("4111-1111 1111-111"), 1)
        self.assertEqual(check_digit("0"), 0)
        for text, good in [("79927398713", True), ("79927398710", False), ("4111 1111 1111 1111", True), ("00", True), ("91", True)]:
            self.assertEqual(is_valid(text), good, text)

    def test_every_other_last_digit_is_wrong(self):
        for number in range(1000, 1200):
            good = [d for d in range(10) if is_valid(f"{number}{d}")]
            self.assertEqual(good, [check_digit(str(number))])

    def test_what_is_refused(self):
        for text in ("", " -", "12a4", "1.5", "\u0661\u0662", "\u00b2"):
            with self.assertRaises(ValueError, msg=text):
                check_digit(text)
        for text in ("", "7", " 7-", "12x"):
            with self.assertRaises(ValueError, msg=text):
                is_valid(text)
