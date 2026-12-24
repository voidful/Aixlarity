"""The part of a web address after the '?'; see docs/queries.md."""

import re

PLAIN = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.~"


def _decode(text):
    if re.search(r"%(?![0-9A-Fa-f]{2})", text):
        raise ValueError(f"a % without two digits in {text!r}")
    data = text.replace("+", " ").encode("utf-8")
    data = re.sub(rb"%(..)", lambda found: bytes([int(found.group(1), 16)]), data)
    return data.decode("utf-8")


def _encode(text):
    signs = []
    for byte in text.encode("utf-8"):
        c = chr(byte)
        signs.append(c if c in PLAIN else "+" if c == " " else f"%{byte:02X}")
    return "".join(signs)


def parse(text):
    pairs = []
    for part in text.split("&"):
        if part:
            name, _, value = part.partition("=")
            pairs.append((_decode(name), _decode(value)))
    return pairs


def format(pairs):
    return "&".join(f"{_encode(name)}={_encode(value)}" for name, value in pairs)


def with_value(text, name, value):
    result, done = [], value is None
    for pair in parse(text):
        if pair[0] != name:
            result.append(pair)
        elif not done:
            result.append((name, value))
            done = True
    if not done:
        result.append((name, value))
    return format(result)
