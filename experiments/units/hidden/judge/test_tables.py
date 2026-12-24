import unittest

from toolbox.tables import table


class Tables(unittest.TestCase):
    def test_the_one_in_the_description(self):
        self.assertEqual(table([["Name", "Cents"], ["tea", 5]], "lr"), "Name  Cents\n----  -----\ntea       5")

    def test_sides(self):
        rows = [["a", "bbbb", "c"], ["xxx", 1, 22222]]
        self.assertEqual(table(rows, "rcl"), "  a  bbbb  c\n---  ----  -----\nxxx   1    22222")
        self.assertEqual(table(rows, "r"), "  a  bbbb  c\n---  ----  -----\nxxx  1     22222")

    def test_short_rows_and_the_end_of_lines(self):
        self.assertEqual(table([["a", "b"], ["1"], [2, 3]]), "a  b\n-  -\n1\n2  3")
        self.assertEqual(table([["head"]]), "head\n----")

    def test_wide_characters(self):
        self.assertEqual(table([["名稱", "x"], ["茶", 1], ["tea", 2]]), "名稱  x\n----  -\n茶    1\ntea   2")
        self.assertEqual(table([["名稱"], ["茶"]], "r"), "名稱\n----\n  茶")

    def test_what_is_refused(self):
        for rows, align in (([], ""), ([["a"], [1, 2]], ""), ([["a"]], "x"), ([["a"]], "lr")):
            with self.assertRaises(ValueError):
                table(rows, align)
