import unittest

from toolbox.colors import contrast, format, parse, readable


class Colors(unittest.TestCase):
    def test_reading(self):
        for text, color in [
            ("#1e90ff", (30, 144, 255)), ("#FFF", (255, 255, 255)), ("#1aF", (17, 170, 255)),
            ("rgb(30, 144, 255)", (30, 144, 255)), (" RGB( 0,0 ,0 ) ", (0, 0, 0)),
        ]:
            self.assertEqual(tuple(parse(text)), color, text)

    def test_writing(self):
        self.assertEqual(format((30, 144, 255)), "#1e90ff")
        self.assertEqual(format((0, 0, 9)), "#000009")

    def test_contrast(self):
        self.assertAlmostEqual(contrast((0, 0, 0), (255, 255, 255)), 21)
        self.assertAlmostEqual(contrast((255, 255, 255), (118, 118, 118)), 4.542, places=3)
        self.assertAlmostEqual(contrast((9, 9, 9), (9, 9, 9)), 1)
        self.assertEqual(tuple(readable((255, 255, 0))), (0, 0, 0))
        self.assertEqual(tuple(readable((0, 0, 128))), (255, 255, 255))

    def test_what_is_refused(self):
        for text in ("", "#12", "#12345", "#ggg", "1e90ff", "rgb(1,2)", "rgb(1,2,256)", "rgb(1,2,-3)", "rgb(1,2,3,4)", "red"):
            with self.assertRaises(ValueError, msg=text):
                parse(text)
        for color in ((256, 0, 0), (0, -1, 0)):
            with self.assertRaises(ValueError):
                format(color)
