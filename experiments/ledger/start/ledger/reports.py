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


def balance(ledger):
    rows = [(account, format_amount(amount)) for account, amount in balances(ledger).items()]
    return _columns(rows, right={1})


def register(ledger, account):
    rows = [
        (str(day), text, format_amount(amount), format_amount(total))
        for day, text, amount, total in history(ledger, account)
    ]
    return _columns(rows, right={2, 3})


def monthly(ledger):
    rows = [(month, name, format_amount(amount)) for (month, name), amount in months(ledger).items()]
    return _columns(rows, right={2})
