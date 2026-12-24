import unittest

from toolbox.outline import format, parse


class Outline(unittest.TestCase):
    def test_reading(self):
        self.assertEqual(parse("a\n  b\nc"), [("a", [("b", [])]), ("c", [])])
        self.assertEqual(parse("a\n  b\n    c\n  d\ne"), [("a", [("b", [("c", [])]), ("d", [])]), ("e", [])])
        self.assertEqual(parse("a  \n\n   \n  b c \n"), [("a", [("b c", [])])])
        self.assertEqual(parse(""), [])

    def test_there_and_back(self):
        text = "one\n  two\n    three\n    four\n  five\nsix"
        self.assertEqual(format(parse(text)), text)
        self.assertEqual(format([]), "")

    def test_what_is_refused(self):
        for text in ("a\n b", "a\n    b", "  a", "a\n\tb", "a\n  b\n      c", "a\n   b"):
            with self.assertRaises(ValueError, msg=text):
                parse(text)
        for title in ("", " a", "a ", "a\nb"):
            with self.assertRaises(ValueError, msg=title):
                format([("x", [(title, [])])])
