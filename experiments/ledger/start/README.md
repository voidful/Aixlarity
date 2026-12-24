# Ledger

Bookkeeping in a text file. Python 3.9 or newer, standard library only.

```
2026-01-05 Lunch
  food:lunch    12.50
  cash         -12.50

2026-01-31 Salary
  bank        2000.00
  income
```

An entry has a date, a text, and at least two lines with an account and an amount. The
amounts of an entry add up to zero; one of them may be left out and is worked out. Accounts
can have parts, as in `food:lunch`. Lines that begin with `#` are comments.

| Command | |
|---|---|
| `python3 -m ledger balance FILE [--until DATE]` | What is on every account |
| `python3 -m ledger register FILE ACCOUNT` | Everything that happened on an account and its parts |
| `python3 -m ledger monthly FILE` | Sums by month and first part of the account |
| `python3 -m ledger export FILE --as csv` or `--as json` | All lines for other programs |
| `python3 -m ledger format FILE` | The same file, written neatly |
| `python3 -m ledger check FILE` | What looks like a mistake |

Mistakes in a file end every command with exit code 1 and `line N: …` on the error output.

| File | |
|---|---|
| `ledger/money.py` | Amounts as text and as whole cents |
| `ledger/model.py` | Entries and their lines |
| `ledger/reader.py`, `writer.py` | From text and back |
| `ledger/sums.py` | Adding up |
| `ledger/reports.py` | What `balance`, `register` and `monthly` print |
| `ledger/export.py` | CSV and JSON |
| `ledger/checks.py` | What `check` looks for |
| `ledger/cli.py` | Commands and options |

Run the tests with `python3 -m unittest discover -s tests`.
