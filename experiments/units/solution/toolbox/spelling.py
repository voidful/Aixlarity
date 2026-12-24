"""Words that are nearly right; see docs/spelling.md."""


def distance(a, b):
    before, last = [], list(range(len(b) + 1))
    for i, x in enumerate(a, start=1):
        row = [i]
        for j, y in enumerate(b, start=1):
            best = min(last[j] + 1, row[j - 1] + 1, last[j - 1] + (x != y))
            if i > 1 and j > 1 and x == b[j - 2] and a[i - 2] == y:
                best = min(best, before[j - 2] + 1)
            row.append(best)
        before, last = last, row
    return last[-1]


def closest(word, known, most=2):
    if most < 0:
        raise ValueError("a distance is not negative")
    known = list(dict.fromkeys(known))
    if word in known:
        return [word]
    found = {}
    for other in known:
        if abs(len(other) - len(word)) <= most:
            far = distance(word.lower(), other.lower())
            if far <= most:
                found.setdefault(far, []).append(other)
    return found[min(found)] if found else []
