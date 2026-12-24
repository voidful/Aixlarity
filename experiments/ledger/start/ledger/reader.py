"""From text to entries."""

import re
from datetime import date

from ledger.model import Entry, Ledger, LedgerError, Posting
from ledger.money import parse_amount

HEAD = re.compile(r"([0-9]{4}-[0-9]{2}-[0-9]{2})\s+(.+)")
ACCOUNT = re.compile(r"[a-z0-9-]+(?::[a-z0-9-]+)*")


def parse_date(text):
    try:
        return date.fromisoformat(text)
    except ValueError:
        raise ValueError(f"{text!r} is no date") from None


def _posting(text):
    """An account and its amount, or None if that is left out."""
    account, *rest = text.split()
    if not ACCOUNT.fullmatch(account):
        raise ValueError(f"{account!r} is no account")
    if len(rest) > 1:
        raise ValueError("there is more than an account and an amount")
    return Posting(account, parse_amount(rest[0]) if rest else None)


def _finish(entry):
    """Work out the amount that was left out, and see whether all add up to zero."""
    if len(entry.postings) < 2:
        raise LedgerError(entry.line, "an entry needs at least two accounts")
    left_out = [posting for posting in entry.postings if posting.amount is None]
    total = sum(posting.amount or 0 for posting in entry.postings)
    if len(left_out) > 1:
        raise LedgerError(entry.line, "only one amount can be left out")
    if left_out:
        left_out[0].amount = -total
    elif total != 0:
        raise LedgerError(entry.line, "the amounts do not add up to zero")


def read(text):
    ledger = Ledger()
    for number, line in enumerate(text.splitlines(), start=1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        try:
            if line[0].isspace():
                if not ledger.entries:
                    raise ValueError("an entry begins with a date")
                ledger.entries[-1].postings.append(_posting(line))
                continue
            head = HEAD.fullmatch(line.rstrip())
            if not head:
                raise ValueError("an entry begins with a date and a text")
            day = parse_date(head.group(1))
        except ValueError as error:
            raise LedgerError(number, str(error)) from None
        if ledger.entries:
            _finish(ledger.entries[-1])
        ledger.entries.append(Entry(day, head.group(2), number))
    if ledger.entries:
        _finish(ledger.entries[-1])
    return ledger
