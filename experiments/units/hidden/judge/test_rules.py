import unittest

from toolbox.rules import check

FACTS = {"age": 20, "country": "TW", "blocked": False, "name": "", "_x1": -3}


class Rules(unittest.TestCase):
    def test_true_ones(self):
        for text in (
            'age >= 18 and (country = "TW" or not blocked)', "age", "not name", "true", "age=20", "_x1 = -3",
            "_x1 < 0", 'country != "tw"', "not blocked and age > 19", "true or false and false",
            "not false or true", "not not true", "not age = 21", '"a" < "b"', "((1))", "blocked = false",
            "18 <= age", 'name = ""',
        ):
            self.assertIs(check(text, FACTS), True, text)

    def test_false_ones(self):
        for text in (
            "age < 18", "blocked", "name", "0", '""', "not (true or false)", "not true and false", "not age",
            "(true or false) and false", 'country = "tw"', "age > 20", "false",
        ):
            self.assertIs(check(text, FACTS), False, text)

    def test_what_does_not_matter_is_not_looked_up(self):
        self.assertFalse(check("false and unknown", FACTS))
        self.assertTrue(check("true or unknown = 1", FACTS))
        for text in ("unknown", "true and unknown", "unknown = 1 or true", "not unknown"):
            with self.assertRaises(KeyError, msg=text):
                check(text, FACTS)

    def test_what_is_refused(self):
        for text in (
            "", "(", "age >", "> 1", "age 20", "(age", "age)", "1 < 2 < 3", "true or", "and true", '"open',
            "age == 20", "age & 1", "true or (", "false and 1 2", "not", "1a", "age = = 1", "()",
        ):
            with self.assertRaises(ValueError, msg=text):
                check(text, FACTS)
