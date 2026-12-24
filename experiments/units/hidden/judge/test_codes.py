import unittest

from toolbox.codes import decode, encode


class Codes(unittest.TestCase):
    def test_known_ones(self):
        for number, code in [(0, "00"), (1234, "16JD"), (32, "10*"), (36, "14U"), (35, "13="), (34, "12$"), (33, "11~"), (31, "ZZ")]:
            self.assertEqual(encode(number), code)
            self.assertEqual(decode(code), number)

    def test_there_and_back(self):
        for number in list(range(3000)) + [10**k + k for k in range(4, 40)]:
            self.assertEqual(decode(encode(number)), number)

    def test_what_people_write(self):
        self.assertEqual(decode("1-6j-d"), 1234)
        self.assertEqual(decode("i6JD"), 1234)
        self.assertEqual(decode("L6jd"), 1234)
        self.assertEqual(decode("oO"), 0)
        self.assertEqual(decode("14u"), 36)
        self.assertEqual(decode("0016JD"), 1234)

    def test_what_is_refused(self):
        for text in ("16JE", "", "0", "D", "1U4", "16 JD", "1*0", "-", "61JD", "Ä0"):
            with self.assertRaises(ValueError, msg=text):
                decode(text)
        with self.assertRaises(ValueError):
            encode(-1)
