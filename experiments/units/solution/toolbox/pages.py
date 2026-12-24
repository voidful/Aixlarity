"""Page numbers as in a print dialog; see docs/pages.md."""

import re


def parse(text, last):
    pages = set()
    for part in text.replace(" ", "").split(","):
        found = re.fullmatch(r"([0-9]*)(-?)([0-9]*)", part)
        if not found or not (found.group(1) or found.group(3)):
            raise ValueError(f"{part!r} is no page")
        first, dash, end = found.groups()
        start = int(first or 1)
        stop = int(end or last) if dash else start
        if not 1 <= start <= stop <= last:
            raise ValueError(f"{part!r} does not fit 1 to {last}")
        pages.update(range(start, stop + 1))
    return sorted(pages)


def format(pages):
    rows = []
    for page in sorted(set(pages)):
        if rows and page == rows[-1][-1] + 1:
            rows[-1].append(page)
        else:
            rows.append([page])
    parts = [f"{row[0]}-{row[-1]}" if len(row) > 2 else ",".join(map(str, row)) for row in rows]
    return ",".join(parts)
