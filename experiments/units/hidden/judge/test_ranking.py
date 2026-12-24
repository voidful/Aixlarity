import unittest

from toolbox.ranking import medals, rank

SCORES = {"dan": 5, "ann": 9, "cy": 7, "bob": 7}


class Ranking(unittest.TestCase):
    def test_places(self):
        for how, places in [("standard", [1, 2, 2, 4]), ("dense", [1, 2, 2, 3]), ("ordinal", [1, 2, 3, 4])]:
            found = rank(SCORES, how)
            self.assertEqual(list(found.items()), list(zip(["ann", "bob", "cy", "dan"], places)), how)
        self.assertEqual(rank(SCORES), rank(SCORES, "standard"))
        self.assertEqual(rank({}), {})

    def test_medals(self):
        self.assertEqual(list(medals(SCORES).items()), [("ann", "gold"), ("bob", "silver"), ("cy", "silver")])
        self.assertEqual(medals({"a": 1, "b": 1, "c": 1, "d": 0}), {"a": "gold", "b": "gold", "c": "gold"})
        self.assertEqual(medals({"a": 1, "b": 1, "c": 0}), {"a": "gold", "b": "gold", "c": "bronze"})

    def test_what_is_refused(self):
        for how in ("", "best", None):
            with self.assertRaises(ValueError):
                rank(SCORES, how)
