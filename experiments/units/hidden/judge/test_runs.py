import unittest

from toolbox.runs import pack, unpack


class Runs(unittest.TestCase):
    def test_known_ones(self):
        for text, short in [
            ("aaabcc", "3abcc"), ("7", "\\7"), ("7777", "4\\7"), ("", ""), ("77", "\\7\\7"), ("\\", "\\\\"),
            ("\\\\\\", "3\\\\"), ("a" * 12 + "1", "12a\\1"), ("   ", "3 "), ("\n\n\n", "3\n"),
        ]:
            self.assertEqual(pack(text), short, text)
            self.assertEqual(unpack(short), text, short)

    def test_there_and_back(self):
        for number in range(3000):
            text = "".join("a1\\\n"[number // 4**place % 4] for place in range(6))
            self.assertEqual(unpack(pack(text)), text)

    def test_what_is_refused(self):
        for short in ("3", "a3", "\\", "a\\", "2a", "1a", "0a", "03a", "\\a", "3\\a", "3\\"):
            with self.assertRaises(ValueError, msg=short):
                unpack(short)
