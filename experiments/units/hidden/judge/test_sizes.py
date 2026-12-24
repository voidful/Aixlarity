import unittest

from toolbox.sizes import format, parse


class Sizes(unittest.TestCase):
    def test_reading(self):
        for text, size in [
            ("1.5 MiB", 1572864), ("1.5MB", 1500000), ("10", 10), ("0 b", 0), ("1 kb", 1000), ("1 KIB", 1024),
            ("2.50 kB", 2500), ("1 TiB", 1024**4), ("3tb", 3 * 10**12), ("0.5 KiB", 512), ("9007199254740993 B", 9007199254740993),
            ("0.1 GB", 10**8), ("4.35 kB", 4350),
        ]:
            self.assertEqual(parse(text), size, text)

    def test_writing(self):
        for size, text in [
            (0, "0 B"), (1023, "1023 B"), (1024, "1.0 KiB"), (1536, "1.5 KiB"), (2047, "1.9 KiB"),
            (1024**2 - 1, "1023.9 KiB"), (1024**2, "1.0 MiB"), (5 * 1024**4, "5.0 TiB"), (2048 * 1024**4, "2048.0 TiB"),
        ]:
            self.assertEqual(format(size), text)

    def test_what_is_refused(self):
        for text in ("", "MB", "-1 B", "1.5 B", "0.0001 kB", "1 XB", "1,5 MB", "1.5.2 MB", "1 M", "1 2 B", "1e3 B"):
            with self.assertRaises(ValueError, msg=text):
                parse(text)
        with self.assertRaises(ValueError):
            format(-1)
