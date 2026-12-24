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
    currencies = ledger.currencies
    needed = {posting.currency for entry in ledger.entries for posting in entry.postings}
    needed -= {currencies.main}
    rated = {code for _, code in currencies.rates}
    for code in sorted(needed ^ rated):
        what = f"currency {code} has no rate" if code in needed else f"rate for {code} is never used"
        found.append(what)
    return found
