import unittest

from toolbox.cache import Cache


class Values(unittest.TestCase):
    def setUp(self):
        self.now = 100.0
        self.cache = Cache(2, 10, clock=lambda: self.now)

    def test_time(self):
        self.cache.put("a", 1)
        self.now += 9.5
        self.assertEqual(self.cache.get("a"), 1)
        self.now += 0.5
        self.assertIsNone(self.cache.get("a"))
        self.assertEqual(self.cache.get("a", 7), 7)
        self.assertNotIn("a", self.cache)
        self.assertEqual(len(self.cache), 0)

    def test_putting_again_starts_anew(self):
        self.cache.put("a", 1)
        self.now += 6
        self.cache.put("a", 2)
        self.now += 6
        self.assertEqual((self.cache.get("a"), len(self.cache)), (2, 1))

    def test_the_one_used_last_stays(self):
        self.cache.put("a", 1)
        self.cache.put("b", 2)
        self.cache.get("a")
        self.assertIn("b", self.cache)
        self.cache.put("c", 3)
        self.assertEqual([k in self.cache for k in "abc"], [True, False, True])
        self.cache.put("a", 4)
        self.cache.put("d", 5)
        self.assertEqual([k in self.cache for k in "acd"], [True, False, True])

    def test_the_old_ones_go_first(self):
        self.cache.put("old", 1)
        self.now += 5
        self.cache.put("new", 2)
        self.cache.get("old")
        self.now += 5
        self.cache.put("third", 3)
        self.assertEqual((self.cache.get("new"), self.cache.get("third")), (2, 3))

    def test_changing_a_value_pushes_nobody_out(self):
        self.cache.put("a", 1)
        self.cache.put("b", 2)
        self.cache.put("a", 3)
        self.assertEqual((self.cache.get("a"), self.cache.get("b")), (3, 2))

    def test_forgetting_and_none(self):
        self.cache.put("a", None)
        self.assertIn("a", self.cache)
        self.assertIsNone(self.cache.get("a", 5))
        self.cache.forget("a")
        self.cache.forget("a")
        self.assertEqual(len(self.cache), 0)

    def test_what_is_refused(self):
        for size, seconds in ((0, 1), (1, 0), (1, -1)):
            with self.assertRaises(ValueError):
                Cache(size, seconds)
        self.assertEqual(len(Cache(1, 0.5)), 0)
