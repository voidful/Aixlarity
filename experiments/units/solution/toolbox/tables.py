"""Tables as text; see docs/tables.md."""

import unicodedata


def _width(text):
    return sum(2 if unicodedata.east_asian_width(c) in "WF" else 1 for c in text)


def _placed(text, width, side):
    space = width - _width(text)
    left = {"l": 0, "r": space, "c": space // 2}[side]
    return " " * left + text + " " * (space - left)


def table(rows, align=""):
    if not rows:
        raise ValueError("no rows")
    count = len(rows[0])
    if any(len(row) > count for row in rows) or len(align) > count or set(align) - set("lrc"):
        raise ValueError("rows and alignment do not fit the headings")
    align = align.ljust(count, "l")
    cells = [[str(cell) for cell in row] + [""] * (count - len(row)) for row in rows]
    widths = [max(_width(row[column]) for row in cells) for column in range(count)]
    lines = [
        "  ".join(_placed(*cell) for cell in zip(row, widths, align)).rstrip(" ") for row in cells
    ]
    lines.insert(1, "  ".join("-" * width for width in widths).rstrip(" "))
    return "\n".join(lines)
