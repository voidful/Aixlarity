"""Semantic versions; see docs/versions.md."""

import re

NUMBER = r"(0|[1-9][0-9]*)"
PART = r"(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
SHAPE = re.compile(
    rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-({PART}(?:\.{PART})*))?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
)


def _key(version):
    found = SHAPE.fullmatch(version)
    if not found:
        raise ValueError(f"{version!r} is no version")
    numbers = tuple(int(n) for n in found.groups()[:3])
    if found.group(4) is None:
        return numbers, (1,)
    parts = found.group(4).split(".")
    return numbers, (0, [(0, int(p), "") if p.isdigit() else (1, 0, p) for p in parts])


def compare(a, b):
    a, b = _key(a), _key(b)
    return (a > b) - (a < b)


def _holds(version, condition):
    sign = re.match(r"[<>]=?|=|~|\^|", condition).group()
    wanted = condition[len(sign):]
    if sign in "~^" and sign:
        major, minor, patch = _key(wanted)[0]
        if sign == "~" or (major == 0 and minor > 0):
            end = (major, minor + 1, 0)
        elif major > 0:
            end = (major + 1, 0, 0)
        else:
            end = (0, 0, patch + 1)
        below = compare(version, ".".join(map(str, end))) < 0
        return below and compare(version, wanted) >= 0
    result = compare(version, wanted)
    return {
        "": result == 0, "=": result == 0, ">": result > 0, ">=": result >= 0,
        "<": result < 0, "<=": result <= 0,
    }[sign]


def satisfies(version, wanted):
    conditions = wanted.split()
    if not conditions:
        raise ValueError("no condition")
    return all([_holds(version, condition) for condition in conditions])
