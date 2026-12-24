"""Numbers of books; see docs/isbn.md."""

import re


def _plain(text):
    return text.replace(" ", "").replace("-", "").upper()


def _last_of_10(nine):
    rest = -sum(int(digit) * (10 - i) for i, digit in enumerate(nine)) % 11
    return "X" if rest == 10 else str(rest)


def _last_of_13(twelve):
    return str(-sum(int(digit) * (1 + 2 * (i % 2)) for i, digit in enumerate(twelve)) % 10)


def is_valid(text):
    plain = _plain(text)
    if re.fullmatch(r"[0-9]{9}[0-9X]", plain):
        return _last_of_10(plain[:9]) == plain[9]
    return bool(re.fullmatch(r"97[89][0-9]{10}", plain)) and _last_of_13(plain[:12]) == plain[12]


def to_13(text):
    if not is_valid(text):
        raise ValueError(f"{text!r} is no ISBN")
    plain = _plain(text)
    if len(plain) == 13:
        return plain
    twelve = "978" + plain[:9]
    return twelve + _last_of_13(twelve)


def to_10(text):
    if not is_valid(text):
        raise ValueError(f"{text!r} is no ISBN")
    plain = _plain(text)
    if len(plain) == 10:
        return plain
    if plain.startswith("979"):
        raise ValueError(f"{text!r} has no short form")
    return plain[3:12] + _last_of_10(plain[3:12])
