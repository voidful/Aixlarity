"""Differences between lists of lines; see docs/changes.md."""


def _tidy(changes):
    result, gone, come = [], [], []
    for sign, line in changes:
        if sign == "-":
            gone.append((sign, line))
        elif sign == "+":
            come.append((sign, line))
        else:
            result += gone + come + [(sign, line)]
            gone, come = [], []
    return result + gone + come


def diff(old, new):
    longest = [[0] * (len(new) + 1) for _ in range(len(old) + 1)]
    for i in range(len(old) - 1, -1, -1):
        row, below = longest[i], longest[i + 1]
        for j in range(len(new) - 1, -1, -1):
            same = old[i] == new[j]
            row[j] = below[j + 1] + 1 if same else max(below[j], row[j + 1])
    result, i, j = [], 0, 0
    while i < len(old) and j < len(new):
        if old[i] == new[j]:
            result.append((" ", old[i]))
            i, j = i + 1, j + 1
        elif longest[i + 1][j] >= longest[i][j + 1]:
            result.append(("-", old[i]))
            i += 1
        else:
            result.append(("+", new[j]))
            j += 1
    result += [("-", line) for line in old[i:]] + [("+", line) for line in new[j:]]
    return _tidy(result)


def apply(old, changes):
    result, at = [], 0
    for sign, line in changes:
        if sign in " -":
            if at >= len(old) or old[at] != line:
                raise ValueError(f"line {at + 1} is not {line!r}")
            at += 1
        if sign in " +":
            result.append(line)
    if at < len(old):
        raise ValueError("lines are left over")
    return result


def undo(changes):
    turned = {" ": " ", "-": "+", "+": "-"}
    return _tidy([(turned[sign], line) for sign, line in changes])
