"""Entries, their lines, and currencies."""

from dataclasses import dataclass, field, replace
from datetime import date
from fractions import Fraction

from ledger.money import rounded


class LedgerError(Exception):
    """A mistake in the file, with the line it is in if there is one."""

    def __init__(self, line, message):
        super().__init__(f"line {line}: {message}" if line else message)
        self.line = line


class NoRate(Exception):
    def __init__(self, code):
        super().__init__(f"no rate for {code}")


@dataclass
class Currencies:
    """`main` is None in a file that says nothing about currencies."""

    main: str = None
    decimals: dict = field(default_factory=dict)
    rates: dict = field(default_factory=dict)  # (date, code) to Fraction

    def digits(self, code):
        return self.decimals.get(code, 2)

    def rate(self, code, day):
        if code == self.main:
            return Fraction(1)
        days = [start for start, other in self.rates if other == code and start <= day]
        if not days:
            raise NoRate(code)
        return self.rates[max(days), code]

    def value(self, amount, code, day, wanted=None):
        wanted = wanted or self.main
        if code == wanted:
            return amount
        exact = Fraction(amount, 10 ** self.digits(code)) * self.rate(code, day)
        return rounded(exact / self.rate(wanted, day) * 10 ** self.digits(wanted))

    def knows(self, code):
        return code == self.main or any(code == other for _, other in self.rates)


@dataclass
class Posting:
    account: str
    amount: int
    currency: str = None


@dataclass
class Entry:
    date: date
    text: str
    line: int
    postings: list = field(default_factory=list)


@dataclass
class Ledger:
    entries: list = field(default_factory=list)
    currencies: Currencies = field(default_factory=Currencies)

    def until(self, last):
        """The same without what happened after a day."""
        return replace(self, entries=[entry for entry in self.entries if entry.date <= last])
