import unittest

from toolbox.paragraphs import fill, justify

TEXT = "The quick  brown fox\njumps over the lazy dog."


class Paragraphs(unittest.TestCase):
    def test_filling(self):
        self.assertEqual(fill(TEXT, 10), ["The quick", "brown fox", "jumps over", "the lazy", "dog."])
        self.assertEqual(fill("a bb ccc", 4), ["a bb", "ccc"])
        self.assertEqual(fill("a incomprehensible b", 5), ["a", "incomprehensible", "b"])
        self.assertEqual(fill(" \n ", 5), [])

    def test_stretching(self):
        self.assertEqual(justify(TEXT, 10), ["The  quick", "brown  fox", "jumps over", "the   lazy", "dog."])
        self.assertEqual(justify("a b c d e", 6), ["a  b c", "d e"])
        self.assertEqual(justify("aa bb cc dddddddddd ee", 11), ["aa   bb  cc", "dddddddddd", "ee"])
        self.assertEqual(justify("one", 10), ["one"])
        self.assertEqual(justify("", 10), [])

    def test_every_width(self):
        text = "Many agents work on one project and nobody waits for more than a moment " * 5
        for width in range(9, 80):
            lines = justify(text, width)
            self.assertEqual(" ".join(lines).split(), text.split())
            for line in lines[:-1]:
                if " " in line:
                    self.assertEqual(len(line), width)
                self.assertFalse(line.endswith(" "))

    def test_what_is_refused(self):
        for broken in (fill, justify):
            with self.assertRaises(ValueError):
                broken("a", 0)
