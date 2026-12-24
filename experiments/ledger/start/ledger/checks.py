"""What looks like a mistake although it can be read."""

from collections import Counter


def check(ledger):
    found = []
    for before, entry in zip(ledger.entries, ledger.entries[1:]):
        if entry.date < before.date:
            found.append(f"line {entry.line}: {entry.date} comes after {before.date}")
    used = Counter(posting.account for entry in ledger.entries for posting in entry.postings)
    for account in sorted(used):
        if used[account] == 1:
            found.append(f"account {account} is used only once")
    return found
