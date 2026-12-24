"""Conway's Game of Life; see docs/life.md."""

from collections import Counter


def parse(text):
    if set(text) - set("#.\n"):
        raise ValueError("only '#' and '.' are allowed")
    lines = enumerate(text.split("\n"))
    return {(x, y) for y, line in lines for x, c in enumerate(line) if c == "#"}


def step(cells):
    near = Counter(
        (x + i, y + j) for x, y in cells for i in (-1, 0, 1) for j in (-1, 0, 1) if i or j
    )
    return {cell for cell, count in near.items() if count == 3 or count == 2 and cell in cells}


def format(cells):
    if not cells:
        return ""
    columns, rows = [x for x, _ in cells], [y for _, y in cells]
    return "\n".join(
        "".join("#" if (x, y) in cells else "." for x in range(min(columns), max(columns) + 1))
        for y in range(min(rows), max(rows) + 1)
    )


def period(cells, most):
    now = set(cells)
    for count in range(1, most + 1):
        now = step(now)
        if now == cells:
            return count
    return None
