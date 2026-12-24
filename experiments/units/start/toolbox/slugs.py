"""Titles as parts of web addresses; see docs/slugs.md."""


def slug(text):
    words = "".join(c.lower() if c.isalnum() else " " for c in text).split()
    if not words:
        raise ValueError(f"nothing is left of {text!r}")
    return "-".join(words)
