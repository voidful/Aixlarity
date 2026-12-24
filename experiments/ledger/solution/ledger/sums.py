"""Adding up. `wanted` is the currency in which everything is shown, or None."""

from collections import defaultdict

from ledger.model import LedgerError, NoRate


def _value(ledger, entry, posting, wanted):
    if not wanted:
        return posting.amount, posting.currency
    try:
        amount = ledger.currencies.value(posting.amount, posting.currency, entry.date, wanted)
    except NoRate as error:
        raise LedgerError(entry.line, str(error)) from None
    return amount, wanted


def _sorted(sums):
    """Without zeros. The code is None everywhere if there are no currencies."""
    return {key: sums[key] for key in sorted(sums, key=lambda key: (*key[:-1], key[-1] or "")) if sums[key]}


def balances(ledger, wanted=None, day=None):
    """What is on every account that is not empty, by name and currency."""
    sums = defaultdict(int)
    for entry in ledger.entries:
        for posting in entry.postings:
            sums[posting.account, posting.currency] += posting.amount
    if wanted and ledger.entries:
        day = day or max(entry.date for entry in ledger.entries)
        values = defaultdict(int)
        for (account, code), amount in _sorted(sums).items():
            values[account, wanted] += ledger.currencies.value(amount, code, day, wanted)
        sums = values
    return _sorted(sums)


def is_part_of(account, whole):
    return account == whole or account.startswith(whole + ":")


def history(ledger, account, wanted=None):
    """Entries that touch an account or its parts: date, text, amount, sum so far, currency."""
    totals, lines = defaultdict(int), []
    for entry in sorted(ledger.entries, key=lambda entry: entry.date):
        for posting in entry.postings:
            if is_part_of(posting.account, account):
                amount, code = _value(ledger, entry, posting, wanted)
                totals[code] += amount
                lines.append((entry.date, entry.text, amount, totals[code], code))
    return lines


def months(ledger, wanted=None):
    """Sums by month, first part of the account, and currency."""
    sums = defaultdict(int)
    for entry in ledger.entries:
        for posting in entry.postings:
            amount, code = _value(ledger, entry, posting, wanted)
            sums[f"{entry.date:%Y-%m}", posting.account.split(":")[0], code] += amount
    return _sorted(sums)
