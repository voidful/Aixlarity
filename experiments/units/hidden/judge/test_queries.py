import unittest

from toolbox.queries import format, parse, with_value


class Queries(unittest.TestCase):
    def test_reading(self):
        for text, pairs in [
            ("a=1&b=2", [("a", "1"), ("b", "2")]), ("a=1&a=2", [("a", "1"), ("a", "2")]), ("a", [("a", "")]),
            ("a=b=c", [("a", "b=c")]), ("&&a=1&", [("a", "1")]), ("", []), ("caf%C3%A9=a+b%2Bc", [("caf\u00e9", "a b+c")]),
            ("=x", [("", "x")]), ("a=%26%3d", [("a", "&=")]),
        ]:
            self.assertEqual(parse(text), pairs, text)

    def test_writing(self):
        self.assertEqual(format([("a b", "c&d"), ("\u00e9", ""), ("x", "-_.~*")]), "a+b=c%26d&%C3%A9=&x=-_.~%2A")
        self.assertEqual(format([]), "")
        pairs = [("a+b", "100%"), ("\u4e2d", "= &")]
        self.assertEqual(parse(format(pairs)), pairs)

    def test_replacing(self):
        for text, name, value, result in [
            ("a=1&b=2&a=3", "a", "9", "a=9&b=2"), ("a=1", "b", "x y", "a=1&b=x+y"), ("a=1&b=2&a=3", "a", None, "b=2"),
            ("", "a", "1", "a=1"), ("a=1", "z", None, "a=1"),
        ]:
            self.assertEqual(with_value(text, name, value), result)

    def test_what_is_refused(self):
        for text in ("a=%", "a=%4", "a=%zz", "a=%FF", "%C3=1"):
            with self.assertRaises(ValueError, msg=text):
                parse(text)
