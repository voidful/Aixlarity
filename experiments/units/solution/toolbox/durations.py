"""Durations as text; see docs/durations.md."""

import re

UNITS = [("w", 604800), ("d", 86400), ("h", 3600), ("m", 60), ("s", 1)]
SHAPE = re.compile(r"\s*(-?)" + "".join(rf"(?:([0-9]+){unit}\s*)?" for unit, _ in UNITS))


def parse(text):
    found = SHAPE.fullmatch(text)
    if not found or not any(found.groups()[1:]):
        raise ValueError(f"{text!r} is no duration")
    sign, *numbers = found.groups()
    seconds = sum(int(n) * size for n, (_, size) in zip(numbers, UNITS) if n)
    return -seconds if sign else seconds


def format(seconds):
    if seconds == 0:
        return "0s"
    text, rest = "", abs(seconds)
    for unit, size in UNITS:
        if rest >= size:
            text += f"{rest // size}{unit}"
            rest %= size
    return ("-" if seconds < 0 else "") + text
