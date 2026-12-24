"""Adding up."""

from collections import defaultdict


def balances(ledger):
    """What is on every account that is not empty, by name."""
    sums = defaultdict(int)
    for entry in ledger.entries:
        for posting in entry.postings:
            sums[posting.account] += posting.amount
    return {account: sums[account] for account in sorted(sums) if sums[account]}


def is_part_of(account, whole):
    return account == whole or account.startswith(whole + ":")


def history(ledger, account):
    """Entries that touch an account or its parts: date, text, amount, sum so far."""
    total, lines = 0, []
    for entry in sorted(ledger.entries, key=lambda entry: entry.date):
        for posting in entry.postings:
            if is_part_of(posting.account, account):
                total += posting.amount
                lines.append((entry.date, entry.text, posting.amount, total))
    return lines


def months(ledger):
    """Sums by month and first part of the account."""
    sums = defaultdict(int)
    for entry in ledger.entries:
        for posting in entry.postings:
            sums[f"{entry.date:%Y-%m}", posting.account.split(":")[0]] += posting.amount
    return {key: sums[key] for key in sorted(sums) if sums[key]}
