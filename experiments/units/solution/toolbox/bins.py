"""Round borders for charts; see docs/bins.md."""

from bisect import bisect_right
from fractions import Fraction


def _borders(low, high, size):
    first = low // size
    last = -(-high // size)
    return [n * size for n in range(int(first), int(last) + 1)]


def step(low, high, most):
    low, high = Fraction(low), Fraction(high)
    if low >= high or most < 2:
        raise ValueError("there is nothing to divide")
    power = Fraction(1)
    while power * most > high - low:
        power /= 10
    while True:
        for times in (1, 2, 5):
            size = power * times
            if -(-high // size) - low // size <= most:
                return size
        power *= 10


def borders(low, high, most):
    return _borders(Fraction(low), Fraction(high), step(low, high, most))


def count(values, borders):
    if len(borders) < 2:
        raise ValueError("a bin has two borders")
    result = [0] * (len(borders) - 1)
    for value in values:
        if not borders[0] <= value <= borders[-1]:
            raise ValueError(f"{value} lies outside")
        result[min(bisect_right(borders, value), len(result)) - 1] += 1
    return result
