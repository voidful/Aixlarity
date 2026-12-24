import unittest

from toolbox.pages import format, parse


class Pages(unittest.TestCase):
    def test_reading(self):
        for text, last, pages in [
            ("1-3, 7, 10-", 12, [1, 2, 3, 7, 10, 11, 12]), ("-3", 9, [1, 2, 3]), ("5,2,5,1-2", 9, [1, 2, 5]),
            ("4-4", 4, [4]), (" 1 - 2 ", 2, [1, 2]), ("9-", 9, [9]),
        ]:
            self.assertEqual(parse(text, last), pages, text)

    def test_writing(self):
        for pages, text in [
            ([1, 2, 3, 7, 8], "1-3,7,8"), ([], ""), ([5], "5"), ([3, 1, 2, 2], "1-3"),
            ([1, 2, 4, 5, 6, 7, 9], "1,2,4-7,9"),
        ]:
            self.assertEqual(format(pages), text)

    def test_what_is_refused(self):
        for text in ("", "1,", ",1", "1,,2", "-", "0", "0-3", "11", "3-11", "5-3", "11-", "a", "1-2-3", "1.5", "--3"):
            with self.assertRaises(ValueError, msg=text):
                parse(text, 10)
