import unittest

from toolbox.csvline import join, split


class Csv(unittest.TestCase):
    def test_reading(self):
        for line, fields in [
            ("a,b", ["a", "b"]), ("", [""]), (",", ["", ""]), ("a, b ", ["a", " b "]),
            ('"a,b",c', ["a,b", "c"]), ('"say ""hi"""', ['say "hi"']), ('""', [""]), ('a,""', ["a", ""]),
            ('"a\nb",', ["a\nb", ""]), ('""""', ['"']), ('"",""', ["", ""]),
        ]:
            self.assertEqual(split(line), fields, line)

    def test_writing(self):
        for fields, line in [
            (["a", "b"], "a,b"), ([""], ""), (["a b", ""], "a b,"), (["a,b"], '"a,b"'),
            (['"'], '""""'), ([" a", "b "], '" a","b "'), (["a\rb", "c\n"], '"a\rb","c\n"'),
        ]:
            self.assertEqual(join(fields), line)

    def test_there_and_back(self):
        parts = ["", " ", "a", '"', ",", "\n", 'x"y,z', '""', " a ", "\r\n"]
        for one in parts:
            for two in parts:
                self.assertEqual(split(join([one, two])), [one, two])
            self.assertEqual(split(join([one])), [one])

    def test_what_is_refused(self):
        for line in ('"a', '"a"b', 'a"b', 'a""', '"', '"a" ,b', ' "a"', 'x,"y'):
            with self.assertRaises(ValueError, msg=line):
                split(line)
        with self.assertRaises(ValueError):
            join([])
