"""Sizes of files; see docs/sizes.md."""

import re
from fractions import Fraction

NAMES = ["B", "KiB", "MiB", "GiB", "TiB"]
UNITS = {"": 1, "b": 1}
for power, letter in enumerate("kmgt", start=1):
    UNITS[letter + "b"] = 1000**power
    UNITS[letter + "ib"] = 1024**power


def parse(text):
    found = re.fullmatch(r"\s*([0-9]+(?:\.[0-9]+)?)\s*([a-zA-Z]*)\s*", text, re.ASCII)
    if not found or found.group(2).lower() not in UNITS:
        raise ValueError(f"{text!r} is no size")
    size = Fraction(found.group(1)) * UNITS[found.group(2).lower()]
    if size.denominator != 1:
        raise ValueError(f"{text!r} is no whole number of bytes")
    return int(size)


def format(size):
    if size < 0:
        raise ValueError("a size is not negative")
    if size < 1024:
        return f"{size} B"
    power = 1
    while power < 4 and size >= 1024 ** (power + 1):
        power += 1
    tenths = size * 10 // 1024**power
    return f"{tenths // 10}.{tenths % 10} {NAMES[power]}"
