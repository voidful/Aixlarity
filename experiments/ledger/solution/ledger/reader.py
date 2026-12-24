"""From text to entries."""

import re
from datetime import date
from fractions import Fraction

from ledger.model import Entry, Ledger, LedgerError, NoRate, Posting
from ledger.money import parse_amount

HEAD = re.compile(r"([0-9]{4}-[0-9]{2}-[0-9]{2})\s+(.+)")
ACCOUNT = re.compile(r"[a-z0-9-]+(?::[a-z0-9-]+)*")
CODE = re.compile(r"[A-Z]{3}")


def parse_date(text):
    try:
        return date.fromisoformat(text)
    except ValueError:
        raise ValueError(f"{text!r} is no date") from None


def parse_code(text):
    if not CODE.fullmatch(text):
        raise ValueError(f"{text!r} is no currency")
    return text


def _posting(text, currencies):
    """An account and its amount, or None if that is left out."""
    account, *rest = text.split()
    if not ACCOUNT.fullmatch(account):
        raise ValueError(f"{account!r} is no account")
    if len(rest) > 2:
        raise ValueError("there is more than an account and an amount")
    if not rest:
        return Posting(account, None)
    code = currencies.main
    if len(rest) == 2:
        code = parse_code(rest[1])
        if not currencies.main:
            raise ValueError("the file has no main currency")
    return Posting(account, parse_amount(rest[0], currencies.digits(code)), code)


def _directive(text, ledger):
    """Read a line about currencies. Says whether it was one."""
    word, *rest = text.split()
    currencies = ledger.currencies
    if word not in ("currency", "decimals", "rate"):
        return False
    if len(rest) != {"currency": 1, "decimals": 2, "rate": 3}[word]:
        raise ValueError(f"'{word}' is not written like this")
    if word != "rate" and ledger.entries:
        raise ValueError(f"'{word}' stands before the first entry")
    if word == "currency":
        if currencies.main:
            raise ValueError("there is a main currency already")
        currencies.main = parse_code(rest[0])
        return True
    if not currencies.main:
        raise ValueError("the file has no main currency")
    if word == "decimals":
        code = parse_code(rest[0])
        if not re.fullmatch("[0-4]", rest[1]) or code in currencies.decimals:
            raise ValueError("a currency has 0 to 4 digits, said once")
        currencies.decimals[code] = int(rest[1])
        return True
    day, code = parse_date(rest[0]), parse_code(rest[1])
    if not re.fullmatch(r"[0-9]+(\.[0-9]{1,6})?", rest[2]) or not Fraction(rest[2]):
        raise ValueError(f"{rest[2]!r} is no rate")
    if code == currencies.main or (day, code) in currencies.rates:
        raise ValueError(f"no rate for {code} is needed here")
    currencies.rates[day, code] = Fraction(rest[2])
    return True


def _finish(entry, currencies):
    """Work out the amount that was left out, and see whether all add up to zero."""
    if len(entry.postings) < 2:
        raise LedgerError(entry.line, "an entry needs at least two accounts")
    left_out = [posting for posting in entry.postings if posting.amount is None]
    given = [posting for posting in entry.postings if posting.amount is not None]
    if len(left_out) > 1:
        raise LedgerError(entry.line, "only one amount can be left out")
    codes = {posting.currency for posting in given}
    if len(codes) == 1:
        code, total = codes.pop(), sum(posting.amount for posting in given)
    else:
        code = currencies.main
        try:
            total = sum(currencies.value(p.amount, p.currency, entry.date) for p in given)
        except NoRate as error:
            raise LedgerError(entry.line, str(error)) from None
    if left_out:
        left_out[0].amount, left_out[0].currency = -total, code
    elif total != 0:
        raise LedgerError(entry.line, "the amounts do not add up to zero")


def read(text):
    ledger = Ledger()
    open_entry = False
    for number, line in enumerate(text.splitlines(), start=1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        try:
            if line[0].isspace():
                if not open_entry:
                    raise ValueError("an entry begins with a date")
                ledger.entries[-1].postings.append(_posting(line, ledger.currencies))
                continue
            if _directive(line, ledger):
                open_entry = False
                continue
            head = HEAD.fullmatch(line.rstrip())
            if not head:
                raise ValueError("an entry begins with a date and a text")
            day = parse_date(head.group(1))
        except ValueError as error:
            raise LedgerError(number, str(error)) from None
        ledger.entries.append(Entry(day, head.group(2), number))
        open_entry = True
    # Only now, because a rate may stand below the entry that needs it.
    for entry in ledger.entries:
        _finish(entry, ledger.currencies)
    return ledger
