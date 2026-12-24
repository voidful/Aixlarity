"""Numbers about numbers; see docs/stats.md."""

from collections import Counter
from fractions import Fraction


def _sorted(values):
    if not values:
        raise ValueError("no values")
    return sorted(values)


def mean(values):
    return Fraction(sum(_sorted(values))) / len(values)


def quantile(values, q):
    ordered, q = _sorted(values), Fraction(q)
    if not 0 <= q <= 1:
        raise ValueError(f"{q} is not between 0 and 1")
    place = q * (len(ordered) - 1)
    low = int(place)
    high = min(low + 1, len(ordered) - 1)
    return ordered[low] + (place - low) * (ordered[high] - ordered[low])


def median(values):
    return quantile(values, Fraction(1, 2))


def modes(values):
    counts = Counter(_sorted(values))
    most = max(counts.values())
    return sorted(value for value, count in counts.items() if count == most)


def spread(values):
    middle = mean(values)
    return sum((value - middle) ** 2 for value in values) / len(values)
