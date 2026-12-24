import unittest

from toolbox.roman import from_roman, to_roman


class Roman(unittest.TestCase):
    def test_there_and_back(self):
        for number in range(1, 4000):
            self.assertEqual(from_roman(to_roman(number)), number)

    def test_known_ones(self):
        for number, text in [(4, "IV"), (1994, "MCMXCIV"), (2026, "MMXXVI"), (3999, "MMMCMXCIX")]:
            self.assertEqual(to_roman(number), text)
        self.assertEqual(from_roman("mcmxciv"), 1994)

    def test_what_is_refused(self):
        for number in (0, -1, 4000):
            with self.assertRaises(ValueError):
                to_roman(number)
        for text in ("", "IIII", "IC", "VX", "IVI", "MMMM", "VV", "IXC", "A", "X X", "XIIV"):
            with self.assertRaises(ValueError, msg=text):
                from_roman(text)
