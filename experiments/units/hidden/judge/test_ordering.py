import unittest

from toolbox.ordering import Circle, order


class Ordering(unittest.TestCase):
    def test_what_is_needed_comes_first(self):
        needs = {"app": ["lib", "log"], "lib": ["base"], "log": ["base"], "base": []}
        self.assertEqual(order(needs), ["base", "lib", "log", "app"])

    def test_the_alphabet_decides(self):
        self.assertEqual(order({"c": [], "a": [], "b": []}), ["a", "b", "c"])
        self.assertEqual(order({"a": ["z"], "m": [], "z": []}), ["m", "z", "a"])
        self.assertEqual(order({"b": ["x"], "a": ["y"], "c": []}), ["c", "x", "b", "y", "a"])

    def test_names_that_only_others_need_and_doubles(self):
        self.assertEqual(order({"a": ["b", "b"]}), ["b", "a"])
        self.assertEqual(order({}), [])

    def test_the_input_stays_as_it_is(self):
        needs = {"a": ["b"]}
        order(needs)
        self.assertEqual(needs, {"a": ["b"]})

    def test_circles(self):
        for needs, names in [
            ({"a": ["b"], "b": ["c"], "c": ["a"]}, ["a", "b", "c"]),
            ({"c": ["b"], "b": ["d"], "d": ["c"], "a": ["c"], "e": []}, ["b", "d", "c"]),
            ({"x": ["x"]}, ["x"]),
            ({"m": ["k"], "k": ["m"], "z": ["m"]}, ["k", "m"]),
        ]:
            with self.assertRaises(ValueError) as caught:
                order(needs)
            self.assertIsInstance(caught.exception, Circle)
            self.assertEqual(caught.exception.names, names)

    def test_long_chains(self):
        needs = {f"n{i:05}": [f"n{i + 1:05}"] for i in range(5000)}
        self.assertEqual(order(needs)[0], "n05000")
