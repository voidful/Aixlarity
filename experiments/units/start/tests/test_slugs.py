import unittest

from toolbox.slugs import slug


class Slugs(unittest.TestCase):
    def test_words_are_joined(self):
        self.assertEqual(slug("Hello, World!"), "hello-world")

    def test_nothing_left(self):
        with self.assertRaises(ValueError):
            slug("?!")


if __name__ == "__main__":
    unittest.main()
