"""Polygons with whole numbers; see docs/polygons.md."""

from fractions import Fraction


def _edges(corners):
    if len(corners) < 3:
        raise ValueError("a polygon has at least three corners")
    return list(zip(corners, corners[1:] + corners[:1]))


def _turn(a, b, c):
    """Above 0 if the way from a over b to c turns left, 0 if it goes straight."""
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def area(corners):
    return Fraction(abs(sum(a[0] * b[1] - a[1] * b[0] for a, b in _edges(corners))), 2)


def contains(corners, point):
    inside = False
    x, y = point
    for a, b in _edges(corners):
        turn = _turn(a, b, point)
        between = min(a[0], b[0]) <= x <= max(a[0], b[0]) and min(a[1], b[1]) <= y <= max(a[1], b[1])
        if turn == 0 and between:
            return True
        if (a[1] > y) != (b[1] > y) and (turn > 0) == (b[1] > a[1]):
            inside = not inside
    return inside


def is_convex(corners):
    turns = {_turn(a, b, c) > 0 for (a, b), (_, c) in zip(_edges(corners), _edges(corners[1:] + corners[:1])) if _turn(a, b, c)}
    if not turns:
        raise ValueError("all corners lie on one line")
    return len(turns) == 1
