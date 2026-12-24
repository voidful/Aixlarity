"""Pairs of start and end; see docs/spans.md."""


def merge(spans):
    result = []
    for start, end in sorted(spans):
        if end < start:
            raise ValueError(f"({start}, {end}) ends before it starts")
        if start == end:
            continue
        if result and start <= result[-1][1]:
            result[-1] = (result[-1][0], max(end, result[-1][1]))
        else:
            result.append((start, end))
    return result


def subtract(spans, holes):
    result, holes = [], merge(holes)
    for start, end in merge(spans):
        for first, last in holes:
            if last <= start or first >= end:
                continue
            if first > start:
                result.append((start, first))
            start = max(start, last)
        if start < end:
            result.append((start, end))
    return result


def gaps(spans, start, end):
    return subtract([(start, end)], spans)
