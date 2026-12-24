"""Runs the program as people do, so that nothing here depends on how it is built."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).parent.parent

TRAVEL = """\
currency EUR
decimals JPY 0
rate 2026-01-01 USD 0.90
rate 2026-01-01 JPY 0.0055
rate 2026-02-01 USD 0.5

2026-01-05 Taxi in Tokyo
  travel:taxi  3000 JPY
  cash        -3000 JPY

2026-01-08 Dollars from the bank
  cash          100 USD
  bank

2026-02-03 Lunch
  food          12.35
  cash

2026-02-10 Book
  books          5.25 USD
  cash
"""


class Program(unittest.TestCase):
    maxDiff = None

    def run_on(self, text, command, *options):
        """Exit code, output and error output."""
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "test.ledger"
            file.write_text(text, encoding="utf-8")
            done = subprocess.run(
                [sys.executable, "-m", "ledger", command, str(file), *options],
                cwd=ROOT, capture_output=True, text=True, encoding="utf-8", timeout=30,
            )
        return done.returncode, done.stdout, done.stderr

    def prints(self, text, command, expected):
        self.assertEqual(self.run_on(text, *command.split()), (0, expected, ""))

    def refuses(self, text, line, command="balance"):
        code, out, err = self.run_on(text, *command.split())
        self.assertEqual((code, out), (1, ""), text)
        self.assertNotIn("Traceback", err)
        if line:
            self.assertTrue(err.startswith(f"line {line}: "), (text, err))
        else:
            self.assertTrue(err.strip(), text)
