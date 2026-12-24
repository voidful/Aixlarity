"""Throws of dice; see docs/dice.md."""

import re
from fractions import Fraction
from math import comb

PART = re.compile(r"\s*([+-])\s*(?:([0-9]*)d([0-9]+)(?:([kl])([0-9]+))?|([0-9]+))\s*")


def _kept(count, sides, kind, keep):
    """Ways to get each total. Goes through the sides from the kept end."""
    order = range(sides, 0, -1) if kind != "l" else range(1, sides + 1)
    ways = {(0, 0): 1}  # (dice placed, total of the kept ones)
    for side in order:
        new = {}
        for (placed, total), n in ways.items():
            for more in range(count - placed + 1):
                counted = max(0, min(keep - placed, more))
                key = placed + more, total + counted * side
                new[key] = new.get(key, 0) + n * comb(count - placed, more)
        ways = new
    return {total: n for (placed, total), n in ways.items() if placed == count}


def _all(count, sides):
    ways = {0: 1}
    for _ in range(count):
        new = {}
        for total, n in ways.items():
            for side in range(1, sides + 1):
                new[total + side] = new.get(total + side, 0) + n
        ways = new
    return ways


def _parts(text):
    rest = text.strip()
    if not rest.startswith(("+", "-")):
        rest = "+" + rest
    elif rest.startswith("+"):
        raise ValueError(f"{text!r} is no throw")
    at = 0
    while at < len(rest):
        found = PART.match(rest, at)
        if not found:
            raise ValueError(f"{text!r} is no throw")
        yield found.groups()
        at = found.end()


def chances(text):
    totals = {0: 1}
    for sign, count, sides, kind, keep, number in _parts(text):
        if number is not None:
            ways = {int(number): 1}
        else:
            count, sides = int(count or 1), int(sides)
            keep = int(keep) if kind else count
            if not (1 <= count <= 100 and 1 <= sides <= 100 and 1 <= keep <= count):
                raise ValueError(f"{text!r} is no throw")
            ways = _kept(count, sides, kind, keep) if keep < count else _all(count, sides)
        new = {}
        for a, n in totals.items():
            for b, m in ways.items():
                total = a + b if sign == "+" else a - b
                new[total] = new.get(total, 0) + n * m
        totals = new
    everything = sum(totals.values())
    return {total: Fraction(totals[total], everything) for total in sorted(totals)}


def at_least(text, total):
    return sum((chance for value, chance in chances(text).items() if value >= total), Fraction(0))
