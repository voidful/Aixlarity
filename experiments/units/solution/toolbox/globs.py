"""Paths that fit a pattern; see docs/globs.md."""

import re


def _part(pattern):
    text, at = "", 0
    while at < len(pattern):
        sign = pattern[at]
        close = pattern.find("]", at + 1) if sign == "[" else -1
        if sign == "*":
            text += "[^/]*"
        elif sign == "?":
            text += "[^/]"
        elif close > 0:
            inside = pattern[at + 1:close]
            negated = inside.startswith("!")
            inside = inside[negated:]
            inside = re.sub(r"([\\^\[&~|])", r"\\\1", inside)
            text += f"(?!/)[{'^' if negated else ''}{inside}]" if inside else "(?!)"
            at = close
        else:
            text += re.escape(sign)
        at += 1
    return text


def matches(pattern, path):
    if pattern == "**":
        return True
    parts, text = pattern.split("/"), ""
    for index, part in enumerate(parts):
        last = index == len(parts) - 1
        if part == "**" and last:
            # The slash before it was written already, and is not needed for none.
            text = text[:-1] + "(?:/.*)?" if text.endswith("/") else ".*"
        elif part == "**":
            text += "(?:[^/]*/)*"
        else:
            text += _part(part) + ("" if last else "/")
    return re.fullmatch(text, path, re.DOTALL) is not None
