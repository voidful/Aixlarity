"""Short texts for characters that repeat; see docs/runs.md."""

import re
from itertools import groupby

PIECE = re.compile(r"([1-9][0-9]*)?(?:\\([0-9\\])|([^0-9\\]))", re.DOTALL)


def pack(text):
    result = ""
    for c, group in groupby(text):
        count = len(list(group))
        sign = "\\" + c if c in "0123456789\\" else c
        result += f"{count}{sign}" if count > 2 else sign * count
    return result


def unpack(text):
    result, at = "", 0
    while at < len(text):
        found = PIECE.match(text, at)
        if not found or (found.group(1) and int(found.group(1)) < 3):
            raise ValueError(f"cannot read {text[at:]!r}")
        result += (found.group(2) or found.group(3)) * int(found.group(1) or 1)
        at = found.end()
    return result
