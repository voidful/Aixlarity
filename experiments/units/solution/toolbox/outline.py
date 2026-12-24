"""Nested lists as text; see docs/outline.md."""


def parse(text):
    top = []
    levels = [top]
    for line in text.split("\n"):
        if not line.strip():
            continue
        title = line.strip()
        before = line[: len(line) - len(line.lstrip())]
        depth, odd = divmod(len(before), 2)
        if odd or before.strip(" ") or depth >= len(levels):
            raise ValueError(f"{line!r} is not where it belongs")
        item = (title, [])
        levels[depth].append(item)
        levels[depth + 1:] = [item[1]]
    return top


def _lines(items, depth):
    for title, below in items:
        if not title or "\n" in title or title != title.strip(" "):
            raise ValueError(f"{title!r} is no title")
        yield "  " * depth + title
        yield from _lines(below, depth + 1)


def format(items):
    return "\n".join(_lines(items, 0))
