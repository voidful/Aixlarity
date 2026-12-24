import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from ledger.cli import main

HOME = Path(__file__).parent.parent / "examples" / "home.ledger"


def run(*arguments, text=None):
    """Exit code, output and error output of a command."""
    out, err = io.StringIO(), io.StringIO()
    with tempfile.TemporaryDirectory() as folder:
        file = HOME
        if text is not None:
            file = Path(folder) / "test.ledger"
            file.write_text(text, encoding="utf-8")
        command, *more = arguments
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = main([command, str(file), *more])
    return code, out.getvalue(), err.getvalue()


class Commands(unittest.TestCase):
    def test_balance(self):
        text = "bank         1900.00\ncash            7.50\nfood           80.00\nfood:lunch     12.50\nincome      -2000.00\n"
        self.assertEqual(run("balance"), (0, text, ""))

    def test_balance_until_a_day(self):
        self.assertEqual(run("balance", "--until", "2026-01-05")[1], "cash        -12.50\nfood:lunch   12.50\n")

    def test_register(self):
        text = "2026-01-05  Lunch      12.50  12.50\n2026-01-09  Groceries  80.00  92.50\n"
        self.assertEqual(run("register", "food"), (0, text, ""))

    def test_monthly(self):
        lines = run("monthly")[1].splitlines()
        self.assertEqual(lines[0], "2026-01  bank     2000.00")
        self.assertEqual(lines[-1], "2026-02  cash      100.00")

    def test_export(self):
        lines = run("export", "--as", "csv")[1].splitlines()
        self.assertEqual(lines[:2], ["date,text,account,amount", "2026-01-05,Lunch,food:lunch,12.50"])
        rows = json.loads(run("export", "--as", "json")[1])
        self.assertEqual(rows[3], {"date": "2026-01-09", "text": "Groceries", "account": "cash", "amount": "-80.00"})

    def test_format(self):
        neat = "2026-01-05 Lunch\n  food   7.00\n  cash  -7.00\n"
        self.assertEqual(run("format", text="2026-01-05   Lunch\n food 7\n cash\n"), (0, neat, ""))
        self.assertEqual(run("format", text=neat)[1], neat)

    def test_check(self):
        text = "2026-01-05 A\n  a  1\n  b\n2026-01-04 B\n  a  1\n  c\n"
        found = "line 4: 2026-01-04 comes after 2026-01-05\naccount b is used only once\naccount c is used only once\n"
        self.assertEqual(run("check", text=text), (1, found, ""))

    def test_mistakes_name_the_line(self):
        for text, line in [
            ("2026-01-05 A\n  a  1\n  b  2\n", 1), ("2026-01-05 A\n  a  1\n", 1), ("2026-13-05 A\n", 1),
            ("2026-01-05 A\n  a  1.234\n  b\n", 2), ("  a  1\n", 1), ("2026-01-05 A\n  a\n  b\n", 1),
            ("2026-01-05 A\n  a  1  2\n  b\n", 2),
        ]:
            code, out, err = run("balance", text=text)
            self.assertEqual((code, out), (1, ""), text)
            self.assertTrue(err.startswith(f"line {line}: "), err)


if __name__ == "__main__":
    unittest.main()
