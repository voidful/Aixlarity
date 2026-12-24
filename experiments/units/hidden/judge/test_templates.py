import unittest

from toolbox.templates import render


class Templates(unittest.TestCase):
    def test_values(self):
        self.assertEqual(render("Hi {{ name }}, {{n}}!\n", {"name": "Ada", "n": 3}), "Hi Ada, 3!\n")
        self.assertEqual(render("{{ user.name.first }}", {"user": {"name": {"first": "Ada"}}}), "Ada")
        self.assertEqual(render("{{ a | trim | upper }}{{ a|lower }}", {"a": " Bc "}), "BC bc ")
        self.assertEqual(render("a { b } % }} c", {}), "a { b } % }} c")
        self.assertEqual(render("{{ a }}", {"a": "{{ b }}"}), "{{ b }}")

    def test_conditions(self):
        text = "{% if a %}yes{% else %}no{% end %}"
        self.assertEqual([render(text, {"a": a}) for a in (1, 0, "", "x", [])], ["yes", "no", "no", "yes", "no"])
        self.assertEqual(render(text, {}), "no")
        self.assertEqual(render("{%if a.b%}x{%end%}.", {"a": {}}), ".")

    def test_loops(self):
        text = "{% for x in list %}[{{ x }}]{% end %}{{ x }}"
        self.assertEqual(render(text, {"list": [1, 2], "x": "old"}), "[1][2]old")
        text = "{% for p in people %}{% if p.boss %}{{ p.name | upper }}{% else %}{{ p.name }}{% end %};{% end %}"
        people = [{"name": "ada", "boss": True}, {"name": "bob"}]
        self.assertEqual(render(text, {"people": people}), "ADA;bob;")
        text = "{% for row in rows %}{% for x in row %}{{ x }}{% end %}\n{% end %}"
        self.assertEqual(render(text, {"rows": [[1, 2], [3]]}), "12\n3\n")

    def test_the_values_stay_as_they_are(self):
        values = {"list": [1]}
        render("{% for x in list %}{% end %}", values)
        self.assertEqual(values, {"list": [1]})

    def test_names_that_do_not_exist(self):
        for text in ("{{ a }}", "{{ b.c }}", "{% for x in a %}{% end %}", "{% for x in list %}{% end %}{{ x }}"):
            with self.assertRaises(KeyError, msg=text):
                render(text, {"b": {}, "list": [1]})

    def test_what_is_refused(self):
        for text in (
            "{{ a | shout }}", "{% while a %}{% end %}", "{% end %}", "{% else %}", "{% if a %}",
            "{% for x in list %}", "{% if a %}{% else %}{% else %}{% end %}", "{% for x of list %}{% end %}",
        ):
            with self.assertRaises(ValueError, msg=text):
                render(text, {"a": "1", "list": []})
