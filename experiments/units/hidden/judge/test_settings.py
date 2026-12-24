import unittest

from toolbox.settings import parse


class Settings(unittest.TestCase):
    def test_sections(self):
        text = "a = 1\n# note\n[one]\nb=2 # not a note\n; note\n\n[ two ]\nc =\n[one]\nd = x = y\n"
        self.assertEqual(parse(text), {"": {"a": "1"}, "one": {"b": "2 # not a note", "d": "x = y"}, "two": {"c": ""}})
        self.assertEqual(parse(""), {})
        self.assertEqual(parse("[empty]"), {"empty": {}})

    def test_values(self):
        self.assertEqual(parse('a = "  x  "\nb = "\\"q\\" \\\\ \\n"'), {"": {"a": "  x  ", "b": '"q" \\ \n'}})
        self.assertEqual(parse("a = one\n  two\n\tthree\nb = 1"), {"": {"a": "one two three", "b": "1"}})
        self.assertEqual(parse("a = one\n  # note\nb = 1"), {"": {"a": "one", "b": "1"}})

    def test_what_is_refused(self):
        for text, line in [
            ("a = 1\nb", 2), ("= 1", 1), ("[]", 1), ("[ ]", 1), ("a = 1\n\na = 2", 3), ("[x]\na = 1\n[y]\n[x]\na = 1", 5),
            ('a = "x', 1), ('a = "x" y', 1), ('a = "\\t"', 1), ("  a = 1", 1), ("[x]\n  more", 2), ('a = "x"\n  more', 2),
        ]:
            with self.assertRaises(ValueError, msg=text) as caught:
                parse(text)
            self.assertTrue(str(caught.exception).startswith(f"line {line}: "), (text, str(caught.exception)))
