"""Entries and their lines."""

from dataclasses import dataclass, field
from datetime import date


class LedgerError(Exception):
    """A mistake in the file, with the line it is in."""

    def __init__(self, line, message):
        super().__init__(f"line {line}: {message}")
        self.line = line


@dataclass
class Posting:
    account: str
    amount: int


@dataclass
class Entry:
    date: date
    text: str
    line: int
    postings: list = field(default_factory=list)


@dataclass
class Ledger:
    entries: list = field(default_factory=list)

    def until(self, last):
        """The same without what happened after a day."""
        return Ledger([entry for entry in self.entries if entry.date <= last])
