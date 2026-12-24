"""What people read: columns with two spaces between them."""

from ledger.money import format_amount
from ledger.sums import balances, history, months


def _columns(rows, right):
    """Lines of text; the columns named in `right` are aligned to the right."""
    if not rows:
        return ""
    widths = [max(len(row[i]) for row in rows) for i in range(len(rows[0]))]
    lines = []
    for row in rows:
        cells = [
            cell.rjust(width) if i in right else cell.ljust(width)
            for i, (cell, width) in enumerate(zip(row, widths))
        ]
        lines.append("  ".join(cells).rstrip() + "\n")
    return "".join(lines)


def _shown(ledger, amount, code):
    text = format_amount(amount, ledger.currencies.digits(code))
    return f"{text} {code}" if code else text


def balance(ledger, wanted=None, day=None):
    sums = balances(ledger, wanted, day)
    rows = [(account, _shown(ledger, amount, code)) for (account, code), amount in sums.items()]
    return _columns(rows, right={1})


def register(ledger, account, wanted=None):
    rows = [
        (str(day), text, _shown(ledger, amount, code), _shown(ledger, total, code))
        for day, text, amount, total, code in history(ledger, account, wanted)
    ]
    return _columns(rows, right={2, 3})


def monthly(ledger, wanted=None):
    sums = months(ledger, wanted)
    rows = [(month, name, _shown(ledger, amount, code)) for (month, name, code), amount in sums.items()]
    return _columns(rows, right={2})
